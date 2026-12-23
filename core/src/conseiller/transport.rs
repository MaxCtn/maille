//! Envoi d'une question à l'API : HTTPS (`reseau::agent`, certificats du système), réponse lue ligne à ligne (SSE).
//! La lecture a son propre fil d'exécution : arrêter une réponse est immédiat, même si le réseau se tait.

use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde_json::Value;
use ureq::Agent;
use ureq::http::{HeaderValue, Request};

use super::{BETA, ErreurApi, Transport, URL, VERSION_API};
use crate::reseau;

/// Silence toléré : l'API envoie des `ping` pendant que Claude réfléchit.
const SILENCE: Duration = Duration::from_secs(120);
/// Durée d'un appel, tout compris.
const DUREE_MAX: Duration = Duration::from_secs(900);
/// Ce qu'on lit au plus d'une réponse en erreur.
const REFUS_MAX: u64 = 100_000;

pub struct Https {
    agent: Agent,
    url: String,
    /// En-tête d'authentification, marqué secret : il ne s'écrit ni dans une erreur ni dans un journal.
    acces: (&'static str, HeaderValue),
}

/// Ce que le fil de lecture transmet.
enum Morceau {
    /// Contenu d'une ligne `data:`.
    Donnee(String),
    Fin(Result<(), ErreurApi>),
}

impl Https {
    /// `nom` et `valeur` de l'en-tête d'authentification (`x-api-key`, ou `authorization` pour un jeton).
    pub fn new(nom: &'static str, valeur: &str) -> Result<Self, ErreurApi> {
        let mut valeur = HeaderValue::from_str(valeur).map_err(|_| ErreurApi::new("acces", "Clé API illisible."))?;
        valeur.set_sensitive(true);
        Ok(Self { agent: reseau::agent(SILENCE), url: URL.into(), acces: (nom, valeur) })
    }

