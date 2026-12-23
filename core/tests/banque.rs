//! Connexion aux banques : la lecture des opérations d'un accord, puis ce qui l'entoure (plusieurs banques, application,
//! accords). Données inventées ; un faux service répond à la place d'Enable Banking, sans réseau.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use chrono::{DateTime, NaiveDate, Utc};
use maille_core::banque::{self, Bilan, Demande, EtatConnexion, Probleme};
use maille_core::fichiers::{self, Cible};
use maille_core::reseau::{ErreurReseau, Http, Reponse, Reseau};
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaKeyPair, UnparsedPublicKey};
use serde_json::{Value, json};

const APPLICATION: &str = "11111111-2222-3333-4444-555555555555";
const IBAN_COURANT: &str = "FR7600000000000001234567801"; // faux : banque et guichet à zéro, compte 00012345678
const IBAN_LIVRET: &str = "FR7600000000000001234567902";
const COURANT: &str = "00012345678";
const LIVRET: &str = "00012345679";
const CARTE: &str = "EB-h3abcdefghij";

/// Clé RSA de test, au format PKCS#1 : créée pour ce fichier, elle ne protège rien.
const CLE: &str = "
MIIEowIBAAKCAQEAm+QAa0BM+q8Gq2bEeN5UigBPDrFkYrYUB2zcEuOKx9XSLCzSUNXbrKfHjgzMfiJPkiRrRMMLDlJA1BN84dKgtZpj7Uc8
Ckoo5MSEUHworZEe4Es4jVD91itZmD8PwWL2HxL7IEOGWNfc5O+LtUmgahA7HPoOj0iMOzu0aeY6oJqfyurXYyTHm2CSjHC8+My2qXUafUEw
Ud0NhVwv22L/YHcrktsVcWNxl670+/jdJDPn+7MzV+VkehRIux4T7j9bVgEWTBv+VnvD8rEgBhs6B3sZLKE4bhg4rGA3lupBkPfwhEIkH6UJ
xP2jgtCJSxakpWCFGVjJ93ApOoT0HgyyCwIDAQABAoIBABWbSvGSlnjSZIbCNi4Yhrgf5dVAAg1qdik3TeNyVUxwVvKXfckFcy6hjJekL322
DLhRQurja7de8CxUzSTRmEPDc+Ex0+ELOVLH6BztsIeqCxEEbACuPph+Jqti5jCkIj/ZViQ5J7hNpwi2KPOGEm1Q9ZiFEhqK8CDPnChnaC3V
OTjuN2MyqWYzlLX+TDw8jKpyf5r7chsjERB/V3LjiDuB2B1tEoBbGac5bIki+GmdMM8wIf4tELzYc+XRGOszk3/hHVrViMHk5NIu8gR8rygc
fmTJax/VmDUKINJmu57tqnR++z/OMUiGBh/KFCpxtS4U8vxrflwSeLiKIrstGm0CgYEAyy+xyFJH/1epMgr2ODXDntcRqFhRaUWx8wMAg2my
4b3uilMtqO9VWR0esyMTYn3q2+GVVJi+XhNjCVDcNOV3x+lB2rTjF8RPEHkCB7hbZH6+owIQ5lTW3/HrQQ5KFhABc0fjSVEQlWl3YoL0Vr14
KmI20dQ7dLmCsC1unDeZEOcCgYEAxGkvjV7Jdcp5RzzWtnYoj+U8/R1z3l3aEmQFk37kZ+VadnWZq220P4DGkpNebMf5pNfRYF2U1ApqfM3X
i1nDdJuj5x0bzJab8oEd4/9+YAfvjqKg5RDSh61prf1qEnVp8atQh+YO1ikReT5rraCpA7d0zlROR2b3f2uPhcJanT0CgYEAkyN3yAwlzThK
801S3oO4pLc0N0e1tNlesw9yeLe7bZQgQRVZFGQ01zKqP6lf6UwsHozumfN+sBuz9VQUE040/pThNqMVbOmhI9mtaa/MpyrNnLfrSxEXBddn
uJXDetSeaEAfzMEilEBqzvDsRkAw2+iBsFPTtoR8ql5MIl50vvMCgYAUG0R/72UmRsz1ivfcA+qRGIGO09YJvIfXfB/KAqJ1NFh3agCKORfL
rG4nkSiIcExRILrRZ6MVtd9C2XuoS08j/87emO9AmWZrg+ZAceZJBGb0rhdUe81hkFISOrACJbzrvYLn9pgsOlYMmGRDiP/kXoJ5oM3Gp3bM
t4Egy02lbQKBgENzhXRWD7LTj11Z6WSkjTUu/2BE+7NtnMcZ4NpIpl3/iYU4yNlb6lOmSfwsuKyQHAr9+Bifbw/hs/U3r2n/AgkZka4TTYZM
cWi0ljzcuYC5pY+Can9eSI3YB5AHEpVfiUkckO9fR8fZYIKnRxGfM4GznQRrZk3q53TXyxeTm3NK";

/// La clé de test en PKCS#1, comme `openssl genrsa -traditional` l'écrit.
fn pem_pkcs1() -> String {
    format!("-----BEGIN RSA PRIVATE KEY-----{CLE}\n-----END RSA PRIVATE KEY-----\n")
}

/// La même en PKCS#8, comme Enable Banking la donne : la clé PKCS#1 derrière un en-tête fixe.
fn pem_pkcs8() -> String {
    let entete = b"\x30\x82\x04\xbd\x02\x01\x00\x30\x0d\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x01\x05\x00\x04\x82\x04\xa7";
    let corps = STANDARD.encode([&entete[..], &der()].concat());
    format!("-----BEGIN PRIVATE KEY-----\n{corps}\n-----END PRIVATE KEY-----\n")
}

fn der() -> Vec<u8> {
    STANDARD.decode(CLE.split_whitespace().collect::<String>()).unwrap()
}

// ---------- faux service ----------

/// Une demande reçue par le faux service.
#[derive(Debug, Clone)]
struct Appel {
    /// « GET /accounts/u-courant/balances »
    demande: String,
    params: HashMap<String, String>,
    entetes: HashMap<String, String>,
    corps: Value,
}

/// Faux service Enable Banking.
#[derive(Default)]
struct Service {
    soldes: HashMap<String, Value>,
    /// Opérations de chaque compte, page par page.
    pages: HashMap<String, Vec<Vec<Value>>>,
    /// Réponses imposées : demande -> (statut, corps).
    reponses: HashMap<String, (u16, Value)>,
    /// La banque refuse de remonter avant ce jour.
    limite: Option<&'static str>,
    /// Pas de réseau.
    coupe: bool,
    /// Demandes à refuser (503) avant de répondre.
    pannes: Mutex<u32>,
    /// La banque exige aussi l'adresse IP dès qu'on lui dit que la personne est là.
    exige_ip: bool,
    appels: Mutex<Vec<Appel>>,
    /// Pauses demandées, en secondes.
    pauses: Mutex<Vec<u64>>,
}

impl Http for Service {
    fn requete(&self, methode: &str, url: &str, entetes: &[(&str, &str)], corps: Option<&str>) -> Result<Reponse, ErreurReseau> {
        let chemin = url.strip_prefix("https://api.enablebanking.com").expect("adresse de l'API");
        let (chemin, requete) = chemin.split_once('?').unwrap_or((chemin, ""));
        let paires = |t: &str| t.split_once('=').map(|(n, v)| (n.to_string(), v.to_string()));
        let appel = Appel {
            demande: format!("{methode} {chemin}"),
            params: requete.split('&').filter_map(paires).collect(),
            entetes: entetes.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
            corps: corps.map(|c| serde_json::from_str(c).unwrap()).unwrap_or_default(),
        };
        self.appels.lock().unwrap().push(appel.clone());
        if self.coupe {
            return Err(ErreurReseau("Pas de connexion.".into()));
        }
        let (statut, corps) = self.repondre(&appel);
        Ok(Reponse { statut, corps: corps.to_string() })
    }

    fn attendre(&self, duree: Duration) {
        self.pauses.lock().unwrap().push(duree.as_secs());
    }
}

impl Service {
    fn repondre(&self, a: &Appel) -> (u16, Value) {
        let mut pannes = self.pannes.lock().unwrap();
        if *pannes > 0 {
            *pannes -= 1;
            return (503, json!({ "message": "maintenance" }));
        }
        if self.exige_ip && a.entetes.contains_key("Psu-User-Agent") {
            return (422, json!({ "error": "PSU_HEADER_NOT_PROVIDED", "message": "Psu-Ip-Address" }));
        }
        if let Some(r) = self.reponses.get(&a.demande) {
            return r.clone();
        }
        match a.demande.split('/').collect::<Vec<_>>()[..] {
            [_, "accounts", uid, "balances"] => (200, json!({ "balances": self.soldes.get(uid).unwrap_or(&json!([])) })),
            [_, "accounts", _, "transactions"] if self.limite.is_some_and(|l| a.params.get("date_from").is_some_and(|d| d.as_str() < l)) => {
                (422, json!({ "error": "WRONG_TRANSACTIONS_PERIOD", "message": "trop loin" }))
            }
            [_, "accounts", uid, "transactions"] => {
                let pages = &self.pages[uid];
                let n: usize = a.params.get("continuation_key").map_or(0, |cle| cle.parse().unwrap());
                let suite = (n + 1 < pages.len()).then(|| (n + 1).to_string());
                (200, json!({ "transactions": pages[n], "continuation_key": suite }))
            }
            _ => (404, json!({ "error": "NOT_FOUND", "message": "inconnu du faux service" })),
        }
    }

    fn appels(&self) -> Vec<Appel> {
        self.appels.lock().unwrap().clone()
    }

    /// Dernière demande des opérations d'un compte : ses paramètres.
    fn relecture(&self, uid: &str) -> HashMap<String, String> {
        let demande = format!("GET /accounts/{uid}/transactions");
        self.appels().into_iter().rfind(|a| a.demande == demande).expect("opérations demandées").params
    }

    /// Une seule page d'opérations pour ce compte.
    fn donner(&mut self, uid: &str, operations: Vec<Value>) {
        self.pages.insert(uid.into(), vec![operations]);
    }

    fn refuser(&mut self, demande: &str, statut: u16, code: &str) {
        self.reponses.insert(demande.into(), (statut, json!({ "error": code, "message": "refus de test" })));
    }
}

/// Opération comptabilisée.
fn op(montant: &str, sens: &str, date: &str) -> Value {
    json!({
        "entry_reference": "r", "transaction_amount": { "amount": montant, "currency": "EUR" },
        "credit_debit_indicator": sens, "status": "BOOK", "booking_date": date, "value_date": date,
        "transaction_date": date, "remittance_information": ["ACHAT TEST"],
    })
}

/// Achat carte tel que certaines banques le donnent : ni booking_date ni value_date, statut OTHR.
fn achat(montant: &str, date: &str, texte: &str) -> Value {
    json!({
        "entry_reference": "cb", "transaction_amount": { "amount": montant, "currency": "EUR" },
        "credit_debit_indicator": "DBIT", "status": "OTHR", "transaction_date": date, "remittance_information": [texte],
    })
}

/// La même valeur, avec d'autres champs.
fn avec(mut v: Value, champs: Value) -> Value {
    for (cle, champ) in champs.as_object().unwrap() {
        v[cle] = champ.clone();
    }
    v
}

fn solde(type_solde: &str, montant: &str) -> Value {
    json!({ "balance_type": type_solde, "balance_amount": { "amount": montant } })
}

// ---------- dossier de données ----------

type Ligne = HashMap<String, String>;

struct Monde {
    dossier: tempfile::TempDir,
    service: Service,
}

