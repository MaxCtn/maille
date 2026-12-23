//! Appels à l'API Enable Banking : jeton signé par la clé de l'application, reprises, erreurs dites clairement.

use std::cell::Cell;
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use chrono::Utc;
use regex::Regex;
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Value, json};

use super::RETOURS;
use crate::reseau::Http;

const API: &str = "https://api.enablebanking.com";
/// Dit à la banque que la personne est là : les mises à jour lancées en son absence sont limitées, souvent à quatre par
/// jour. Le nom de l'app est tout ce que Maille sait dire de vrai ; l'adresse IP, elle ne la connaît pas.
const PRESENCE: (&str, &str) = ("Psu-User-Agent", concat!("Maille/", env!("CARGO_PKG_VERSION")));
const BON_PEM: &str = "Choisis le fichier .pem téléchargé à la création de l'application Enable Banking.";

/// Appel sans résultat. Statut 0 : rien n'a répondu ; 200 : la réponse n'est pas exploitable. Le message est alors déjà
/// prêt à afficher ; sinon c'est celui de l'API.
#[derive(Debug)]
pub(super) struct ErreurApi {
    pub statut: u16,
    pub code: String,
    pub message: String,
}

impl ErreurApi {
    pub fn muette(message: impl Into<String>) -> Self {
        ErreurApi { statut: 0, code: String::new(), message: message.into() }
    }

    pub fn illisible(message: impl Into<String>) -> Self {
        ErreurApi { statut: 200, ..Self::muette(message) }
    }

    /// Vaut pour toute la banque : inutile d'essayer ses autres comptes.
    pub fn generale(&self) -> bool {
        self.statut == 0 || self.accord_fini()
    }

    /// L'accord n'est plus valable : seule une nouvelle validation auprès de la banque le rétablit.
    pub fn accord_fini(&self) -> bool {
        matches!(
            self.code.as_str(),
            "EXPIRED_SESSION"
                | "CLOSED_SESSION"
                | "REVOKED_SESSION"
                | "WRONG_SESSION_STATUS"
                | "SESSION_DOES_NOT_EXIST"
                | "ACCOUNT_DOES_NOT_EXIST" // identifiant de compte donné par un accord disparu
        )
    }

    pub fn en_clair(&self) -> String {
        let reference = format!("{} {}", self.statut, self.code);
        let reference = reference.trim();
        match (self.statut, self.code.as_str()) {
            (0..300, _) => self.message.clone(),
            (429, _) | (_, "ASPSP_RATE_LIMIT_EXCEEDED") => {
                "La banque limite le nombre de mises à jour par jour. Réessaie dans quelques heures.".into()
            }
            (_, "REDIRECT_URI_NOT_ALLOWED") => format!(
                "Ton application Enable Banking n'accepte pas l'adresse de retour : ajoute {} dans ses « Redirect URLs ».",
                RETOURS[0]
            ),
            (_, "NO_ACCOUNTS_ADDED") => "Aucun compte n'est lié à ton application : lie-les sur Enable Banking, puis réessaie.".into(),
            (_, "ASPSP_PSU_ACTION_REQUIRED") => {
                "La banque attend une action de ta part. Ouvre son site ou son appli, puis reconnecte-la dans Maille.".into()
            }
            (401, _) => format!(
                "Enable Banking refuse l'application ({reference}). Vérifie l'heure de ton ordinateur, puis redonne son fichier .pem."
            ),
            (500.., _) | (_, "ASPSP_ERROR" | "ASPSP_TIMEOUT") => {
                format!("La banque ne répond pas pour l'instant ({reference}). Réessaie plus tard.")
            }
            _ => format!("Enable Banking a refusé la demande ({reference}) : {}", self.message),
        }
    }
}

impl From<ErreurApi> for anyhow::Error {
    fn from(e: ErreurApi) -> Self {
        anyhow!(e.en_clair())
    }
}

pub(super) struct Client<'a> {
    http: &'a dyn Http,
    application_id: String,
    cle: RsaKeyPair,
    /// La personne a lancé la demande elle-même.
    presente: Cell<bool>,
}

impl<'a> Client<'a> {
    pub fn new(http: &'a dyn Http, application_id: &str, cle: RsaKeyPair) -> Self {
        Client { http, application_id: application_id.to_string(), cle, presente: Cell::new(false) }
    }

    pub fn en_presence(self, presente: bool) -> Self {
        self.presente.set(presente);
        self
    }