    fn requete(&self, corps: &Value) -> Result<Request<Vec<u8>>, ErreurApi> {
        Request::post(&self.url)
            .header(self.acces.0, self.acces.1.clone())
            .header("content-type", "application/json")
            .header("anthropic-version", VERSION_API)
            .header("anthropic-beta", BETA)
            .header("accept-encoding", "identity") // compressé, le flux arriverait par paquets
            .body(corps.to_string().into_bytes())
            .map_err(|e| ErreurApi::new("reseau", e.to_string()))
    }
}

impl Transport for Https {
    fn envoyer(
        &self,
        corps: &Value,
        arret: &AtomicBool,
        sur_donnee: &mut dyn FnMut(&Value) -> Result<(), ErreurApi>,
    ) -> Result<(), ErreurApi> {
        let (agent, requete) = (self.agent.clone(), self.requete(corps)?);
        let (envoi, reception) = mpsc::channel();
        // Pas attendu à la sortie : une fois la réception fermée, il s'arrête à la ligne suivante et coupe la connexion.
        std::thread::spawn(move || {
            let fin = echanger(&agent, requete, &envoi);
            let _ = envoi.send(Morceau::Fin(fin));
        });
        let limite = Instant::now() + DUREE_MAX;
        loop {
            if arret.load(Ordering::Relaxed) {
                return Err(ErreurApi::arret());
            }
            match reception.recv_timeout(Duration::from_millis(100)) {
                Ok(Morceau::Donnee(d)) => {
                    let v = serde_json::from_str(&d).map_err(|_| ErreurApi::new("flux", "Réponse illisible d'Anthropic. Réessaie."))?;
                    sur_donnee(&v)?;
                }
                Ok(Morceau::Fin(fin)) => return fin,
                Err(RecvTimeoutError::Timeout) if Instant::now() < limite => {}
                Err(RecvTimeoutError::Timeout) => return Err(muet()),
                Err(RecvTimeoutError::Disconnected) => return Err(coupee()),
            }
        }
    }
}

/// Envoie la requête et transmet chaque `data:` de la réponse. S'arrête sans bruit si plus personne n'écoute.
fn echanger(agent: &Agent, requete: Request<Vec<u8>>, envoi: &Sender<Morceau>) -> Result<(), ErreurApi> {
    let reponse = agent.run(requete).map_err(|e| erreur(&e))?;
    let statut = reponse.status().as_u16();
    let lecteur = reponse.into_body().into_reader();
    if statut != 200 {
        let mut texte = Vec::new();
        let _ = lecteur.take(REFUS_MAX).read_to_end(&mut texte);
        return Err(refus(statut, &texte));
    }
    for ligne in BufReader::new(lecteur).lines() {
        let ligne = ligne.map_err(|e| erreur(&e.into()))?;
        if let Some(d) = ligne.strip_prefix("data:")
            && envoi.send(Morceau::Donnee(d.trim().to_string())).is_err()
        {
            break;
        }
    }
    Ok(())
}

/// Réponse en erreur : l'explication d'Anthropic s'il y en a une, sinon le code HTTP (page d'un proxy, par exemple).
fn refus(statut: u16, corps: &[u8]) -> ErreurApi {
    match serde_json::from_slice::<Value>(corps) {
        Ok(v) => ErreurApi::depuis_json(Some(&v), Some(statut)),
        Err(_) => ErreurApi {
            statut: Some(statut),
            genre: "http".into(),
            message: format!("Réponse inattendue d'Anthropic (HTTP {statut})."),
        },
    }
}

fn muet() -> ErreurApi {
    ErreurApi::new("timeout_error", "Anthropic ne répond plus.")
}

fn coupee() -> ErreurApi {
    ErreurApi::new("reseau", "La connexion a été coupée pendant la réponse. Réessaie.")
}

/// Panne du réseau : ce qui s'est passé et quoi faire.
fn erreur(e: &ureq::Error) -> ErreurApi {
    use ureq::Error as E;
    let reseau = |m: &str| ErreurApi::new("reseau", m);
    let introuvable = || reseau("Pas de connexion à Internet : api.anthropic.com est introuvable.");
    let impossible = || reseau("Connexion à api.anthropic.com impossible : vérifie ta connexion à Internet.");
    let intercepte = || {
        reseau("Connexion sécurisée impossible avec api.anthropic.com : un proxy ou un filtre réseau intercepte peut-être le trafic.")
    };
    match e {
        E::Timeout(_) => muet(),
        E::HostNotFound => introuvable(),
        E::ConnectionFailed => impossible(),
        E::Rustls(_) | E::Tls(_) | E::TlsRequired => intercepte(),
        E::Io(io) if io.get_ref().is_some_and(|x| x.is::<rustls::Error>()) => intercepte(),
        E::Io(io) if nom_introuvable(io) => introuvable(),
        E::Io(io) => match io.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => muet(),
            ErrorKind::ConnectionRefused
            | ErrorKind::HostUnreachable
            | ErrorKind::NetworkUnreachable
            | ErrorKind::NetworkDown
            | ErrorKind::AddrNotAvailable => impossible(),
            ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe => coupee(),
            _ => reseau(&format!("Échec de la connexion à Anthropic : {io}")),
        },
        autre => reseau(&format!("Échec de la connexion à Anthropic : {autre}")),
    }
}