fn jour(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn midi(s: &str) -> DateTime<Utc> {
    format!("{s}T12:00:00Z").parse().unwrap()
}

/// Les trois comptes de l'accord, comme une version antérieure les enregistre.
fn courant() -> Value {
    json!({ "uid": "u-courant", "hash": "h1", "iban": IBAN_COURANT, "autre": "", "nom": "COMPTE CHEQUES", "type": "CACC", "devise": "EUR" })
}

fn livret() -> Value {
    json!({ "uid": "u-livret", "hash": "h2", "iban": IBAN_LIVRET, "autre": "", "nom": "LIVRET A", "type": "SVGS", "devise": "EUR" })
}

fn carte() -> Value {
    json!({ "uid": "u-carte", "hash": "h3abcdefghijklmn", "iban": "", "autre": "", "nom": "CARTE", "type": "CARD", "devise": "EUR" })
}

impl Monde {
    /// Application et accord écrits par une version antérieure, aucun export, aucune opération.
    fn neuf() -> Self {
        let mut m = Monde { dossier: tempfile::tempdir().unwrap(), service: Service::default() };
        m.ecrire("enablebanking/cle.pem", &pem_pkcs1());
        let reglages = json!({
            "application_id": APPLICATION, "banque": "Banque Exemple", "pays": "FR", "redirection": "https://localhost/maille",
        });
        m.ecrire("enablebanking/reglages.json", &reglages.to_string());
        m.accord(&[courant(), livret(), carte()]);
        for uid in ["u-courant", "u-livret", "u-carte"] {
            m.service.donner(uid, vec![]);
        }
        m
    }

    /// Passage depuis un ancien export, une photo de tout l'historique le 10/11/2026, et ce que la banque donne ensuite.
    fn depuis_une_photo() -> Self {
        let mut m = Monde::neuf();
        m.exporter("comptes-2026-11-10.csv", &[
            "00012345678;COMPTE COURANT;CHECKING;100,00;",
            "00012345679;LIVRET A;SAVINGS;50,00;",
        ]);
        m.exporter("operations-2026-11-10.csv", &[
            "00012345678;;;2026-11-09;;-4,00;CAFE;;;;",
            "00012345678;;;2026-11-10;;-20,00;CB COURSES;;;;",
            "00012345678;;;2026-11-10;;-9,99;PRLV FICTIF;;;;oui",
        ]);
        m.service.pages.insert("u-courant".into(), vec![
            vec![
                op("4", "DBIT", "2026-11-09"),  // déjà exportée : ignorée
                op("20", "DBIT", "2026-11-10"), // déjà exportée : ignorée
            ],
            vec![], // page vide avec suite
            vec![
                op("20", "DBIT", "2026-11-10"), // 2e opération identique : nouvelle
                avec(op("1500", "CRDT", "2026-11-15"), json!({ "remittance_information": ["VIR SALAIRE FICTIF"] })),
                avec(op("9.99", "DBIT", "2026-11-21"), json!({ "status": "PDNG" })),
                avec(op("3", "DBIT", "2026-11-16"), json!({ "status": "RJCT" })),
            ],
        ]);
        m.service.donner("u-carte", vec![
            avec(op("30", "DBIT", "2026-11-30"), json!({ "transaction_date": "2026-11-03", "status": "PDNG" })),
            avec(op("12", "DBIT", "2026-10-31"), json!({ "transaction_date": "2026-10-20" })),
        ]);
        m.service.soldes.insert("u-courant".into(), json!([solde("ITAV", "999.00"), solde("CLBD", "1234.5")]));
        m
    }

    fn racine(&self) -> &Path {
        self.dossier.path()
    }

    fn ecrire(&self, nom: &str, texte: &str) {
        let chemin = self.racine().join(nom);
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(chemin, texte).unwrap();
    }

    /// Accord d'une version antérieure (sans `pays`).
    fn accord(&self, comptes: &[Value]) {
        let session = json!({
            "session_id": "faux", "valid_until": "2027-05-01T00:00:00+00:00", "banque": "Banque Exemple", "comptes": comptes,
        });
        self.ecrire("enablebanking/session.json", &serde_json::to_string_pretty(&session).unwrap());
    }

    /// Ancien export, sans les colonnes `banque` et `solde_au`.
    fn exporter(&self, nom: &str, lignes: &[&str]) {
        let entete = if nom.starts_with("comptes-") {
            "compte_id;compte;type_compte;solde;devise"
        } else {
            "compte_id;compte;type_compte;date;date_operation;montant;libelle;libelle_brut;type;categorie;a_venir"
        };
        let texte: String = [&[entete], lignes].concat().iter().map(|l| format!("{l}\r\n")).collect();
        self.ecrire(&format!("exports/{nom}"), &format!("\u{feff}{texte}"));
    }

    fn maj(&self, jour_maj: &str) -> Bilan {
        banque::mettre_a_jour(self.racine(), &self.service, jour(jour_maj), midi(jour_maj), false).unwrap()
    }

    fn texte(&self, nom: &str) -> String {
        fs::read_to_string(self.racine().join(nom)).unwrap()
    }

    fn lire(&self, nom: &str) -> Vec<Ligne> {
        let texte = self.texte(&format!("exports/{nom}"));
        let texte = texte.strip_prefix('\u{feff}').expect("BOM");
        csv::ReaderBuilder::new().delimiter(b';').from_reader(texte.as_bytes()).deserialize().map(|l| l.unwrap()).collect()
    }

    fn comptes(&self, jour: &str) -> BTreeMap<String, Ligne> {
        let lignes = self.lire(&format!("comptes-{jour}.csv"));
        let nb = lignes.len();
        let comptes: BTreeMap<_, _> = lignes.into_iter().map(|l| (l["compte_id"].clone(), l)).collect();
        assert_eq!(comptes.len(), nb, "deux comptes ont le même identifiant");
        comptes
    }

    /// « solde au jour » d'un compte dans l'export.
    fn solde(&self, jour: &str, compte: &str) -> String {
        let c = &self.comptes(jour)[compte];
        format!("{} au {}", c["solde"], c["solde_au"])
    }

    /// Opérations d'un compte dans l'export du jour : « date montant », et « à venir ».
    fn ops(&self, jour: &str, compte: &str) -> Vec<String> {
        let lignes = self.lire(&format!("operations-{jour}.csv")).into_iter().filter(|l| l["compte_id"] == compte);
        lignes.map(|l| format!("{} {}{}", l["date"], l["montant"], if l["a_venir"].is_empty() { "" } else { " à venir" })).collect()
    }

    /// Achats à débit différé de l'export du jour : « prélèvement achat montant libellé ».
    fn achats(&self, jour: &str) -> Vec<String> {
        let lignes = self.lire(&format!("operations-{jour}.csv")).into_iter().filter(|l| l["type"] == "DEFERRED_CARD");
        lignes.map(|l| format!("{} {} {} {}", l["date"], l["date_operation"], l["montant"], l["libelle_brut"])).collect()
    }

    /// Connecte une banque comme le ferait l'app, et rend la demande et l'accord.
    fn connecter(&mut self, nom: &str, comptes: Value, valable: &str) -> (Demande, EtatConnexion) {
        let banques = json!({ "aspsps": [{ "name": nom, "country": "FR", "maximum_consent_validity": 15552000 }] });
        let session = json!({ "session_id": format!("s-{nom}"), "accounts": comptes, "access": { "valid_until": valable } });
        self.service.reponses.insert("GET /aspsps".into(), (200, banques));
        self.service.reponses.insert("POST /auth".into(), (200, json!({ "url": "https://banque.test/accord" })));
        self.service.reponses.insert("POST /sessions".into(), (200, session));
        let demande = banque::demander_accord(self.racine(), &self.service, nom, "FR", midi("2026-11-20")).unwrap();
        let retour = format!("https://localhost/maille?state={}&code=le-code", demande.etat);
        let etat = banque::terminer_accord(self.racine(), &self.service, &demande, &retour).unwrap();
        (demande, etat)
    }
}

/// Message d'une erreur.
fn refus<T>(r: anyhow::Result<T>) -> String {
    r.err().expect("aurait dû être refusé").to_string()
}

// ---------- jeton et conversion d'une opération ----------

#[test]
fn jeton_signe_par_la_cle_de_l_application() {
    let m = Monde::neuf();
    m.maj("2026-11-20");
    let appels = m.service.appels();
    let jeton = appels[0].entetes["Authorization"].strip_prefix("Bearer ").unwrap();
    let (signe, signature) = jeton.rsplit_once('.').unwrap();
    let morceaux: Vec<Value> =
        signe.split('.').map(|p| serde_json::from_slice(&URL_SAFE_NO_PAD.decode(p).unwrap()).unwrap()).collect();
    assert_eq!(morceaux[0], json!({ "typ": "JWT", "alg": "RS256", "kid": APPLICATION }));
    assert_eq!((&morceaux[1]["iss"], &morceaux[1]["aud"]), (&json!("enablebanking.com"), &json!("api.enablebanking.com")));
    assert_eq!(morceaux[1]["exp"].as_i64().unwrap() - morceaux[1]["iat"].as_i64().unwrap(), 3600);
    let cle = RsaKeyPair::from_der(&der()).unwrap();
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, cle.public().as_ref())
        .verify(signe.as_bytes(), &URL_SAFE_NO_PAD.decode(signature).unwrap())
        .expect("signature valable");
}

/// Exporte ces opérations d'un compte courant (ou d'une carte) et rend leurs lignes.
fn convertir(compte: Value, operations: Vec<Value>) -> (Vec<Ligne>, Bilan) {
    let mut m = Monde::neuf();
    m.accord(std::slice::from_ref(&compte));
    m.service.donner(compte["uid"].as_str().unwrap(), operations);
    let bilan = m.maj("2026-11-21");
    (m.lire("operations-2026-11-21.csv"), bilan)
}

#[test]
fn signe_libelle_montant() {
    let (l, _) = convertir(courant(), vec![op("12.5", "DBIT", "2026-11-12"), op("1000", "CRDT", "2026-11-12")]);
    let champs = ["montant", "libelle", "libelle_brut", "date_operation", "type", "a_venir"].map(|c| l[0][c].as_str());
    assert_eq!(champs, ["-12,50", "ACHAT TEST", "ACHAT TEST", "", "", ""]);
    assert_eq!(l[1]["montant"], "1000,00");
}

#[test]
fn libelle_de_secours() {
    let sans = |sens: &str, champs: Value| avec(avec(op("5", sens, "2026-11-12"), json!({ "remittance_information": [] })), champs);
    let (l, _) = convertir(courant(), vec![
        sans("DBIT", json!({ "creditor": { "name": "BOULANGERIE FICTIVE" }, "debtor": { "name": "MOI" } })),
        sans("CRDT", json!({ "creditor": { "name": "MOI" }, "debtor": { "name": "ANNA FICTIVE" } })),
        sans("DBIT", json!({ "bank_transaction_code": { "description": "Frais" } })),
        sans("DBIT", json!({ "remittance_information": [null, "  VIR   ANNA ", "REF 12"] })),
        sans("DBIT", json!({ "remittance_information": null })),
    ]);
    let libelles: Vec<&str> = l.iter().map(|l| l["libelle"].as_str()).collect();
    assert_eq!(libelles, ["BOULANGERIE FICTIVE", "ANNA FICTIVE", "Frais", "VIR ANNA REF 12", ""]);
}

#[test]
fn carte_differee() {
    let (l, _) = convertir(carte(), vec![avec(op("30", "DBIT", "2026-11-30"), json!({ "transaction_date": "2026-11-03" }))]);
    assert_eq!(["type", "date", "date_operation"].map(|c| l[0][c].as_str()), ["DEFERRED_CARD", "2026-11-30", "2026-11-03"]);
}