    /// Réponse JSON de l'API. Une erreur du serveur (5xx) est retentée deux fois, après 2 s puis 4 s.
    pub fn appel(&self, methode: &str, chemin: &str, params: &[(&str, &str)], corps: Option<&Value>) -> Result<Value, ErreurApi> {
        let mut url = format!("{API}{chemin}");
        for (i, (nom, valeur)) in params.iter().enumerate() {
            url += &format!("{}{nom}={}", if i == 0 { '?' } else { '&' }, encoder(valeur));
        }
        let corps = corps.map(Value::to_string);
        let autorisation = format!("Bearer {}", self.jeton(Utc::now().timestamp())?);
        let mut entetes = vec![
            ("Authorization", autorisation.as_str()),
            ("Content-Type", "application/json"),
            ("Accept", "application/json"),
        ];
        if self.presente.get() && chemin.starts_with("/accounts/") {
            entetes.push(PRESENCE);
        }
        let mut essai = 1;
        loop {
            let r = self.http.requete(methode, &url, &entetes, corps.as_deref()).map_err(|e| ErreurApi::muette(e.0))?;
            if (200..300).contains(&r.statut) {
                if r.corps.trim().is_empty() {
                    return Ok(json!({}));
                }
                return serde_json::from_str(&r.corps)
                    .map_err(|_| ErreurApi::illisible("La réponse d'Enable Banking est illisible. Réessaie plus tard."));
            }
            if r.statut >= 500 && essai < 3 {
                self.http.attendre(Duration::from_secs(2 * essai));
                essai += 1;
                continue;
            }
            let detail: Value = serde_json::from_str(&r.corps).unwrap_or_default();
            let code = ["error", "code"].iter().find_map(|c| en_texte(&detail[*c])).unwrap_or_default();
            let message = en_texte(&detail["message"]).unwrap_or_else(|| "aucun détail".into());
            if code.starts_with("PSU_HEADER_") && entetes.pop_if(|e| *e == PRESENCE).is_some() {
                self.presente.set(false); // cette banque exige aussi l'adresse IP : on fait sans
                continue;
            }
            return Err(ErreurApi { statut: r.statut, code, message });
        }
    }

    /// Jeton JWT (RS256) valable une heure.
    fn jeton(&self, emis_a: i64) -> Result<String, ErreurApi> {
        let entete = json!({ "typ": "JWT", "alg": "RS256", "kid": self.application_id });
        let charge =
            json!({ "iss": "enablebanking.com", "aud": "api.enablebanking.com", "iat": emis_a, "exp": emis_a + 3600 });
        let a_signer =
            format!("{}.{}", URL_SAFE_NO_PAD.encode(entete.to_string()), URL_SAFE_NO_PAD.encode(charge.to_string()));
        let mut signature = vec![0; self.cle.public().modulus_len()];
        self.cle
            .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), a_signer.as_bytes(), &mut signature)
            .map_err(|_| ErreurApi::muette("Signature impossible avec la clé de l'application. Enregistre-la à nouveau."))?;
        Ok(format!("{a_signer}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

/// ID d'une application (UUID) lu dans un texte : l'ID lui-même, ou le nom du fichier .pem téléchargé, qu'Enable Banking
/// nomme d'après lui.
pub(super) fn lire_id(texte: &str) -> Option<&str> {
    static UUID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12}").unwrap());
    UUID.find(texte).map(|m| m.as_str())
}

/// Clé privée RSA d'un fichier .pem, en PKCS#8 (« PRIVATE KEY ») ou PKCS#1 (« RSA PRIVATE KEY »), et le seul bloc
/// utile du fichier, à garder.
pub(super) fn lire_cle(pem: &str) -> Result<(RsaKeyPair, String)> {
    if pem.contains("ENCRYPTED") {
        bail!("Cette clé privée est protégée par un mot de passe : Maille ne peut pas la lire. {BON_PEM}");
    }
    for nom in ["PRIVATE KEY", "RSA PRIVATE KEY"] {
        let Some((_, suite)) = pem.split_once(&format!("-----BEGIN {nom}-----")) else {
            continue;
        };
        let Some((corps, _)) = suite.split_once(&format!("-----END {nom}-----")) else {
            bail!("Cette clé privée est incomplète. {BON_PEM}");
        };
        let lignes: Vec<&str> = corps.split_whitespace().collect();
        let cle = STANDARD.decode(lignes.concat()).ok().and_then(|der| {
            if nom == "PRIVATE KEY" { RsaKeyPair::from_pkcs8(&der) } else { RsaKeyPair::from_der(&der) }.ok()
        });
        let Some(cle) = cle else {
            bail!("Cette clé privée est illisible, ou n'est pas une clé RSA de 2048 bits au moins. {BON_PEM}");
        };
        return Ok((cle, format!("-----BEGIN {nom}-----\n{}\n-----END {nom}-----\n", lignes.join("\n"))));
    }
    if pem.contains("PRIVATE KEY") {
        bail!("Cette clé privée n'est pas une clé RSA. {BON_PEM}");
    }
    bail!("Ce fichier n'est pas une clé privée .pem. {BON_PEM}")
}

/// Valeur JSON simple en texte ; `None` si elle est vide, nulle ou composée.
pub(super) fn en_texte(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Encodage pour cent d'une valeur d'adresse.
pub(super) fn encoder(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
