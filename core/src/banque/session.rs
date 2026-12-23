//! Ce que Maille garde des banques dans `racine/enablebanking/` (dossier 700, fichiers 600) : l'application
//! (`reglages.json`, `cle.pem`) et un accord par banque (`session.json` pour la première, `session-….json` ensuite).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::client::{Client, en_texte, lire_cle};
use super::{Application, EtatConnexion, REDIRECTION};
use crate::base::creer_dossier;
use crate::conseiller::fil::ecrire_prive;
use crate::libelle::{date_iso, iso, norm, py_round};
use crate::reseau::Http;

/// Carte à débit différé : arrêtée le 20, débitée en fin de mois. Un achat fait après l'arrêté passe au mois suivant.
/// Chaque banque a son jour, le 20 n'est qu'un départ : la clé facultative `arrete_carte` de reglages.json le remplace.
pub(crate) const ARRETE_CARTE: u32 = 20;

// ---------- application ----------

/// `reglages.json`, vide s'il manque ou s'il est illisible (enregistrer l'application le réécrit).
#[derive(Default)]
pub(super) struct Reglages(Map<String, Value>);

impl Reglages {
    pub fn lire(racine: &Path) -> Self {
        let texte = fs::read_to_string(dossier(racine).join("reglages.json")).unwrap_or_default();
        Reglages(serde_json::from_str(&texte).unwrap_or_default())
    }

    fn texte(&self, cle: &str) -> Option<&str> {
        self.0.get(cle).and_then(Value::as_str).filter(|t| !t.is_empty())
    }

    /// Identifiant de l'application, si sa clé est là aussi.
    pub fn application(&self, racine: &Path) -> Option<&str> {
        self.texte("application_id").filter(|_| dossier(racine).join("cle.pem").is_file())
    }

    pub fn redirection(&self) -> &str {
        self.texte("redirection").unwrap_or(REDIRECTION)
    }

    pub fn arrete_carte(&self) -> Result<u32> {
        match self.0.get("arrete_carte") {
            None | Some(Value::Null) => Ok(ARRETE_CARTE),
            Some(v) => v.as_u64().filter(|j| (1..=31).contains(j)).map(|j| j as u32).ok_or_else(|| {
                anyhow!("« arrete_carte » doit être un jour du mois, de 1 à 31, sans guillemets : corrige-le dans enablebanking/reglages.json.")
            }),
        }
    }

    pub fn client<'a>(&self, racine: &Path, http: &'a dyn Http) -> Result<Client<'a>> {
        let Some(id) = self.application(racine) else {
            bail!("Aucune application Enable Banking enregistrée. Ajoute son fichier .pem, puis réessaie.");
        };
        let chemin = dossier(racine).join("cle.pem");
        let pem = fs::read_to_string(&chemin).with_context(|| format!("lecture de {}", chemin.display()))?;
        Ok(Client::new(http, id, lire_cle(&pem)?.0))
    }

    /// Enregistre l'application et sa clé ; les autres réglages déjà présents restent.
    pub fn enregistrer(mut self, racine: &Path, application: &Application, pem: &str) -> Result<()> {
        self.0.insert("application_id".into(), application.id.as_str().into());
        self.0.insert("redirection".into(), application.redirection.as_str().into());
        let d = preparer(racine)?;
        ecrire_prive(&d.join("cle.pem"), pem.as_bytes())?;
        ecrire_json(&d.join("reglages.json"), &self.0)
    }

    pub fn changer_redirection(mut self, racine: &Path, redirection: &str) -> Result<()> {
        if self.redirection() == redirection {
            return Ok(());
        }
        self.0.insert("redirection".into(), redirection.into());
        ecrire_json(&preparer(racine)?.join("reglages.json"), &self.0)
    }
}

// ---------- accords ----------