/// Échec du DNS : Rust ne lui donne pas de genre. Codes de Windows : WSAHOST_NOT_FOUND à WSANO_DATA.
fn nom_introuvable(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(11001..=11004)) && cfg!(windows) || e.to_string().contains("failed to lookup address")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::thread::JoinHandle;

    const CLE: &str = "sk-ant-api03-cle-inventee-pour-les-tests";

    /// Serveur d'un seul appel : lit la requête, laisse `repondre` écrire la suite, renvoie la requête reçue.
    fn serveur(repondre: impl FnOnce(TcpStream) + Send + 'static) -> (Https, JoinHandle<String>) {
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/messages", ecoute.local_addr().unwrap());
        let fil = std::thread::spawn(move || {
            let (mut prise, _) = ecoute.accept().unwrap();
            let (mut recu, mut tampon) = (Vec::new(), [0; 4096]);
            loop {
                let n = prise.read(&mut tampon).unwrap();
                recu.extend_from_slice(&tampon[..n]);
                let texte = String::from_utf8_lossy(&recu);
                let longueur = texte.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ")?.trim().parse::<usize>().ok());
                if let (Some((_, corps)), Some(l)) = (texte.split_once("\r\n\r\n"), longueur)
                    && corps.len() >= l
                {
                    break;
                }
                assert!(n > 0, "requête coupée");
            }
            repondre(prise);
            String::from_utf8(recu).unwrap()
        });
        (Https { url, ..Https::new("x-api-key", CLE).unwrap() }, fil)
    }

    fn reponse(statut: &str, corps: &str) -> String {
        format!("HTTP/1.1 {statut}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{corps}", corps.len())
    }

    fn envoyer(t: &Https) -> (Result<(), ErreurApi>, Vec<Value>) {
        let mut vus = Vec::new();
        let r = t.envoyer(&json!({"fallbacks": "default"}), &AtomicBool::new(false), &mut |v| {
            vus.push(v.clone());
            Ok(())
        });
        (r, vus)
    }

    const FLUX: &str = "event: message_start\ndata: {\"type\":\"message_start\"}\n\n: ping\nevent: ping\ndata: {\"type\":\"ping\"}\n\n";

    #[test]
    fn flux_lu_ligne_a_ligne_et_en_tetes() {
        // la seconde moitié n'arrive qu'après un temps mort, au milieu d'une ligne
        let (t, serveur) = serveur(|mut prise| {
            let (a, b) = FLUX.split_at(40);
            write!(prise, "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n").unwrap();
            for morceau in [a, b] {
                write!(prise, "{:x}\r\n{morceau}\r\n", morceau.len()).unwrap();
                std::thread::sleep(Duration::from_millis(150));
            }
            write!(prise, "0\r\n\r\n").unwrap();
        });
        let (r, vus) = envoyer(&t);
        r.unwrap();
        assert_eq!(vus, [json!({"type": "message_start"}), json!({"type": "ping"})]);
        let requete = serveur.join().unwrap().to_lowercase();
        for attendu in [&format!("x-api-key: {CLE}"), "anthropic-version: 2026-10-21", &format!("anthropic-beta: {BETA}"), "accept-encoding: identity"] {
            assert_eq!(requete.matches(attendu).count(), 1, "{attendu}");
        }
        assert!(requete.starts_with("post /v1/messages http/1.1\r\n"), "{requete}");
        assert!(requete.ends_with("\r\n\r\n{\"fallbacks\":\"default\"}"), "{requete}");
        // la clé ne se lit ni dans l'agent ni dans l'en-tête affichés
        assert!(!format!("{:?} {:?}", t.agent, t.acces).contains(CLE));
    }

    #[test]
    fn jeton_ou_cle_et_rien_d_autre_dans_l_en_tete() {
        let t = Https::new("authorization", "Bearer jeton").unwrap();
        assert_eq!(t.requete(&json!({})).unwrap().headers()["authorization"], "Bearer jeton");
        assert!(Https::new("x-api-key", "a\r\nx: y").is_err());
    }

    #[test]
    fn erreur_du_flux_arrete_la_lecture() {
        let (t, serveur) = serveur(|mut prise| {
            let _ = prise.write_all(reponse("200 OK", "data: {\"type\":\"a\"}\ndata: pas du json\ndata: {\"type\":\"b\"}\n").as_bytes());
        });
        let (r, vus) = envoyer(&t);
        assert_eq!((r.unwrap_err().genre.as_str(), vus.len()), ("flux", 1));
        serveur.join().unwrap();
    }

    #[test]
    fn refus_d_anthropic_ou_d_un_proxy() {
        let surcharge = "{\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}";
        for (statut, corps, genre, code) in [
            ("529 Overloaded", surcharge, "overloaded_error", 529),
            ("502 Bad Gateway", "<html>Bad gateway</html>", "http", 502),
            ("307 Temporary Redirect", "", "http", 307),
        ] {
            let (t, serveur) = serveur(move |mut prise| {
                let _ = prise.write_all(reponse(statut, corps).as_bytes());
            });
            let e = envoyer(&t).0.unwrap_err();
            assert_eq!((e.genre.as_str(), e.statut), (genre, Some(code)), "{e:?}");
            assert_eq!(e.reessayable(), code >= 500, "{e:?}");
            serveur.join().unwrap();
        }
    }

    #[test]
    fn arret_immediat_meme_si_le_reseau_se_tait() {
        let (fini, attendre) = mpsc::channel::<()>();
        let (t, serveur) = serveur(move |mut prise| {
            write!(prise, "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n12\r\ndata: {{\"type\":1}}\n\r\n").unwrap();
            let _ = attendre.recv(); // plus rien : la réponse reste suspendue
        });
        let arret = AtomicBool::new(false);
        let debut = Instant::now();
        let r = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                arret.store(true, Ordering::Relaxed);
            });
            t.envoyer(&json!({}), &arret, &mut |_| Ok(()))
        });
        assert_eq!(r.unwrap_err().genre, "arret");
        assert!(debut.elapsed() < Duration::from_secs(2), "{:?}", debut.elapsed());
        drop(fini);
        serveur.join().unwrap();
    }

    #[test]
    fn silence_et_coupure() {
        let (fini, attendre) = mpsc::channel::<()>();
        let (t, muet) = serveur(move |mut prise| {
            write!(prise, "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n").unwrap();
            let _ = attendre.recv();
        });
        let t = Https { agent: reseau::agent(Duration::from_millis(300)), ..t };
        let e = envoyer(&t).0.unwrap_err();
        assert_eq!((e.genre.as_str(), e.message.as_str()), ("timeout_error", "Anthropic ne répond plus."));
        assert!(e.reessayable());
        drop(fini);
        muet.join().unwrap();

        let (t, coupe) = serveur(|mut prise| {
            write!(prise, "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\nff\r\ndata: {{\"type\"").unwrap();
        });
        let e = envoyer(&t).0.unwrap_err();
        assert_eq!((e.genre.as_str(), e.message.starts_with("La connexion a été coupée")), ("reseau", true), "{e:?}");
        assert!(!e.reessayable());
        coupe.join().unwrap();
    }

    #[test]
    fn pannes_de_reseau_expliquees() {
        let vers = |url: &str| {
            let t = Https { url: url.into(), ..Https::new("x-api-key", CLE).unwrap() };
            let e = envoyer(&t).0.unwrap_err();
            assert_eq!(e.genre, "reseau", "{e:?}");
            e.message
        };
        // port fermé : on vient de le libérer
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(vers(&format!("http://127.0.0.1:{port}/")).starts_with("Connexion à api.anthropic.com impossible"));
        // nom réservé qui n'existe jamais (RFC 2606)
        assert!(vers("https://exemple.invalid/").starts_with("Pas de connexion à Internet"));
        // un serveur qui ne parle pas TLS
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://{}/", ecoute.local_addr().unwrap());
        let serveur = std::thread::spawn(move || {
            let (mut prise, _) = ecoute.accept().unwrap();
            let _ = prise.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
            let _ = prise.read(&mut [0; 4096]);
        });
        assert!(vers(&url).starts_with("Connexion sécurisée impossible"));
        serveur.join().unwrap();
        // jamais de clé en clair sur le réseau
        assert!(vers("http://exemple.fr/").starts_with("Échec de la connexion"));
    }

    /// Appel réel à l'API avec une fausse clé : certificats du système, en-têtes, lecture d'un refus 401.
    /// `cargo test -p maille_core -- --ignored` (réseau requis ; une clé refusée n'est pas facturée).
    #[test]
    #[ignore]
    fn api_refuse_une_fausse_cle() {
        let t = Https::new("x-api-key", &format!("sk-ant-api03-{}", "x".repeat(90))).unwrap();
        let corps = json!({"model": super::super::Modele::default().id(), "max_tokens": 16, "stream": true,
            "messages": [{"role": "user", "content": "Bonjour"}]});
        let e = t.envoyer(&corps, &AtomicBool::new(false), &mut |_| Ok(())).unwrap_err();
        assert_eq!((e.genre.as_str(), e.statut), ("authentication_error", Some(401)), "{e:?}");
        assert!(e.pour_toi().contains("nouvelle clé"));
    }
}