#[test]
fn en_attente() {
    let statuts = ["PDNG", "HOLD", "SCHD", "BOOK", "OTHR"];
    let (l, b) = convertir(courant(), statuts.iter().map(|s| avec(op("8", "DBIT", "2026-11-19"), json!({ "status": s }))).collect());
    assert_eq!(l.iter().map(|l| l["a_venir"].as_str()).collect::<Vec<_>>(), ["oui", "oui", "oui", "", ""]);
    assert_eq!((b.ajoutees, b.a_venir), (2, 3));
}

#[test]
fn carte_sans_date_de_prelevement() {
    // arrêtée le 20, débitée en fin de mois : la date de prélèvement est calculée depuis celle de l'achat
    let achats = ["2026-11-01", "2026-11-20", "2026-11-21", "2026-12-26", "2027-01-31"];
    let (l, _) = convertir(carte(), achats.iter().map(|d| achat("30", d, "ACHAT")).collect());
    let dates: Vec<_> = l.iter().map(|l| (l["date"].as_str(), l["date_operation"].as_str(), l["a_venir"].as_str())).collect();
    assert_eq!(dates, [
        ("2026-11-30", "2026-11-01", ""),
        ("2026-11-30", "2026-11-20", ""),
        ("2026-12-31", "2026-11-21", ""),
        ("2027-01-31", "2026-12-26", ""),
        ("2027-02-28", "2027-01-31", ""),
    ]);
}

#[test]
fn jour_d_arrete_reglable() {
    let mut m = Monde::neuf();
    m.accord(&[carte()]);
    m.service.donner("u-carte", vec![achat("30", "2026-11-22", "A"), achat("30", "2026-11-26", "B")]);
    let reglages = |arrete: Value| json!({ "application_id": APPLICATION, "arrete_carte": arrete }).to_string();
    m.ecrire("enablebanking/reglages.json", &reglages(json!(25)));
    m.maj("2026-11-28");
    assert_eq!(m.achats("2026-11-28"), ["2026-11-30 2026-11-22 -30,00 A", "2026-12-31 2026-11-26 -30,00 B"]);
    for mauvais in [json!(0), json!(32), json!("25")] {
        m.ecrire("enablebanking/reglages.json", &reglages(mauvais));
        let r = banque::mettre_a_jour(m.racine(), &m.service, jour("2026-11-29"), midi("2026-11-29"), false);
        assert!(refus(r).contains("arrete_carte"));
    }
}

#[test]
fn en_attente_sans_date() {
    let sans_date = json!({ "booking_date": null, "value_date": null, "transaction_date": null });
    let op = |statut: &str| avec(avec(op("8", "DBIT", "2026-11-19"), sans_date.clone()), json!({ "status": statut }));
    let (l, b) = convertir(courant(), vec![op("OTHR"), op("BOOK")]);
    assert_eq!(l.len(), 1);
    assert_eq!((l[0]["date"].as_str(), l[0]["a_venir"].as_str()), ("2026-11-21", "oui"));
    assert_eq!(b.operations_illisibles, 1); // comptabilisée mais sans date
}

#[test]
fn donnees_illisibles_ou_en_devise() {
    let (l, b) = convertir(courant(), vec![
        avec(op("8", "DBIT", "2026-11-19"), json!({ "transaction_amount": { "amount": "douze", "currency": "EUR" } })),
        avec(op("8", "DBIT", "2026-11-19"), json!({ "transaction_amount": { "amount": "8", "currency": "USD" } })),
        avec(op("8", "DBIT", "2026-11-19"), json!({ "transaction_amount": null })),
        // date impossible : la suivante prend le relais, sinon la base refuserait tout l'export
        avec(op("8", "DBIT", "2026-11-19"), json!({ "booking_date": "2026-11-31" })),
        avec(op("9", "DBIT", "2026-11-19"), json!({ "booking_date": "2026-11-18T09:30:00Z" })),
    ]);
    assert_eq!(l.iter().map(|l| format!("{} {}", l["date"], l["montant"])).collect::<Vec<_>>(), ["2026-11-19 -8,00", "2026-11-18 -9,00"]);
    assert_eq!(b.operations_illisibles, 3);
}

#[test]
fn centimes() {
    let lus = ["-12,5", "-12.50", "1 000,00", ""].map(maille_core::libelle::cents);
    assert_eq!(lus, [Some(-1250), Some(-1250), Some(100000), None]);
}

// ---------- rattachement des comptes ----------

#[test]
fn ancien_numero_dans_l_iban() {
    let m = Monde::neuf();
    m.exporter("comptes-2026-11-10.csv", &["00012345679;LIVRET;SAVINGS;;", "00012345678;COURANT;CHECKING;;"]);
    let sans_numero = avec(courant(), json!({ "uid": "u-carte", "hash": "h9", "iban": "" }));
    m.accord(&[courant(), livret(), sans_numero]);
    let b = m.maj("2026-11-20");
    let comptes = m.comptes("2026-11-20");
    assert_eq!(comptes.keys().collect::<Vec<_>>(), [COURANT, LIVRET, "EB-h9"]);
    assert_eq!((comptes[COURANT]["compte"].as_str(), comptes[LIVRET]["compte"].as_str()), ("COURANT", "LIVRET"));
    assert_eq!((b.rattaches, b.nouveaux), (2, 1));
}

#[test]
fn carte_rattachee_a_celle_de_l_ancien_export() {
    let m = Monde::depuis_une_photo();
    m.exporter("comptes-2026-11-10.csv", &[
        "00012345678;COMPTE COURANT;CHECKING;100,00;",
        "00012345679;LIVRET A;SAVINGS;50,00;",
        "00012345678-CB;CARD;CARD;;",
    ]);
    assert_eq!(m.maj("2026-11-20").rattaches, 3);
    assert!(m.comptes("2026-11-20").contains_key("00012345678-CB"));
}

#[test]
fn deuxieme_carte_la_premiere_garde_son_identifiant() {
    // l'ancienne carte n'a aucun numéro en commun avec celle de la banque : le lien, trouvé tant qu'elle est seule, est
    // retenu ; sinon une deuxième carte le ferait perdre et trois mois d'achats reviendraient en double
    let mut m = Monde::depuis_une_photo();
    m.exporter("comptes-2026-11-10.csv", &["00012345678-CB;CARD;CARD;;"]);
    m.accord(&[carte()]);
    m.service.donner("u-carte", vec![achat("30", "2026-11-03", "LIVRES")]);
    m.maj("2026-11-20");
    assert_eq!(m.comptes("2026-11-20").keys().collect::<Vec<_>>(), ["00012345678-CB"]);
    // nouvel accord, avec une carte de plus : les uid changent, pas les empreintes
    let carte = |uid: &str, hash: &str| json!({ "uid": uid, "identification_hash": hash, "cash_account_type": "CARD", "currency": "EUR" });
    m.connecter("Banque Exemple", json!([carte("v2", "h4zzzzzzzzzzzz"), carte("v1", "h3abcdefghijklmn")]), "2027-10-01T00:00:00Z");
    m.service.donner("v1", vec![achat("30", "2026-11-03", "LIVRES")]);
    m.service.donner("v2", vec![achat("7", "2026-11-04", "CAFE")]);
    let b = m.maj("2026-11-25");
    assert_eq!(m.comptes("2026-11-25").keys().collect::<Vec<_>>(), ["00012345678-CB", "EB-h4zzzzzzzzzz"]);
    assert_eq!((b.ajoutees, b.deja_exportees), (1, 1));
}

#[test]
fn carte_jamais_rattachee_par_iban() {
    // la carte porte l'IBAN de son compte courant : elle ne doit pas prendre l'identifiant du compte courant
    let m = Monde::depuis_une_photo();
    m.accord(&[courant(), avec(carte(), json!({ "iban": IBAN_COURANT, "autre": "XXXX1234" }))]);
    m.maj("2026-11-20");
    let comptes = m.comptes("2026-11-20");
    let cartes: Vec<_> = comptes.values().filter(|c| c["type_compte"] == "CARD").map(|c| c["compte_id"].as_str()).collect();
    assert_eq!(cartes, ["XXXX1234"]);
}

#[test]
fn empreintes_qui_commencent_pareil() {
    // le début de l'empreinte liste les champs utilisés, le même pour tous les comptes : seule la suite distingue
    let debut = "WyJjYXJkIiwibnVtYmVyIl0=";
    let carte = |uid: &str, suite: &str| avec(carte(), json!({ "uid": uid, "hash": format!("{debut}.{suite}") }));
    let m = Monde::neuf();
    m.accord(&[carte("u-carte", "aaaaaaaaaaaaaaaa"), carte("u-courant", "bbbbbbbbbbbbbbbb")]);
    m.maj("2026-11-20");
    assert_eq!(m.comptes("2026-11-20").keys().collect::<Vec<_>>(), ["EB-aaaaaaaaaaaa", "EB-bbbbbbbbbbbb"]);
    // une carte exportée sous le début de son empreinte par une version antérieure garde son identifiant
    let m = Monde::neuf();
    m.exporter("comptes-2026-11-10.csv", &["EB-WyJjYXJkIiwi;CARTE;CARD;;EUR", "AUTRE-CB;AUTRE;CARD;;EUR"]);
    m.accord(&[carte("u-carte", "aaaaaaaaaaaaaaaa")]);
    assert_eq!(m.maj("2026-11-20").rattaches, 1);
    assert_eq!(m.comptes("2026-11-20").len(), 2);
}

#[test]
fn compte_venu_d_un_fichier_puis_de_la_banque() {
    // relevé importé avant de connecter la banque : même compte, l'historique du fichier n'est pas doublé
    let mut m = Monde::neuf();
    m.ecrire("exports/comptes-2026-11-10.csv", "\u{feff}compte_id;compte;type_compte;solde;devise;banque;solde_au\r\nF-0123456789ab;Mon compte;CHECKING;;EUR;banque exemple;\r\n");
    m.exporter("operations-2026-11-10.csv", &["F-0123456789ab;Mon compte;CHECKING;2026-11-10;;-20,00;COURSES;;;;"]);
    m.accord(&[courant()]);
    m.service.donner("u-courant", vec![op("20", "DBIT", "2026-11-10"), op("5", "DBIT", "2026-11-12")]);
    let b = m.maj("2026-11-20");
    assert_eq!((b.rattaches, b.nouveaux, b.deja_exportees), (1, 0, 1));
    assert_eq!(m.ops("2026-11-20", "F-0123456789ab"), ["2026-11-12 -5,00"]);
    assert_eq!(m.comptes("2026-11-20")["F-0123456789ab"]["compte"], "Mon compte");
}

/// Importe un relevé, comme l'écran d'import.
fn importer(m: &Monde, csv: &str, cible: &Cible, le: &str) -> String {
    fichiers::importer(m.racine(), csv.as_bytes(), "releve.csv", None, cible, jour(le)).unwrap().compte_id
}

/// Le compte courant, tel que l'API le donne.
fn courant_api(uid: &str) -> Value {
    json!([{ "uid": uid, "identification_hash": "h1", "account_id": { "iban": IBAN_COURANT }, "cash_account_type": "CACC", "currency": "EUR" }])
}