/// Accord d'une banque. Ceux d'une version antérieure n'ont pas `pays`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Session {
    pub session_id: String,
    pub valid_until: String,
    pub banque: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pays: Option<String>,
    pub comptes: Vec<CompteBanque>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct CompteBanque {
    pub uid: String,
    /// `identification_hash` : reste le même d'un accord à l'autre, contrairement à `uid`.
    pub hash: Option<String>,
    pub iban: String,
    pub autre: String,
    pub nom: String,
    #[serde(rename = "type")]
    pub nature: String,
    pub devise: String,
    /// Compte de Maille qu'il alimente. Gardé d'un accord à l'autre : une carte n'a pas de numéro à elle, et rien
    /// d'autre ne la distinguerait d'une deuxième carte.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compte_id: Option<String>,
    /// Dernière opération exportée quand la banque a été lue, « » si elle ne l'a jamais été : des relevés importés en
    /// apportent d'autres entre deux lectures. Absent des accords d'une version antérieure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lu: Option<String>,
    /// Jour de sa dernière lecture sans rien qui manque.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lu_le: Option<String>,
}

impl CompteBanque {
    /// Compte tel que l'API le donne à la signature de l'accord ; sans `uid`, il n'est pas consultable.
    pub fn lire(c: &Value) -> Option<Self> {
        let texte = |v: &Value| en_texte(v).unwrap_or_default();
        Some(CompteBanque {
            uid: en_texte(&c["uid"])?,
            hash: en_texte(&c["identification_hash"]),
            iban: texte(&c["account_id"]["iban"]),
            autre: texte(&c["account_id"]["other"]["identification"]),
            // `name` est le nom du titulaire, sauf dans les banques qui y mettent celui du compte
            nom: ["details", "product", "name"].iter().find_map(|cle| en_texte(&c[*cle])).unwrap_or_default(),
            nature: texte(&c["cash_account_type"]),
            devise: texte(&c["currency"]),
            compte_id: None,
            lu: Some(String::new()),
            lu_le: None,
        })
    }

    pub fn empreinte(&self) -> &str {
        self.hash.as_deref().filter(|h| !h.is_empty()).unwrap_or(&self.uid)
    }
}

impl Session {
    pub fn fin(&self) -> Option<DateTime<Utc>> {
        let t = &self.valid_until;
        let sans_fuseau = || NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S%.f").ok();
        let jour_seul = || date_iso(t).and_then(|d| d.and_hms_opt(0, 0, 0));
        DateTime::parse_from_rfc3339(t)
            .map(|d| d.to_utc())
            .ok()
            .or_else(|| sans_fuseau().or_else(jour_seul).map(|d| d.and_utc()))
    }

    /// Dernier jour de l'accord, tel que la banque l'écrit.
    pub fn dernier_jour(&self) -> Option<NaiveDate> {
        date_iso(self.valid_until.get(..10)?)
    }

    /// « 01/05/2027 »
    pub fn dernier_jour_fr(&self) -> String {
        self.dernier_jour().map_or_else(|| self.valid_until.clone(), |d| d.format("%d/%m/%Y").to_string())
    }

    /// Jours restants : 0 seulement quand l'accord est terminé (ou sa date illisible).
    pub fn jours(&self, maintenant: DateTime<Utc>) -> i64 {
        let secondes = self.fin().map_or(0, |fin| (fin - maintenant).num_seconds());
        if secondes <= 0 { 0 } else { py_round(secondes as f64 / 86400.0).max(1) }
    }
}

/// Un accord enregistré ; `session` vaut `None` si son fichier est illisible (il reste possible de le retirer).
pub(super) struct Connexion {
    pub id: String,
    pub session: Option<Session>,
}

impl Connexion {
    pub fn etat(&self, maintenant: DateTime<Utc>) -> EtatConnexion {
        let s = self.session.as_ref();
        EtatConnexion {
            id: self.id.clone(),
            banque: self.banque().to_string(),
            pays: s.and_then(|s| s.pays.clone()).unwrap_or_default(),
            valide_jusqu_au: s.and_then(Session::dernier_jour).map(iso).unwrap_or_default(),
            jours: s.map_or(0, |s| s.jours(maintenant)),
            comptes: s.map_or(0, |s| s.comptes.len()),
        }
    }

    pub fn ecrire(&self, racine: &Path) -> Result<()> {
        ecrire_json(&fichier(racine, &self.id)?, &self.session)
    }

    pub fn banque(&self) -> &str {
        self.session.as_ref().map_or("Banque inconnue", |s| &s.banque)
    }

    fn est(&self, banque: &str, pays: &str) -> bool {
        self.session.as_ref().is_some_and(|s| {
            norm(&s.banque) == norm(banque) && s.pays.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(pays))
        })
    }
}

