//! Client HTTP commun : HTTPS seulement, certificats du système, aucune redirection suivie. Le reste du cœur passe
//! par le trait `Http`, que les tests remplacent pour répondre sans réseau.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use ureq::http::{Request, Response, Uri};
use ureq::middleware::MiddlewareNext;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Body, SendBody};

/// Un corps plus long est refusé : aucune réponse attendue n'en approche.
const CORPS_MAX: u64 = 20 * 1024 * 1024;
const DELAI_CONNEXION: Duration = Duration::from_secs(15);
const DELAI_LECTURE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct Reponse {
    pub statut: u16,
    pub corps: String,
}

/// Le serveur n'a pas répondu ; message en français, prêt à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurReseau(pub String);

impl fmt::Display for ErreurReseau {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ErreurReseau {}

pub trait Http: Send + Sync {
    /// Un statut 4xx ou 5xx n'est pas une erreur réseau : il revient dans `Reponse`.
    fn requete(&self, methode: &str, url: &str, entetes: &[(&str, &str)], corps: Option<&str>) -> Result<Reponse, ErreurReseau>;

    /// Pause avant un nouvel essai ; sans effet dans les tests.
    fn attendre(&self, duree: Duration) {
        std::thread::sleep(duree);
    }
}

pub struct Reseau {
    agent: Agent,
}

impl Reseau {
    pub fn new() -> Self {
        Reseau { agent: agent(DELAI_LECTURE) }
    }
}

impl Default for Reseau {
    fn default() -> Self {
        Self::new()
    }
}

/// Agent HTTP du cœur. `delai_lecture` : silence toléré du serveur, réponse comprise ; il repart à chaque octet reçu,
/// un flux qui avance n'est donc jamais coupé.
pub fn agent(delai_lecture: Duration) -> Agent {
    // rustls déconseille ring depuis la 0.23.48 : pas d'échange de clés post-quantique. L'autre choix, aws-lc, ajoute
    // une bibliothèque C à compiler sur chaque système.
    #[allow(deprecated)]
    let ring = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(ring))
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .user_agent(concat!("Maille/", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(false)
        .max_redirects(0) // une redirection emmènerait l'en-tête d'autorisation ailleurs
        .timeout_resolve(Some(DELAI_CONNEXION))
        .timeout_connect(Some(DELAI_CONNEXION))
        .timeout_per_read(Some(delai_lecture))
        .timeout_per_write(Some(delai_lecture))
        .middleware(https_exige)
        .build()
        .into()
}

/// HTTPS partout, sauf vers cet ordinateur (serveurs de test) : un jeton ne part jamais en clair.
fn https_exige(requete: Request<SendBody>, suite: MiddlewareNext) -> Result<Response<Body>, ureq::Error> {
    let uri = requete.uri();
    match (uri.scheme_str(), uri.host()) {
        (Some("https"), _) | (Some("http"), Some("127.0.0.1")) => suite.handle(requete),
        _ => Err(ureq::Error::RequireHttpsOnly(uri.host().unwrap_or_default().to_string())),
    }
}

impl Http for Reseau {
    fn requete(&self, methode: &str, url: &str, entetes: &[(&str, &str)], corps: Option<&str>) -> Result<Reponse, ErreurReseau> {
        let hote = url.parse::<Uri>().ok().and_then(|u| u.host().map(String::from)).unwrap_or_else(|| "l'adresse demandée".into());
        let erreur = |e: ureq::Error| ErreurReseau(message(&e, &hote));
        let mut requete = Request::builder().method(methode).uri(url);
        for &(nom, valeur) in entetes {
            requete = requete.header(nom, valeur);
        }
        let mut reponse = match corps {
            Some(c) => self.agent.run(requete.body(c).map_err(|e| erreur(e.into()))?),
            None => self.agent.run(requete.body(()).map_err(|e| erreur(e.into()))?),
        }
        .map_err(erreur)?;
        let corps = reponse.body_mut().with_config().limit(CORPS_MAX).lossy_utf8(true).read_to_string().map_err(erreur)?;
        Ok(Reponse { statut: reponse.status().as_u16(), corps })
    }
}

/// Ce qui s'est passé et quoi faire, sans l'adresse complète (elle peut porter un identifiant).
fn message(e: &ureq::Error, hote: &str) -> String {
    use std::io::ErrorKind;
    match e {
        ureq::Error::Timeout(_) => format!("{hote} ne répond pas. Vérifie ta connexion internet, puis réessaie."),
        ureq::Error::RequireHttpsOnly(_) => format!("Adresse refusée ({hote}) : Maille n'envoie rien sans HTTPS."),
        ureq::Error::BodyExceedsLimit(_) => format!("La réponse de {hote} est trop longue (plus de 20 Mo) : elle a été ignorée."),
        ureq::Error::ConnectProxyFailed(_) | ureq::Error::InvalidProxyUrl => {
            format!("Le proxy de ton réseau ne laisse pas passer {hote}. Essaie depuis un autre réseau.")
        }
        ureq::Error::Rustls(_) | ureq::Error::Tls(_) | ureq::Error::TlsRequired => certificat(hote),
        ureq::Error::Io(io) if io.get_ref().is_some_and(|x| x.is::<rustls::Error>()) => certificat(hote),
        ureq::Error::Io(io) if io.kind() == ErrorKind::TimedOut => {
            format!("{hote} ne répond pas. Vérifie ta connexion internet, puis réessaie.")
        }
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Io(_) => {
            format!("Connexion à {hote} impossible. Vérifie ta connexion internet, puis réessaie.")
        }
        _ => format!("L'échange avec {hote} a échoué. Réessaie dans quelques minutes."),
    }
}

fn certificat(hote: &str) -> String {
    format!(
        "La connexion sécurisée à {hote} a été refusée. Vérifie la date et l'heure de ton ordinateur, ou essaie depuis un autre réseau."
    )
}