#[test]
fn releve_importe_avant_de_connecter_la_banque() {
    // la banque donne ce qui précède le relevé et ce qui le suit. Elle date le loyer un jour plus tard que lui : il ne
    // compte qu'une fois
    let mut m = Monde::neuf();
    fs::remove_file(m.racine().join("enablebanking/session.json")).unwrap();
    let cible = Cible { nom: "Mon compte".into(), type_compte: "CHECKING".into(), banque: "Banque Exemple".into(), ..Default::default() };
    let id = importer(&m, "Date;Libellé;Montant\n05/11/2026;LOYER;-600,00\n12/11/2026;CAFE;-4,20\n", &cible, "2026-11-13");
    m.connecter("Banque Exemple", courant_api("u-courant"), "2027-05-01T00:00:00Z");
    m.service.donner("u-courant", vec![
        op("1500", "CRDT", "2026-10-28"),
        op("600", "DBIT", "2026-11-06"),
        op("4.20", "DBIT", "2026-11-12"),
        op("7", "DBIT", "2026-11-18"),
    ]);
    m.service.soldes.insert("u-courant".into(), json!([solde("CLBD", "100")]));
    // un premier essai où seul le solde répond ne fait pas perdre l'historique
    m.service.refuser("GET /accounts/u-courant/transactions", 400, "ASPSP_ERROR");
    assert_eq!(m.maj("2026-11-19").historiques_illisibles, 1);
    m.service.reponses.remove("GET /accounts/u-courant/transactions");
    assert_eq!((m.maj("2026-11-20").ajoutees, m.service.relecture("u-courant")["strategy"].as_str()), (2, "longest"));
    assert_eq!(m.ops("2026-11-20", &id), ["2026-10-28 1500,00", "2026-11-18 -7,00"]);
    // ensuite, la lecture reprend avant la dernière opération, même après un nouvel accord
    m.connecter("Banque Exemple", courant_api("u-courant"), "2027-10-01T00:00:00Z");
    assert_eq!(m.maj("2026-11-27").ajoutees, 0);
    assert_eq!(m.service.relecture("u-courant")["date_from"], "2026-10-24");
}

#[test]
fn releve_importe_sur_un_compte_connecte() {
    // il commence après la dernière lecture de la banque : ce qui manque entre les deux lui est redemandé
    let mut m = Monde::depuis_une_photo();
    m.maj("2026-11-20"); // dernière opération : le salaire du 15/11
    let cible = Cible { compte_id: Some(COURANT.into()), ..Default::default() };
    importer(&m, "Date;Libellé;Montant\n26/11/2026;MARCHE;-12,00\n", &cible, "2026-11-27");
    m.service.donner("u-courant", vec![
        op("1500", "CRDT", "2026-11-15"),
        op("8", "DBIT", "2026-11-22"),
        op("12", "DBIT", "2026-11-26"),
        op("5", "DBIT", "2026-11-28"),
    ]);
    m.maj("2026-11-30");
    assert_eq!(m.service.relecture("u-courant")["date_from"], "2026-10-21");
    assert_eq!(m.ops("2026-11-30", COURANT), ["2026-11-22 -8,00", "2026-11-28 -5,00"]);
    m.maj("2026-12-04");
    assert_eq!(m.service.relecture("u-courant")["date_from"], "2026-11-03");
}

#[test]
fn compte_en_devise_laisse_de_cote() {
    let m = Monde::depuis_une_photo();
    m.accord(&[courant(), avec(livret(), json!({ "devise": "USD" }))]);
    let b = m.maj("2026-11-20");
    assert_eq!((b.comptes_ignores, b.comptes_gardes), (1, 1));
    assert!(!m.service.appels().iter().any(|a| a.demande.contains("u-livret")));
}

#[test]
fn compte_sans_nom() {
    // rien plutôt qu'un code : l'app affiche alors le type du compte
    let m = Monde::neuf();
    m.accord(&[avec(courant(), json!({ "nom": "" }))]);
    m.maj("2026-11-20");
    assert_eq!(m.comptes("2026-11-20")["00000000000001234567801"]["compte"], "");
}

// ---------- export ----------

#[test]
fn bascule_depuis_un_ancien_export() {
    let m = Monde::depuis_une_photo();
    let b = m.maj("2026-11-20");
    let comptes = m.comptes("2026-11-20");
    assert_eq!(comptes[COURANT]["solde"], "1234,50"); // CLBD prioritaire
    assert_eq!(comptes[COURANT]["compte"], "COMPTE COURANT"); // son nom est gardé
    assert_eq!(comptes[LIVRET]["type_compte"], "SAVINGS");
    assert!(comptes.contains_key(CARTE)); // carte sans numéro : identifiant stable

    assert_eq!(m.ops("2026-11-20", COURANT), ["2026-11-10 -20,00", "2026-11-15 1500,00", "2026-11-21 -9,99 à venir"]);
    // carte nouvelle : tout l'historique, en attente compris
    assert_eq!(m.achats("2026-11-20"), ["2026-11-30 2026-11-03 -30,00 ACHAT TEST", "2026-10-31 2026-10-20 -12,00 ACHAT TEST"]);

    assert_eq!((b.rattaches, b.nouveaux, b.deja_exportees), (2, 1, 2));
    assert_eq!((b.ajoutees, b.a_venir, b.achats_carte), (3, 2, 2));
    assert_eq!(b.periode, Some(("2026-10-31".into(), "2026-11-15".into())));
    assert_eq!(m.service.relecture("u-courant")["date_from"], "2026-10-16"); // le 10/11, et 25 jours avant
    assert_eq!(m.service.relecture("u-carte")["strategy"], "longest");
}

#[test]
fn colonnes_banque_et_date_du_solde() {
    let m = Monde::depuis_une_photo();
    m.accord(&[courant()]);
    m.maj("2026-11-20");
    let texte = m.texte("exports/comptes-2026-11-20.csv");
    assert_eq!(texte.lines().next(), Some("\u{feff}compte_id;compte;type_compte;solde;devise;banque;solde_au"));
    // le livret, gardé de l'ancien export, garde aussi la date de son solde
    assert_eq!(m.solde("2026-11-20", COURANT), "1234,50 au 2026-11-20");
    assert_eq!(m.solde("2026-11-20", LIVRET), "50,00 au 2026-11-10");
    m.maj("2026-11-27");
    assert_eq!(m.solde("2026-11-27", LIVRET), "50,00 au 2026-11-10");
    assert_eq!(m.comptes("2026-11-27")[LIVRET]["banque"], "Banque Exemple");
}

#[test]
fn csv_lisible_par_un_tableur() {
    let mut m = Monde::neuf();
    m.accord(&[avec(courant(), json!({ "nom": "Compte ; \"joint\"" }))]);
    m.service.donner("u-courant", vec![avec(op("5", "DBIT", "2026-11-12"), json!({ "remittance_information": ["CAFÉ, L'ÉTÉ ; \"bis\""] }))]);
    m.maj("2026-11-20");
    let ligne = "00000000000001234567801;\"Compte ; \"\"joint\"\"\";CHECKING;2026-11-12;;-5,00;\"CAFÉ, L'ÉTÉ ; \"\"bis\"\"\";\"CAFÉ, L'ÉTÉ ; \"\"bis\"\"\";;;\r\n";
    let texte = m.texte("exports/operations-2026-11-20.csv");
    assert!(texte.starts_with("\u{feff}compte_id;compte;type_compte;date;date_operation;montant;libelle;libelle_brut;type;categorie;a_venir\r\n"));
    assert!(texte.ends_with(ligne), "{texte}");
}

#[test]
fn comptes_absents_de_l_open_banking_gardes() {
    // l'open banking ne donne pas les livrets : on garde ceux du dernier export, avec leur dernier solde
    let m = Monde::depuis_une_photo();
    m.accord(&[courant(), carte()]);
    let b = m.maj("2026-11-20");
    let livret = &m.comptes("2026-11-20")[LIVRET];
    assert_eq!((livret["type_compte"].as_str(), livret["solde"].as_str()), ("SAVINGS", "50,00"));
    assert_eq!((b.comptes, b.comptes_gardes), (3, 1));
}

#[test]
fn photos_pas_additionnees() {
    // une photo plus ancienne contient la même opération : elle ne compte qu'une fois
    let m = Monde::depuis_une_photo();
    m.exporter("operations-2026-11-08.csv", &["00012345678;;;2026-11-10;;-20,00;CB COURSES;;;;"]);
    assert_eq!(m.maj("2026-11-20").deja_exportees, 2); // la 2e opération identique reste nouvelle
}

#[test]
fn carte_differee_reprise_sans_date_future() {
    // dernière photo : achat carte du 03/11 prélevé le 30/11 (date future le jour de la bascule)
    let mut m = Monde::depuis_une_photo();
    m.exporter("operations-2026-11-10.csv", &[
        "00012345678;;;2026-11-10;;-20,00;;;;;",
        "00012345678-CB;;CARD;2026-11-30;2026-11-03;-30,00;;;DEFERRED_CARD;;",
    ]);
    m.service.donner("u-carte", vec![
        achat("5", "2026-09-15", "W"),  // prélevé le 30/09 : avant les deux derniers relevés, écarté
        achat("12", "2026-10-15", "X"), // prélevé le 31/10 : relevé précédent, absent de l'historique
        achat("30", "2026-11-03", "Y"), // déjà exporté
        achat("8", "2026-11-21", "Z"),  // nouveau, prélevé le 31/12
    ]);
    let b = m.maj("2026-11-21");
    assert!(m.service.relecture("u-carte")["date_from"].as_str() <= "2026-11-21");
    assert_eq!(m.achats("2026-11-21"), ["2026-10-31 2026-10-15 -12,00 X", "2026-12-31 2026-11-21 -8,00 Z"]);
    assert_eq!(m.ops("2026-11-21", "00012345678-CB").len(), 2);
    assert_eq!(b.historiques_illisibles, 0);
}

/// Ce que la carte donne, mise à jour après mise à jour.
fn carte_au_fil_des_jours(etapes: &[(&str, Vec<Value>)]) -> (Monde, Vec<Vec<String>>) {
    let mut m = Monde::depuis_une_photo();
    let ajoutes = etapes.iter().map(|(jour, achats)| {
        m.service.donner("u-carte", achats.clone());
        m.maj(jour);
        m.achats(jour)
    });
    let ajoutes = ajoutes.collect();
    (m, ajoutes)
}

#[test]
fn achat_carte_signale_en_retard_repris() {
    // lundi 21/12 : la banque a déjà l'achat du 21/12 (prélevé fin janvier), pas encore celui du 18/12
    let deux = vec![achat("10", "2026-12-15", "A"), achat("20", "2026-12-21", "B")];
    // lundi 28/12 : l'achat du 18/12, prélevé fin décembre, arrive enfin ; les deux autres reviennent aussi
    let trois = [deux.clone(), vec![achat("30", "2026-12-18", "C")]].concat();
    let (_, ajoutes) = carte_au_fil_des_jours(&[("2026-12-21", deux), ("2026-12-28", trois)]);
    assert_eq!(ajoutes[1], ["2026-12-31 2026-12-18 -30,00 C"]);
}

#[test]
fn carte_rien_de_neuf_rien_de_repris() {
    // une semaine sans nouvel achat : les achats des deux derniers relevés, relus, ne reviennent pas en double
    let deux = vec![achat("10", "2026-12-15", "A"), achat("20", "2026-12-21", "B")];
    let (_, ajoutes) = carte_au_fil_des_jours(&[("2026-12-21", deux.clone()), ("2026-12-28", deux)]);
    assert!(ajoutes[1].is_empty());
}

#[test]
fn carte_sans_achat_depuis_longtemps() {
    // cinq semaines sans achat carte : la relecture ne remonte pas au-delà des 90 jours que la banque doit donner sans
    // nouvelle validation, sinon elle peut refuser et plus aucun achat carte ne serait exporté
    let un = vec![achat("10", "2026-12-15", "A")];
    let (m, _) = carte_au_fil_des_jours(&[("2026-12-21", un.clone()), ("2027-01-25", un)]);
    assert_eq!(m.service.relecture("u-carte")["date_from"], "2026-10-28"); // 25/01 moins 89 jours
}