/// Accords enregistrés, `session` en premier.
pub(super) fn connexions(racine: &Path) -> Result<Vec<Connexion>> {
    let d = dossier(racine);
    if !d.exists() {
        return Ok(Vec::new());
    }
    let mut ids: Vec<String> = fs::read_dir(&d)
        .with_context(|| format!("lecture de {}", d.display()))?
        .filter_map(|e| Some(e.ok()?.file_name().to_str()?.strip_suffix(".json")?.to_string()))
        .filter(|id| id_valide(id))
        .collect();
    ids.sort();
    let reglages = Reglages::lire(racine);
    let pays = reglages.texte("pays").unwrap_or("FR"); // absent d'un accord d'une version antérieure
    let lire = |id: String| {
        let mut session = lire_session(&d, &id);
        if let Some(s) = &mut session {
            s.pays.get_or_insert_with(|| pays.to_uppercase());
        }
        Connexion { id, session }
    };
    Ok(ids.into_iter().map(lire).collect())
}

fn lire_session(d: &Path, id: &str) -> Option<Session> {
    serde_json::from_str(&fs::read_to_string(d.join(format!("{id}.json"))).ok()?).ok()
}

/// Enregistre un nouvel accord : à la place de celui de la même banque s'il existe, sinon dans un nouveau fichier.
pub(super) fn enregistrer(racine: &Path, mut session: Session) -> Result<Connexion> {
    let pays = session.pays.clone().unwrap_or_default();
    let connues = connexions(racine)?;
    let precedente = connues.iter().find(|c| c.est(&session.banque, &pays));
    let anciens = precedente.and_then(|c| c.session.as_ref()).map_or(&[][..], |s| &s.comptes);
    for c in &mut session.comptes {
        if let Some(ancien) = anciens.iter().find(|a| a.empreinte() == c.empreinte() && a.nature == c.nature) {
            (c.compte_id, c.lu, c.lu_le) = (ancien.compte_id.clone(), ancien.lu.clone(), ancien.lu_le.clone());
        }
    }
    let id = match precedente {
        Some(c) => c.id.clone(),
        None if !connues.iter().any(|c| c.id == "session") => "session".into(),
        None => format!("session-{}", empreinte(&format!("{}|{}", pays.to_uppercase(), norm(&session.banque)))),
    };
    let connexion = Connexion { id, session: Some(session) };
    connexion.ecrire(racine)?;
    Ok(connexion)
}

/// Fichier d'un accord. L'identifiant vient de l'interface : tout ce qui pourrait sortir du dossier est refusé.
pub(super) fn fichier(racine: &Path, id: &str) -> Result<PathBuf> {
    if !id_valide(id) {
        bail!("Identifiant de banque inconnu.");
    }
    Ok(preparer(racine)?.join(format!("{id}.json")))
}

/// `session`, ou `session-` suivi de lettres minuscules et de chiffres.
fn id_valide(id: &str) -> bool {
    id == "session"
        || id.strip_prefix("session-").is_some_and(|s| {
            (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Banque des comptes exportés avant que les exports ne la nomment : une seule était possible.
pub(crate) fn banque_d_origine(racine: &Path) -> String {
    let ancienne = lire_session(&dossier(racine), "session").filter(|s| s.pays.is_none()).map(|s| s.banque);
    ancienne.or_else(|| Reglages::lire(racine).texte("banque").map(String::from)).unwrap_or_default()
}

/// Empreinte courte (12 caractères hexadécimaux) d'un texte.
pub(crate) fn empreinte(texte: &str) -> String {
    digest(&SHA256, texte.as_bytes()).as_ref()[..6].iter().map(|o| format!("{o:02x}")).collect()
}

// ---------- fichiers ----------

fn dossier(racine: &Path) -> PathBuf {
    racine.join("enablebanking")
}

fn preparer(racine: &Path) -> Result<PathBuf> {
    let d = dossier(racine);
    creer_dossier(&d)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&d, fs::Permissions::from_mode(0o700))?;
    }
    Ok(d)
}

fn ecrire_json(chemin: &Path, valeur: &impl Serialize) -> Result<()> {
    ecrire_prive(chemin, format!("{}\n", serde_json::to_string_pretty(valeur)?).as_bytes())
}