#[test]
fn meme_releve_meme_montant_le_bon_achat_ajoute() {
    // deux achats de 2,50 € prélevés fin décembre, la banque cite d'abord le nouveau : c'est lui qui est ajouté, avec sa
    // date et son libellé (sinon le café serait exporté deux fois et la boulangerie perdue)
    let cafe = achat("2.50", "2026-12-03", "CAFE DU COIN");
    let pain = achat("2.50", "2026-12-05", "BOULANGERIE");
    let (_, ajoutes) = carte_au_fil_des_jours(&[("2026-12-07", vec![cafe.clone()]), ("2026-12-14", vec![pain, cafe])]);
    assert_eq!(ajoutes[1], ["2026-12-31 2026-12-05 -2,50 BOULANGERIE"]);
}

#[test]
fn deux_achats_identiques_restent_deux() {
    // deux cafés le même jour au même endroit, le second signalé une semaine plus tard : ni fusionnés ni doublés
    let cafe = achat("2.50", "2026-12-03", "CAFE DU COIN");
    let deux = vec![cafe.clone(), cafe.clone()];
    let (_, ajoutes) =
        carte_au_fil_des_jours(&[("2026-12-07", vec![cafe]), ("2026-12-14", deux.clone()), ("2026-12-21", deux)]);
    assert_eq!(ajoutes[1], ["2026-12-31 2026-12-03 -2,50 CAFE DU COIN"]);
    assert!(ajoutes[2].is_empty());
}

#[test]
fn libelle_change_d_un_appel_a_l_autre() {
    // la banque complète le libellé d'un achat déjà exporté : il est reconnu à sa date d'achat
    let (_, ajoutes) = carte_au_fil_des_jours(&[
        ("2026-12-07", vec![achat("2.50", "2026-12-03", "CAFE")]),
        ("2026-12-14", vec![achat("2.50", "2026-12-05", "CAFE"), achat("2.50", "2026-12-03", "CAFE DU COIN")]),
    ]);
    assert_eq!(ajoutes[1], ["2026-12-31 2026-12-05 -2,50 CAFE"]);
}

#[test]
fn date_d_achat_decalee_d_un_appel_a_l_autre() {
    // la banque date un achat déjà exporté du lendemain : il est reconnu à son libellé
    let (_, ajoutes) = carte_au_fil_des_jours(&[
        ("2026-12-07", vec![achat("2.50", "2026-12-03", "CAFE DU COIN")]),
        ("2026-12-14", vec![achat("2.50", "2026-12-05", "BOULANGERIE"), achat("2.50", "2026-12-04", "CAFE DU COIN")]),
    ]);
    assert_eq!(ajoutes[1], ["2026-12-31 2026-12-05 -2,50 BOULANGERIE"]);
}

/// Ce que le compte courant ajoute, mise à jour après mise à jour.
fn courant_au_fil_des_jours(etapes: &[(&str, Vec<Value>)]) -> Vec<Vec<String>> {
    let mut m = Monde::neuf();
    m.accord(&[courant()]);
    let ajoutees = etapes.iter().map(|(jour, operations)| {
        m.service.donner("u-courant", operations.clone());
        m.maj(jour);
        m.ops(jour, "00000000000001234567801")
    });
    ajoutees.collect()
}

#[test]
fn operation_signalee_en_retard_reprise() {
    // le 13, la banque a déjà l'opération du 12, pas encore celle du 9 : elle arrive avec la mise à jour suivante
    let une = vec![op("10", "DBIT", "2026-11-12")];
    let trois = vec![op("10", "DBIT", "2026-11-12"), op("25", "DBIT", "2026-11-09"), op("7", "DBIT", "2026-11-18")];
    let ajoutees = courant_au_fil_des_jours(&[("2026-11-13", une), ("2026-11-20", trois.clone()), ("2026-11-27", trois)]);
    assert_eq!(ajoutees[1], ["2026-11-09 -25,00", "2026-11-18 -7,00"]);
    assert!(ajoutees[2].is_empty());
}

#[test]
fn operation_redatee_comptee_une_fois() {
    // la banque déplace une opération déjà exportée du 12 au 14 : une seule, même quand le 12 sort de la période relue
    let garage = |date: &str| avec(op("42.50", "DBIT", date), json!({ "remittance_information": ["GARAGE"] }));
    let ajoutees = courant_au_fil_des_jours(&[
        ("2026-11-13", vec![garage("2026-11-12")]),
        ("2026-11-20", vec![garage("2026-11-14"), op("7", "DBIT", "2026-11-18")]),
        ("2026-11-29", vec![garage("2026-11-14"), op("7", "DBIT", "2026-11-18"), op("3", "DBIT", "2026-11-29")]),
        ("2026-12-04", vec![garage("2026-11-14"), op("7", "DBIT", "2026-11-18"), op("3", "DBIT", "2026-11-29"), op("8", "DBIT", "2026-12-03")]),
    ]);
    assert_eq!(ajoutees[1..], [vec!["2026-11-18 -7,00"], vec!["2026-11-29 -3,00"], vec!["2026-12-03 -8,00"]]);
}

#[test]
fn meme_montant_quelques_jours_apres_reste_une_autre_operation() {
    // la banque donne toujours la première : la seconde n'est pas la même, redatée
    let cafes = |jours: &[&str]| jours.iter().map(|j| op("1.50", "DBIT", j)).collect::<Vec<_>>();
    let ajoutees = courant_au_fil_des_jours(&[
        ("2026-11-13", cafes(&["2026-11-11", "2026-11-12"])),
        ("2026-11-17", cafes(&["2026-11-11", "2026-11-12", "2026-11-13", "2026-11-16"])),
    ]);
    assert_eq!(ajoutees[1], ["2026-11-13 -1,50", "2026-11-16 -1,50"]);
}

#[test]
fn achat_carte_redate_apres_l_arrete() {
    // acheté le 20, redaté du 21 : il passe au prélèvement suivant, mais reste un seul achat
    let (_, ajoutes) = carte_au_fil_des_jours(&[
        ("2026-12-21", vec![achat("10", "2026-12-20", "A")]),
        ("2026-12-28", vec![achat("10", "2026-12-21", "A"), achat("5", "2026-12-27", "B")]),
        ("2027-02-02", vec![achat("10", "2026-12-21", "A"), achat("5", "2026-12-27", "B"), achat("8", "2027-01-25", "C")]),
    ]);
    assert_eq!(ajoutes[1..], [vec!["2027-01-31 2026-12-27 -5,00 B"], vec!["2027-02-28 2027-01-25 -8,00 C"]]);
}

#[test]
fn ecriture_datee_d_avance() {
    // une écriture datée du mois prochain ne fait pas sauter celles qui arrivent avant elle
    let mut m = Monde::neuf();
    m.accord(&[courant()]);
    m.service.donner("u-courant", vec![op("10", "DBIT", "2026-12-15")]);
    m.maj("2026-11-20");
    m.service.donner("u-courant", vec![op("10", "DBIT", "2026-12-15"), op("6", "DBIT", "2026-11-24")]);
    m.maj("2026-11-27");
    assert_eq!(m.service.relecture("u-courant")["date_from"], "2026-10-26"); // le 20/11, et 25 jours avant
    assert_eq!(m.ops("2026-11-27", "00000000000001234567801"), ["2026-11-24 -6,00"]);
}

#[test]
fn diagnostic_sans_donnee() {
    let m = Monde::depuis_une_photo();
    m.maj("2026-11-20");
    let texte = m.texte("exports/diagnostic-2026-11-20.txt");
    assert_eq!(texte, "Diagnostic export Enable Banking du 2026-11-20 (aucun montant, libellé ni numéro de compte)\n\
        \n\
        Banque : Banque Exemple\n\
        Accord de la banque valable jusqu'au 01/05/2027 (162 jours)\n\
        Comptes : 3 (rattachés à l'historique : 2, nouveaux : 1, gardés du dernier export car absents de l'open banking : 0)\n\
        Types : CARD 1, CHECKING 1, SAVINGS 1\n\
        Nouvelles opérations : 3 (du 2026-10-31 au 2026-11-15), à venir : 2\n\
        Achats carte à débit différé : 2\n\
        Déjà exportées, non reprises : 2\n\
        Opérations gardées d'un export du même jour : 0\n\
        Soldes illisibles : 0, historiques illisibles : 0, opérations illisibles : 0\n");
}

#[cfg(unix)]
#[test]
fn fichiers_lisibles_par_cette_session_seulement() {
    use std::os::unix::fs::PermissionsExt;
    let mut m = Monde::depuis_une_photo();
    m.connecter("Banque Témoin", json!([]), "2027-05-01T00:00:00Z");
    banque::enregistrer_application(m.racine(), &application(json!({})), &format!("{APPLICATION}.pem"), &pem_pkcs8()).unwrap();
    m.maj("2026-11-20");
    let droits = |chemin: &Path| fs::metadata(chemin).unwrap().permissions().mode() & 0o777;
    let eb = m.racine().join("enablebanking");
    assert_eq!(droits(&eb), 0o700);
    let jour = |f: &Path| f.to_str().unwrap().contains("2026-11-20");
    let exports: Vec<_> = fichiers(&m.racine().join("exports")).into_iter().filter(|f| jour(f)).collect();
    assert_eq!(exports.len(), 3);
    let secrets = ["cle.pem", "reglages.json", "session.json"].map(|n| eb.join(n));
    for f in exports.iter().chain(&secrets) {
        assert_eq!(droits(f), 0o600, "{}", f.display());
    }
    // écriture par renommage : aucun fichier temporaire ne reste
    assert!(fichiers(&eb).iter().chain(&fichiers(&m.racine().join("exports"))).all(|f| f.extension().unwrap() != "tmp"));
}

fn fichiers(dossier: &Path) -> Vec<std::path::PathBuf> {
    fs::read_dir(dossier).into_iter().flatten().map(|e| e.unwrap().path()).collect()
}

#[test]
fn meme_jour_complete_sans_doublon() {
    let m = Monde::depuis_une_photo();
    m.maj("2026-11-20");
    let avant = m.texte("exports/operations-2026-11-20.csv");
    let b = m.maj("2026-11-20"); // 2e mise à jour le même jour : rien de neuf
    let trie = |t: &str| {
        let mut l: Vec<String> = t.lines().map(String::from).collect();
        l.sort();
        l
    };
    assert_eq!(trie(&avant), trie(&m.texte("exports/operations-2026-11-20.csv")));
    assert_eq!((b.ajoutees, b.a_venir), (0, 2));
}

#[test]
fn photo_du_jour_gardee() {
    let m = Monde::depuis_une_photo();
    m.exporter("operations-2026-11-20.csv", &[
        "00012345679;;SAVINGS;2026-11-18;;100,00;VIR LIVRET;;;;",
        "00012345678;;CHECKING;2026-11-10;;-20,00;CB COURSES;;;;",
    ]);
    m.maj("2026-11-20");
    assert_eq!(m.ops("2026-11-20", LIVRET), ["2026-11-18 100,00"]);
    // complété, le fichier reste une photo de tout l'historique : les courses du 10/11, déjà dans celle du
    // 10/11, ne comptent pas deux fois (2 : celles de la photo et la 2e opération identique que la banque ajoute)
    assert!(m.texte("exports/diagnostic-2026-11-20.txt").starts_with("Diagnostic export Enable Banking ajouté à la photo du 2026-11-20"));
    let courses = |m: &Monde| {
        let ops = maille_core::resume::analyser(m.racine()).unwrap().ops;
        ops.iter().filter(|o| o.compte == COURANT && o.cts == -2000).count()
    };
    assert_eq!(courses(&m), 2);
    // la semaine suivante, elles sont toutes les deux reconnues
    assert_eq!(m.maj("2026-11-27").ajoutees, 0);
    assert_eq!(courses(&m), 2);
}

#[test]
fn l_app_relit_les_exports_sans_doublon() {
    let mut m = Monde::depuis_une_photo();
    m.maj("2026-11-20");
    m.maj("2026-11-20");
    m.service.donner("u-courant", vec![op("1500", "CRDT", "2026-11-15"), op("9.99", "DBIT", "2026-11-21")]);
    m.maj("2026-11-27");
    let p = maille_core::charger(m.racine(), jour("2026-11-27"), "2026-11-27T12:00:00".into()).unwrap();
    let a = maille_core::resume::analyser(m.racine()).unwrap();
    // café, courses (deux fois), salaire, prélèvement, achat carte prélevé le 31/10
    let mut cts: Vec<i64> = a.ops.iter().map(|o| o.cts).collect();
    cts.sort();
    assert_eq!(cts, [-2000, -2000, -1200, -999, -400, 150000]);
    assert_eq!(a.a_venir.iter().map(|o| o.cts).collect::<Vec<_>>(), [-3000]); // le prélèvement est passé
    let courant = p.comptes.iter().find(|c| c.id == COURANT).unwrap();
    assert_eq!((courant.banque.as_deref(), courant.solde), (Some("Banque Exemple"), Some(1234.5)));
    assert_eq!(courant.solde_au.as_deref(), Some("2026-11-27"));
}

// ---------- réponses incomplètes ----------

#[test]
fn solde_illisible_le_dernier_connu_reste() {
    let mut m = Monde::depuis_une_photo();
    m.maj("2026-11-20");
    m.service.refuser("GET /accounts/u-courant/balances", 400, "ASPSP_ERROR");
    let b = m.maj("2026-11-27");
    assert_eq!(m.solde("2026-11-27", COURANT), "1234,50 au 2026-11-20");
    assert_eq!((b.soldes_illisibles, b.historiques_illisibles), (1, 0));
    assert!(matches!(&b.banques[0].probleme, Some(Probleme::Erreur { message }) if message.starts_with("Tout n'a pas pu être relu.")));
    // un solde en devise ne passe pas pour des euros
    m.service.reponses.clear();
    m.service.soldes.insert("u-courant".into(), json!([{ "balance_type": "CLBD", "balance_amount": { "amount": "7", "currency": "USD" } }]));
    m.maj("2026-11-28");
    assert_eq!(m.solde("2026-11-28", COURANT), "1234,50 au 2026-11-20");
}

#[test]
fn historique_illisible_les_autres_comptes_passent() {
    let mut m = Monde::depuis_une_photo();
    m.maj("2026-11-20");
    m.service.refuser("GET /accounts/u-courant/transactions", 400, "ASPSP_ERROR");
    m.service.donner("u-carte", vec![achat("8", "2026-11-24", "LIVRES")]);
    let b = m.maj("2026-11-27");
    assert_eq!((b.historiques_illisibles, b.ajoutees, b.a_venir), (1, 1, 0));
    assert_eq!(m.achats("2026-11-27"), ["2026-12-31 2026-11-24 -8,00 LIVRES"]);
    // le prélèvement annoncé la semaine d'avant est passé, ce que la banque n'a pas pu dire : il n'est plus à venir
    assert!(m.ops("2026-11-27", COURANT).is_empty());
}

#[test]
fn a_venir_d_un_compte_non_relu_garde() {
    let mut m = Monde::depuis_une_photo();
    let futur = avec(op("45", "DBIT", "2026-12-05"), json!({ "status": "PDNG" }));
    m.service.donner("u-courant", vec![futur.clone()]);
    m.maj("2026-11-20");
    m.service.refuser("GET /accounts/u-courant/transactions", 400, "ASPSP_ERROR");
    m.maj("2026-11-27");
    assert_eq!(m.ops("2026-11-27", COURANT), ["2026-12-05 -45,00 à venir"]);
    m.service.reponses.clear();
    m.service.donner("u-courant", vec![]);
    m.maj("2026-11-28");
    assert!(m.ops("2026-11-28", COURANT).is_empty()); // relu : la banque ne l'annonce plus
}

#[test]
fn compte_sans_mouvement_depuis_longtemps() {
    // un livret sans opération depuis des mois, mais relu entre-temps : rien à combler, on reste dans les 90 jours
    let mut m = Monde::depuis_une_photo();
    m.exporter("operations-2026-11-10.csv", &["00012345679;;;2026-03-01;;50,00;VIR LIVRET;;;;"]);
    m.service.donner("u-carte", vec![]);
    m.maj("2026-11-20");
    assert_eq!(m.service.relecture("u-livret")["date_from"], "2026-08-23"); // 20/11 moins 89 jours

    // pas relu depuis plus de trois mois : le trou est redemandé en entier
    m.maj("2027-03-10");
    assert_eq!(m.service.relecture("u-livret")["date_from"], "2026-02-04"); // le 01/03, et 25 jours avant
}

/// Vrai si la mise à jour dit qu'il manque la période du `du` au `au` (JJ/MM/AAAA).
fn dit_le_trou(b: &Bilan, du: &str, au: &str) -> bool {
    matches!(&b.banques[0].probleme, Some(Probleme::Incomplet { message }) if message.contains(&format!("entre le {du} et le {au}")))
}

/// Un compte relu le 20/11, puis le 10/03 : la banque ne remonte qu'au 11/12.
fn pas_relu_depuis_trois_mois() -> (Monde, Bilan) {
    let mut m = Monde::neuf();
    m.accord(&[courant()]);
    m.service.donner("u-courant", vec![op("10", "DBIT", "2026-11-18")]);
    m.maj("2026-11-20");
    m.service.limite = Some("2026-12-11");
    m.service.donner("u-courant", vec![op("12", "DBIT", "2027-01-05"), op("9", "DBIT", "2027-03-08")]);
    let b = m.maj("2027-03-10");
    (m, b)
}

#[test]
fn trou_de_plus_de_trois_mois_dit_puis_comble() {
    let (mut m, b) = pas_relu_depuis_trois_mois();
    let compte = "00000000000001234567801";
    // ce que la banque donne est pris, et la période qui manque se dit, tant qu'elle manque
    assert_eq!(m.ops("2027-03-10", compte), ["2027-01-05 -12,00", "2027-03-08 -9,00"]);
    assert!(dit_le_trou(&b, "20/11/2026", "11/12/2026"));
    m.service.limite = Some("2026-12-13");
    assert!(dit_le_trou(&m.maj("2027-03-12"), "20/11/2026", "13/12/2026"));

    // nouvel accord : la banque redonne tout
    m.service.limite = None;
    let tout = [("40", "2026-11-30"), ("12", "2027-01-05"), ("9", "2027-03-08")];
    m.service.donner("u-courant", tout.map(|(montant, date)| op(montant, "DBIT", date)).to_vec());
    assert_eq!(m.maj("2027-03-13").banques[0].probleme, None);
    assert_eq!(m.ops("2027-03-13", compte), ["2026-11-30 -40,00"]);
    m.maj("2027-03-14");
    assert_eq!(m.service.relecture("u-courant")["date_from"], "2027-02-11"); // le 08/03, et 25 jours avant
}

#[test]
fn trou_comble_par_un_releve() {
    let (mut m, _) = pas_relu_depuis_trois_mois();
    let cible = Cible { compte_id: Some("00000000000001234567801".into()), ..Default::default() };
    importer(&m, "Date;Libellé;Montant\n25/11/2026;A;-4,00\n05/12/2026;B;-5,00\n12/12/2026;C;-6,00\n", &cible, "2027-03-11");
    m.service.limite = Some("2026-12-13");
    assert_eq!(m.maj("2027-03-12").banques[0].probleme, None);
    m.maj("2027-03-13");
    assert_eq!(m.service.relecture("u-courant")["date_from"], "2027-02-11");
}

#[test]
fn carte_pas_relue_depuis_trois_mois() {
    // l'achat du 21/12 est prélevé le 31/01 : ce n'est pas une raison pour oublier ceux d'avant le 21/01
    let (un, dernier) = (achat("10", "2026-12-21", "A"), achat("30", "2027-04-02", "C"));
    let (mut m, _) = carte_au_fil_des_jours(&[("2026-12-21", vec![un.clone()])]);
    m.service.limite = Some("2027-01-21");
    m.service.donner("u-carte", vec![dernier.clone()]);
    assert!(dit_le_trou(&m.maj("2027-04-20"), "21/12/2026", "21/01/2027"));
    assert_eq!(m.achats("2027-04-20"), ["2027-04-30 2027-04-02 -30,00 C"]);
    m.service.limite = None;
    m.service.donner("u-carte", vec![un, achat("20", "2027-01-05", "B"), dernier]);
    assert_eq!(m.maj("2027-04-21").banques[0].probleme, None);
    assert_eq!(m.achats("2027-04-21"), ["2027-01-31 2027-01-05 -20,00 B"]);
}

// ---------- plusieurs banques ----------

/// Compte d'une deuxième banque, tel que l'API le donne.
fn compte_temoin() -> Value {
    json!([{
        "uid": "t-courant", "identification_hash": "t1", "account_id": { "iban": "FR7699999000010009876543250" },
        "name": "ANNA FICTIVE", "details": "Compte joint", "cash_account_type": "CACC", "currency": "EUR",
    }])
}
const TEMOIN: &str = "99999000010009876543250";

#[test]
fn deux_banques_dont_une_expiree() {
    let mut m = Monde::depuis_une_photo();
    let (_, etat) = m.connecter("Banque Témoin", compte_temoin(), "2026-11-30T00:00:00Z");
    assert!(etat.id.starts_with("session-") && etat.comptes == 1);
    m.service.donner("t-courant", vec![op("7", "DBIT", "2026-11-18"), avec(op("3", "DBIT", "2026-12-20"), json!({ "status": "PDNG" }))]);
    m.service.soldes.insert("t-courant".into(), json!([solde("CLBD", "10")]));

    // les deux répondent : un seul fichier de chaque
    let b = m.maj("2026-11-20");
    assert_eq!(b.banques.iter().map(|b| (b.banque.as_str(), b.jours, b.probleme.is_none())).collect::<Vec<_>>(), [
        ("Banque Exemple", 162, true),
        ("Banque Témoin", 10, true),
    ]);
    assert_eq!((b.comptes, b.ajoutees), (4, 4));
    assert_eq!(m.comptes("2026-11-20")[TEMOIN]["compte"], "Compte joint");

    // la deuxième expire : elle n'est plus appelée, et ne perd ni son compte, ni son solde, ni ce qu'elle annonçait
    let avant = m.service.appels().len();
    m.service.donner("u-courant", vec![op("2", "DBIT", "2026-12-08")]);
    let b = m.maj("2026-12-10");
    assert_eq!((b.banques[0].probleme.clone(), b.banques[1].probleme.clone()), (None, Some(Probleme::AccordExpire)));
    assert!(!m.service.appels()[avant..].iter().any(|a| a.demande.contains("t-courant")));
    assert_eq!((m.solde("2026-12-10", COURANT), m.solde("2026-12-10", TEMOIN)), ("1234,50 au 2026-12-10".into(), "10,00 au 2026-11-20".into()));
    assert_eq!(m.comptes("2026-12-10")[TEMOIN]["banque"], "Banque Témoin");
    assert_eq!(m.ops("2026-12-10", COURANT), ["2026-12-08 -2,00"]);
    assert_eq!(m.ops("2026-12-10", TEMOIN), ["2026-12-20 -3,00 à venir"]);
    assert_eq!(b.comptes_gardes, 1);

    // reconnectée, elle reprend où elle en était
    m.connecter("Banque Témoin", compte_temoin(), "2027-05-30T00:00:00Z");
    m.service.donner("t-courant", vec![op("7", "DBIT", "2026-11-18"), op("4", "DBIT", "2026-12-02")]);
    assert_eq!(m.maj("2026-12-14").banques.iter().filter(|b| b.probleme.is_some()).count(), 0);
    assert_eq!(m.ops("2026-12-14", TEMOIN), ["2026-12-02 -4,00"]);
}

#[test]
fn toutes_les_banques_en_echec_rien_n_est_ecrit() {
    let mut m = Monde::depuis_une_photo();
    let avant = fichiers(&m.racine().join("exports")).len();
    m.service.refuser("GET /accounts/u-courant/balances", 401, "EXPIRED_SESSION");
    assert_eq!(m.maj("2026-11-20").banques[0].probleme, Some(Probleme::AccordExpire));
    let b = banque::mettre_a_jour(m.racine(), &m.service, jour("2027-05-02"), midi("2027-05-02"), false).unwrap();
    assert_eq!((b.banques[0].jours, b.banques[0].probleme.clone()), (0, Some(Probleme::AccordExpire)));
    m.service.coupe = true;
    let b = m.maj("2026-11-20");
    assert_eq!(b.banques[0].probleme, Some(Probleme::Erreur { message: "Pas de connexion.".into() }));
    assert_eq!((b.comptes, b.ajoutees, b.periode), (0, 0, None));
    assert_eq!(fichiers(&m.racine().join("exports")).len(), avant);
    // ce que l'interface reçoit
    assert_eq!(serde_json::to_value(Probleme::AccordExpire).unwrap(), json!({ "type": "accord_expire" }));
    assert_eq!(serde_json::to_value(&b.banques[0].probleme).unwrap(), json!({ "type": "erreur", "message": "Pas de connexion." }));
}

#[test]
fn accord_illisible_les_autres_banques_passent() {
    let m = Monde::depuis_une_photo();
    m.ecrire("enablebanking/session-abc.json", "{ tronqué");
    let b = m.maj("2026-11-20");
    assert_eq!(b.banques[0].probleme, None);
    assert!(matches!(&b.banques[1].probleme, Some(Probleme::Erreur { message }) if message.contains("Retire cette banque")));
    banque::retirer_banque(m.racine(), &m.service, "session-abc").unwrap();
    assert_eq!(banque::etat(m.racine(), midi("2026-11-20")).unwrap().connexions.len(), 1);
}

#[test]
fn compte_donne_par_deux_banques_lu_une_fois() {
    // un agrégateur connecté en plus de la banque donne le même compte
    let mut m = Monde::depuis_une_photo();
    let compte = json!([{ "uid": "a-courant", "account_id": { "iban": IBAN_COURANT }, "cash_account_type": "CACC", "currency": "EUR" }]);
    m.connecter("Agrégateur", compte, "2027-05-01T00:00:00Z");
    let b = m.maj("2026-11-20");
    assert_eq!((b.comptes, b.ajoutees), (3, 3));
    assert!(!m.service.appels().iter().any(|a| a.demande.contains("a-courant")));
}

#[test]
fn aucune_banque() {
    let m = Monde::neuf();
    fs::remove_file(m.racine().join("enablebanking/session.json")).unwrap();
    let r = banque::mettre_a_jour(m.racine(), &m.service, jour("2026-11-20"), midi("2026-11-20"), false);
    assert!(refus(r).starts_with("Aucune banque connectée."));
    let vide = tempfile::tempdir().unwrap();
    let e = banque::etat(vide.path(), midi("2026-11-20")).unwrap();
    assert!(e.application.is_none() && e.connexions.is_empty());
    assert!(fichiers(vide.path()).is_empty());
}

// ---------- demandes à l'API ----------

#[test]
fn reprises_sur_erreur_du_serveur() {
    let m = Monde::depuis_une_photo();
    *m.service.pannes.lock().unwrap() = 2;
    assert_eq!(m.maj("2026-11-20").banques[0].probleme, None);
    assert_eq!(*m.service.pauses.lock().unwrap(), [2, 4]);

    let mut m = Monde::depuis_une_photo();
    m.accord(&[courant()]);
    m.service.refuser("GET /accounts/u-courant/balances", 502, "ASPSP_ERROR");
    m.service.refuser("GET /accounts/u-courant/transactions", 429, "ASPSP_RATE_LIMIT_EXCEEDED");
    let b = m.maj("2026-11-20");
    // trois essais pour l'erreur du serveur, un seul pour le refus
    let nb = |fin: &str| m.service.appels().iter().filter(|a| a.demande.ends_with(fin)).count();
    assert_eq!((nb("/balances"), nb("/transactions")), (3, 1));
    let message = "La banque limite le nombre de mises à jour par jour. Réessaie dans quelques heures.";
    assert_eq!(b.banques[0].probleme, Some(Probleme::Erreur { message: message.into() }));
}

#[test]
fn presence_de_la_personne() {
    let mut m = Monde::depuis_une_photo();
    let psu = |a: &Appel| -> Vec<String> {
        a.entetes.iter().filter(|(n, _)| n.starts_with("Psu-")).map(|(n, v)| format!("{n}: {v}")).collect()
    };
    let maj = |m: &Monde| banque::mettre_a_jour(m.racine(), &m.service, jour("2026-11-20"), midi("2026-11-20"), true).unwrap();
    m.maj("2026-11-20"); // en son absence : rien
    assert!(m.service.appels().iter().all(|a| psu(a).is_empty()));

    // lancée par la personne : le nom de l'app, et jamais d'adresse IP
    m.service.appels.lock().unwrap().clear();
    maj(&m);
    assert!(m.service.appels().iter().all(|a| psu(a) == [concat!("Psu-User-Agent: Maille/", env!("CARGO_PKG_VERSION"))]));

    // une banque qui exige aussi l'adresse IP : la demande repart sans rien dire, et les suivantes aussi
    m.service.exige_ip = true;
    m.service.appels.lock().unwrap().clear();
    assert_eq!(maj(&m).banques[0].probleme, None);
    assert_eq!(m.service.appels().iter().filter(|a| !psu(a).is_empty()).count(), 1);
}

// ---------- application ----------

/// Service qui décrit l'application.
fn application(champs: Value) -> Service {
    let decrite = json!({
        "name": "Mes comptes", "kid": APPLICATION, "environment": "PRODUCTION", "active": true, "countries": ["FR"],
        "services": ["AIS"], "redirect_urls": ["https://localhost/maille"],
    });
    let reponses = HashMap::from([("GET /application".to_string(), (200, avec(decrite, champs)))]);
    Service { reponses, ..Default::default() }
}

#[test]
fn application_enregistree_depuis_son_fichier() {
    for (nom, pem) in [
        (format!("{APPLICATION}.pem"), pem_pkcs8()),
        (format!("{APPLICATION} (1).pem"), pem_pkcs1()),
        (APPLICATION.to_uppercase() + "-2.pem", pem_pkcs8().replace('\n', "\r\n")),
    ] {
        let dossier = tempfile::tempdir().unwrap();
        let service = application(json!({ "active": false }));
        let a = banque::enregistrer_application(dossier.path(), &service, &nom, &pem).unwrap();
        assert!(a.id.eq_ignore_ascii_case(APPLICATION) && !a.active);
        assert_eq!(a.redirection, "https://localhost/maille");
        assert_eq!(banque::etat(dossier.path(), midi("2026-11-20")).unwrap().application, Some(a.id));
        // la clé gardée sert aux appels suivants
        assert!(!banque::verifier_application(dossier.path(), &service).unwrap().active);
    }
}

#[test]
fn application_refusee_rien_n_est_enregistre() {
    let dossier = tempfile::tempdir().unwrap();
    let nom = format!("{APPLICATION}.pem");
    let essai = |service: &Service, nom: &str, pem: &str| refus(banque::enregistrer_application(dossier.path(), service, nom, pem));
    let bonne = application(json!({}));
    assert_eq!(essai(&bonne, "ma-cle.pem", &pem_pkcs8()), "Ce fichier a été renommé. Télécharge-le à nouveau, ou remets son nom d'origine.");
    assert!(essai(&application(json!({ "environment": "SANDBOX" })), &nom, &pem_pkcs8()).contains("en choisissant « Production »"));
    let mut autre = Service::default();
    autre.refuser("GET /application", 401, "UNAUTHORIZED_ACCESS");
    assert!(essai(&autre, &nom, &pem_pkcs8()).starts_with("Enable Banking refuse l'application (401 UNAUTHORIZED_ACCESS)."));
    assert_eq!(essai(&Service { coupe: true, ..Default::default() }, &nom, &pem_pkcs8()), "Pas de connexion.");

    let pkcs8 = pem_pkcs8();
    for (pem, message) in [
        ("%PDF-1.7", "Ce fichier n'est pas une clé privée .pem."),
        ("-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----", "Ce fichier n'est pas une clé privée .pem."),
        ("-----BEGIN EC PRIVATE KEY-----\nAAAA\n-----END EC PRIVATE KEY-----", "Cette clé privée n'est pas une clé RSA."),
        ("-----BEGIN ENCRYPTED PRIVATE KEY-----\nAAAA\n-----END ENCRYPTED PRIVATE KEY-----", "Cette clé privée est protégée par un mot de passe"),
        ("-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----", "Cette clé privée est illisible"),
        (&pkcs8[..800], "Cette clé privée est incomplète."),
    ] {
        let dit = essai(&bonne, &nom, pem);
        assert!(dit.starts_with(message) && dit.contains("Choisis le fichier .pem"), "{dit}");
    }
    assert!(fichiers(dossier.path()).is_empty());
}

#[test]
fn adresse_de_retour_de_l_application() {
    let page = "https://maxctn.github.io/maille/retour/";
    for (acceptees, retenue) in [
        (json!(["https://exemple.test/", "https://localhost/maille", page]), page),
        (json!(["https://localhost/maille", "https://localhost/maille"]), "https://localhost/maille"),
        (json!(["http://exemple.test/", "https://exemple.test/retour"]), "https://exemple.test/retour"),
        (json!([]), "https://localhost/maille"),
    ] {
        let dossier = tempfile::tempdir().unwrap();
        let service = application(json!({ "redirect_urls": acceptees }));
        let a = banque::enregistrer_application(dossier.path(), &service, &format!("{APPLICATION}.pem"), &pem_pkcs8()).unwrap();
        assert_eq!(a.redirection, retenue);
    }

    // une version antérieure a enregistré l'application ; la page de retour y est ajoutée ensuite
    let mut m = Monde::neuf();
    m.connecter("Banque Témoin", json!([]), "2027-05-01T00:00:00Z");
    let envoyee = |m: &Monde| m.service.appels().into_iter().rfind(|a| a.demande == "POST /auth").unwrap().corps["redirect_url"].clone();
    assert_eq!(envoyee(&m), "https://localhost/maille");
    let a = banque::verifier_application(m.racine(), &application(json!({ "redirect_urls": ["https://localhost/maille", page] }))).unwrap();
    assert_eq!((a.id.as_str(), a.active, a.redirection.as_str()), (APPLICATION, true, page));
    m.connecter("Banque Témoin", json!([]), "2027-05-01T00:00:00Z");
    assert_eq!(envoyee(&m), page);
    let reglages: Value = serde_json::from_str(&m.texte("enablebanking/reglages.json")).unwrap();
    assert_eq!((&reglages["banque"], &reglages["pays"]), (&json!("Banque Exemple"), &json!("FR"))); // le reste est gardé
}

#[test]
fn sans_application() {
    let dossier = tempfile::tempdir().unwrap();
    let service = Service::default();
    assert!(refus(banque::banques(dossier.path(), &service, "FR")).starts_with("Aucune application Enable Banking enregistrée."));
    assert!(service.appels().is_empty());
}

// ---------- accord d'une banque ----------

#[test]
fn banques_d_un_pays() {
    let mut m = Monde::neuf();
    m.service.reponses.insert("GET /aspsps".into(), (200, json!({ "aspsps": [
        { "name": "Zeta", "country": "FR", "logo": "http://exemple.test/z.png", "maximum_consent_validity": 15552000, "beta": true },
        { "name": "Écureuil Fictif", "country": "FR", "logo": "https://exemple.test/e.png" },
        { "name": "Banque Exemple", "country": "FR", "maximum_consent_validity": 7776000 },
        { "country": "FR" },
    ] })));
    let b = banque::banques(m.racine(), &m.service, " fr ").unwrap();
    assert_eq!(b.iter().map(|b| (b.nom.as_str(), b.duree_max_s, b.beta)).collect::<Vec<_>>(), [
        ("Banque Exemple", 7776000, false),
        ("Écureuil Fictif", 7776000, false),
        ("Zeta", 15552000, true),
    ]);
    // un logo en clair dirait à qui écoute quelle liste s'affiche
    assert_eq!(b.iter().map(|b| b.logo.as_deref()).collect::<Vec<_>>(), [None, Some("https://exemple.test/e.png"), None]);
    let params = &m.service.appels()[0].params;
    assert_eq!((params["country"].as_str(), params["psu_type"].as_str()), ("FR", "personal"));
}

#[test]
fn accord_demande_puis_enregistre() {
    let mut m = Monde::neuf();
    fs::remove_file(m.racine().join("enablebanking/session.json")).unwrap();
    let (demande, etat) = m.connecter("Banque Témoin", compte_temoin(), "2027-05-19T11:00:00+00:00");
    assert_eq!(demande.url, "https://banque.test/accord");
    let envoye = m.service.appels().into_iter().find(|a| a.demande == "POST /auth").unwrap().corps;
    assert_eq!(envoye, json!({
        // durée maximale de la banque (180 jours) moins une heure
        "access": { "valid_until": "2027-05-19T11:00:00+00:00", "balances": true, "transactions": true },
        "aspsp": { "name": "Banque Témoin", "country": "FR" },
        "state": demande.etat, "redirect_url": "https://localhost/maille", "psu_type": "personal", "language": "fr",
    }));
    let echange = m.service.appels().into_iter().find(|a| a.demande == "POST /sessions").unwrap().corps;
    assert_eq!(echange, json!({ "code": "le-code" }));
    assert_eq!((etat.id.as_str(), etat.pays.as_str(), etat.valide_jusqu_au.as_str(), etat.comptes), ("session", "FR", "2027-05-19", 1));

    let (autre, _) = m.connecter("Banque Exemple", json!([]), "2027-05-19T11:00:00+00:00");
    assert_ne!(autre.etat, demande.etat); // tiré au sort à chaque demande
    let r = banque::demander_accord(m.racine(), &m.service, "Banque Inconnue", "FR", midi("2026-11-20"));
    assert!(refus(r).contains("ne connaît pas « Banque Inconnue »"));
}

#[test]
fn reconnecter_remplace_ajouter_garde() {
    let mut m = Monde::depuis_une_photo();
    let ids = |m: &Monde| -> Vec<(String, String)> {
        let etat = banque::etat(m.racine(), midi("2026-11-20")).unwrap();
        etat.connexions.into_iter().map(|c| (c.id, c.banque)).collect()
    };
    let (_, temoin) = m.connecter("Banque Témoin", compte_temoin(), "2027-05-01T00:00:00Z");
    let deux = [("session".to_string(), "Banque Exemple".to_string()), (temoin.id.clone(), "Banque Témoin".to_string())];
    assert_eq!(ids(&m), deux);
    // une session d'une version antérieure ne dit pas son pays : c'est celui des réglages
    m.connecter("Banque Exemple", json!([]), "2027-10-01T00:00:00Z");
    m.connecter("Banque Témoin", compte_temoin(), "2027-10-01T00:00:00Z");
    assert_eq!(ids(&m), deux);
    let etat = banque::etat(m.racine(), midi("2026-11-20")).unwrap();
    assert!(etat.connexions.iter().all(|c| c.valide_jusqu_au == "2027-10-01"));
}

#[test]
fn retirer_une_banque() {
    let mut m = Monde::depuis_une_photo();
    m.maj("2026-11-20");
    let avant = m.texte("exports/operations-2026-11-20.csv");
    banque::retirer_banque(m.racine(), &m.service, "session").unwrap();
    assert_eq!(m.service.appels().last().unwrap().demande, "DELETE /sessions/faux");
    assert!(banque::etat(m.racine(), midi("2026-11-20")).unwrap().connexions.is_empty());
    assert_eq!(m.texte("exports/operations-2026-11-20.csv"), avant);
    assert_eq!(refus(banque::retirer_banque(m.racine(), &m.service, "session")), "Cette banque n'est plus connectée.");
    // sans réseau, l'accord est oublié quand même
    let (_, temoin) = m.connecter("Banque Témoin", compte_temoin(), "2027-05-01T00:00:00Z");
    m.service.coupe = true;
    banque::retirer_banque(m.racine(), &m.service, &temoin.id).unwrap();
    assert!(banque::etat(m.racine(), midi("2026-11-20")).unwrap().connexions.is_empty());
}

#[test]
fn identifiant_malveillant_refuse() {
    let m = Monde::neuf();
    m.ecrire("session-dehors.json", "{}");
    for id in [
        "", ".", "..", "reglages", "cle", "session-", "../session-dehors", "session/../../session-dehors", "session-../../session-dehors",
        "session-..\\dehors", "session-A", "session-é", "session.json", "/etc/hosts", "session-a\0b",
    ] {
        assert_eq!(refus(banque::retirer_banque(m.racine(), &m.service, id)), "Identifiant de banque inconnu.", "{id:?}");
    }
    assert!(m.service.appels().is_empty());
    assert!(m.racine().join("session-dehors.json").exists() && m.racine().join("enablebanking/reglages.json").exists());
}

#[test]
fn adresse_de_retour() {
    let code = |adresse: &str| banque::lire_retour(adresse, "xyz");
    for adresse in [
        "https://localhost/maille?code=abc&state=xyz",
        "  https://localhost/maille?state=xyz&code=abc#fin\n",
        "maille://retour?code=abc&state=xyz",
        "https://maxctn.github.io/maille/retour/?code=abc&state=xyz&autre=1",
    ] {
        assert_eq!(code(adresse).unwrap(), "abc");
    }
    assert_eq!(code("https://localhost/maille?code=a%2Fb%3D+c&state=xyz").unwrap(), "a/b= c");
    assert!(refus(code("https://localhost/maille?code=abc&state=autre")).starts_with("Cette adresse ne correspond pas"));
    assert!(refus(code("https://localhost/maille?code=abc")).starts_with("Cette adresse ne correspond pas"));
    assert!(refus(code("https://localhost/maille?state=xyz&code=")).starts_with("Pas de code"));
    assert_eq!(refus(code("maille://retour?error=access_denied&state=xyz")), "Tu as refusé l'accès, ou la banque l'a refusé.");
    assert_eq!(
        refus(code("https://localhost/maille?error=server_error&error_description=Service+arr%C3%AAt%C3%A9&state=xyz")),
        "La banque a refusé ou annulé : Service arrêté"
    );
    // un site peut ouvrir ce lien à la place de la banque : l'app ne répète pas ce qu'il raconte
    let faux = refus(code("maille://retour?error=x&error_description=Appelle+ce+num%C3%A9ro&state=autre"));
    assert_eq!(faux, "La banque a refusé ou annulé. Réessaie plus tard.");
}

#[test]
fn jours_restants() {
    let m = Monde::neuf();
    let jours = |maintenant: &str| {
        let e = banque::etat(m.racine(), maintenant.parse().unwrap()).unwrap();
        (e.connexions[0].jours, e.connexions[0].valide_jusqu_au.clone())
    };
    assert_eq!(jours("2027-04-21T00:00:00Z"), (10, "2027-05-01".into()));
    assert_eq!(jours("2027-04-30T20:00:00Z").0, 1); // les dernières heures comptent pour un jour
    assert_eq!(jours("2027-05-01T00:00:00Z").0, 0);
}

// ---------- client réseau ----------

/// Serveur local qui donne une réponse ; rend son adresse, et la demande qu'il a reçue.
fn serveur(reponse: Vec<u8>) -> (String, JoinHandle<String>) {
    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let adresse = format!("http://{}/chemin", ecoute.local_addr().unwrap());
    let recu = thread::spawn(move || {
        let mut flux = BufReader::new(ecoute.accept().unwrap().0);
        let (mut demande, mut longueur) = (String::new(), 0);
        while !demande.ends_with("\r\n\r\n") {
            let mut ligne = String::new();
            flux.read_line(&mut ligne).unwrap();
            if let Some(n) = ligne.to_lowercase().strip_prefix("content-length:") {
                longueur = n.trim().parse().unwrap();
            }
            demande += &ligne;
        }
        let mut corps = vec![0; longueur];
        flux.read_exact(&mut corps).unwrap();
        let _ = flux.get_mut().write_all(&reponse);
        demande + &String::from_utf8(corps).unwrap()
    });
    (adresse, recu)
}

fn reponse(statut: &str, entetes: &str, corps: &str) -> Vec<u8> {
    format!("HTTP/1.1 {statut}\r\nContent-Length: {}\r\n{entetes}\r\n{corps}", corps.len()).into_bytes()
}

#[test]
fn demande_et_reponse() {
    let (adresse, recu) = serveur(reponse("200 OK", "", "{\"é\":1}"));
    let r = Reseau::new().requete("POST", &adresse, &[("Authorization", "Bearer abc")], Some("{\"code\":1}")).unwrap();
    assert_eq!((r.statut, r.corps.as_str()), (200, "{\"é\":1}"));
    let recu = recu.join().unwrap().to_lowercase();
    assert!(recu.starts_with("post /chemin http/1.1\r\n") && recu.ends_with("{\"code\":1}"));
    assert!(recu.contains("authorization: bearer abc\r\n") && recu.contains(concat!("user-agent: maille/", env!("CARGO_PKG_VERSION"), "\r\n")));
}

#[test]
fn statut_d_erreur_rendu_tel_quel() {
    for statut in ["404 Not Found", "503 Service Unavailable"] {
        let (adresse, _) = serveur(reponse(statut, "", "détail"));
        let r = Reseau::new().requete("GET", &adresse, &[], None).unwrap();
        assert_eq!((r.statut.to_string().as_str(), r.corps.as_str()), (&statut[..3], "détail"));
    }
}

#[test]
fn redirection_non_suivie() {
    // l'en-tête d'autorisation ne doit jamais partir vers une autre adresse
    let ailleurs = TcpListener::bind("127.0.0.1:0").unwrap();
    ailleurs.set_nonblocking(true).unwrap();
    let vers = format!("Location: http://{}/\r\n", ailleurs.local_addr().unwrap());
    for statut in ["301 Moved Permanently", "302 Found", "307 Temporary Redirect"] {
        let (adresse, _) = serveur(reponse(statut, &vers, ""));
        let r = Reseau::new().requete("GET", &adresse, &[("Authorization", "Bearer abc")], None).unwrap();
        assert_eq!(r.statut.to_string(), statut[..3]);
        assert!(ailleurs.accept().is_err());
    }
}

#[test]
fn rien_sans_https_hors_de_cet_ordinateur() {
    for adresse in ["http://exemple.invalid/", "http://localhost:9/", "ftp://127.0.0.1/"] {
        let e = Reseau::new().requete("GET", adresse, &[], None).unwrap_err();
        assert!(e.0.contains("sans HTTPS"), "{adresse} : {e}");
    }
}

#[test]
fn reponse_trop_longue_ou_absente() {
    let (adresse, _) = serveur(reponse("200 OK", "", &"x".repeat(21 * 1024 * 1024)));
    let e = Reseau::new().requete("GET", &adresse, &[], None).unwrap_err();
    assert!(e.0.contains("trop longue"), "{e}");
    // port fermé
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let e = Reseau::new().requete("GET", &format!("http://127.0.0.1:{port}/"), &[], None).unwrap_err();
    assert_eq!(e.0, "Connexion à 127.0.0.1 impossible. Vérifie ta connexion internet, puis réessaie.");
}
