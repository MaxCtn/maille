//! Fil de discussion et mémoire de l'Assistant, dans `racine/conseiller/` : dossier et fichiers lisibles par toi
//! seul. Le fil garde les messages tels que l'API les a vus ; la vue en tire ce que l'écran affiche.

use std::fs;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{libelle_etape, type_de};

const FIL: &str = "fil.json";
const MEMOIRE: &str = "memoire.md";
const MEMOIRE_PRECEDENTE: &str = "memoire.precedente.md";
const MEMOIRE_PROPOSEE: &str = "memoire.proposee.md";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fil {
    /// Version des règles suivies par `systeme` et `outils`.
    pub version: u32,
    pub cree_le: String,
    /// Consigne et outils figés à la création : renvoyés à l'identique, ils gardent la réflexion valide.
    pub systeme: String,
    pub outils: Value,
    /// Messages tels qu'envoyés à l'API.
    pub messages: Vec<Value>,
    /// Coût en dollars de chaque question, dans l'ordre.
    #[serde(default)]
    pub couts: Vec<f64>,
}

pub fn dossier(racine: &Path) -> PathBuf {
    racine.join("conseiller")
}

/// Crée au besoin le dossier de l'Assistant (lisible par toi seul) et le renvoie.
pub fn preparer(racine: &Path) -> Result<PathBuf> {
    let d = dossier(racine);
    dossier_prive(&d)?;
    Ok(d)
}

/// Crée `d` au besoin et le réserve à ta session (sous Windows, il l'est déjà : il vit dans ton profil).
pub fn dossier_prive(d: &Path) -> Result<()> {
    fs::create_dir_all(d).with_context(|| format!("création de {}", d.display()))?;
    #[cfg(unix)]
    fs::set_permissions(d, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

/// Écrit `octets` dans `chemin` par un fichier temporaire lisible par toi seul, puis un renommage. Le numéro du
/// processus évite que l'app et un Claude branché par MCP écrivent dans le même temporaire.
pub fn ecrire_prive(chemin: &Path, octets: &[u8]) -> Result<()> {
    let nom = chemin.file_name().and_then(|n| n.to_str()).unwrap_or("fichier");
    let tmp = chemin.with_file_name(format!(".{nom}.{}.tmp", std::process::id()));
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut f = options.open(&tmp).with_context(|| format!("écriture de {}", tmp.display()))?;
        f.write_all(octets)?;
        f.sync_all()?;
    }
    #[cfg(unix)]
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    fs::rename(&tmp, chemin).with_context(|| format!("écriture de {}", chemin.display()))?;
    Ok(())
}

/// Le fil en cours, s'il y en a un.
pub fn charger(racine: &Path) -> Result<Option<Fil>> {
    let f = dossier(racine).join(FIL);
    if !f.exists() {
        return Ok(None);
    }
    let texte = fs::read_to_string(&f).with_context(|| format!("lecture de {}", f.display()))?;
    let fil = serde_json::from_str(&texte)
        .with_context(|| format!("{} est illisible : commence une nouvelle conversation (l'ancienne sera archivée)", f.display()))?;
    Ok(Some(fil))
}

pub fn enregistrer(racine: &Path, fil: &Fil) -> Result<()> {
    let d = preparer(racine)?;
    ecrire_prive(&d.join(FIL), &serde_json::to_vec(fil)?)
}

/// Range le fil en cours dans `archives/` (rien n'est effacé). Faux s'il n'y avait pas de fil.
pub fn archiver(racine: &Path, horodatage: &str) -> Result<bool> {
    let f = dossier(racine).join(FIL);
    if !f.exists() {
        return Ok(false);
    }
    let archives = preparer(racine)?.join("archives");
    dossier_prive(&archives)?;
    let nom: String = horodatage.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    let mut cible = archives.join(format!("fil-{nom}.json"));
    let mut n = 2;
    while cible.exists() {
        cible = archives.join(format!("fil-{nom}-{n}.json"));
        n += 1;
    }
    fs::rename(&f, &cible).with_context(|| format!("archivage vers {}", cible.display()))?;
    Ok(true)
}

pub fn chemin_memoire(racine: &Path) -> PathBuf {
    dossier(racine).join(MEMOIRE)
}

/// Mémoire durable (vide s'il n'y en a pas encore).
pub fn lire_memoire(racine: &Path) -> Result<String> {
    let f = chemin_memoire(racine);
    if !f.exists() {
        return Ok(String::new());
    }
    fs::read_to_string(&f).with_context(|| format!("lecture de {}", f.display()))
}

/// Remplace la mémoire ; la version d'avant reste dans `memoire.precedente.md`.
pub fn ecrire_memoire(racine: &Path, texte: &str) -> Result<()> {
    let d = preparer(racine)?;
    let (avant, apres) = (lire_memoire(racine)?, format!("{}\n", texte.trim()));
    if avant == apres {
        return Ok(());
    }
    if !avant.trim().is_empty() {
        ecrire_prive(&d.join(MEMOIRE_PRECEDENTE), avant.as_bytes())?;
    }
    ecrire_prive(&chemin_memoire(racine), apres.as_bytes())
}

/// Range à côté ce que Claude voudrait retenir : la personne le lit et choisit (`trancher_memoire`). Une page web lue en
/// route pourrait lui souffler un faux souvenir, relu à chaque conversation. Faux si la mémoire dit déjà la même chose.
pub fn proposer_memoire(racine: &Path, texte: &str) -> Result<bool> {
    if lire_memoire(racine)?.trim() == texte.trim() {
        return Ok(false);
    }
    ecrire_prive(&preparer(racine)?.join(MEMOIRE_PROPOSEE), texte.trim().as_bytes())?;
    Ok(true)
}

/// La mémoire que Claude propose, s'il y en a une en attente.
pub fn memoire_proposee(racine: &Path) -> Option<String> {
    fs::read_to_string(dossier(racine).join(MEMOIRE_PROPOSEE)).ok()
}

/// La personne a lu `texte` : elle le garde, ou pas. Faux, et rien ne bouge, si Claude a proposé autre chose entre-temps.
pub fn trancher_memoire(racine: &Path, texte: &str, garder: bool) -> Result<bool> {
    if memoire_proposee(racine).as_deref() != Some(texte) {
        return Ok(false);
    }
    if garder {
        ecrire_memoire(racine, texte)?;
    }
    fs::remove_file(dossier(racine).join(MEMOIRE_PROPOSEE))?;
    Ok(true)
}

// ---------- vue pour l'écran ----------

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct VueFil {
    pub messages: Vec<VueMessage>,
    /// Coût total de la conversation, en dollars.
    pub cout: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VueMessage {
    /// `moi` ou `conseiller` (l'Assistant).
    pub role: String,
    pub elements: Vec<Element>,
    /// Coût de la réponse, en dollars (réponses de l'Assistant).
    pub cout: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Element {
    Texte { texte: String },
    Etape { libelle: String },
    Sources { sources: Vec<Source> },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Source {
    pub titre: String,
    pub url: String,
}

/// Questions et réponses, une réponse regroupant tous les appels qui l'ont produite (étapes, texte, sources).
pub fn vue(fil: &Fil) -> VueFil {
    let mut messages: Vec<VueMessage> = Vec::new();
    let mut sources: Vec<Source> = Vec::new();
    let mut questions = 0usize;
    for m in &fil.messages {
        let contenu = m.get("content");
        match m.get("role").and_then(Value::as_str) {
            Some("user") => {
                if let Some(texte) = texte_de_question(contenu) {
                    clore(&mut messages, &mut sources);
                    messages.push(VueMessage { role: "moi".into(), elements: vec![Element::Texte { texte }], cout: None });
                    questions += 1;
                }
            }
            Some("assistant") => {
                if messages.last().is_none_or(|d| d.role != "conseiller") {
                    let cout = questions.checked_sub(1).and_then(|k| fil.couts.get(k).copied());
                    messages.push(VueMessage { role: "conseiller".into(), elements: Vec::new(), cout });
                }
                let reponse = messages.last_mut().expect("réponse ajoutée juste avant");
                for b in contenu.and_then(Value::as_array).into_iter().flatten() {
                    match type_de(b) {
                        "text" => {
                            let t = b.get("text").and_then(Value::as_str).unwrap_or("");
                            match reponse.elements.last_mut() {
                                Some(Element::Texte { texte }) => texte.push_str(t),
                                _ if !t.is_empty() => reponse.elements.push(Element::Texte { texte: t.to_string() }),
                                _ => {}
                            }
                            for c in b.get("citations").and_then(Value::as_array).into_iter().flatten() {
                                let Some(url) = c.get("url").and_then(Value::as_str) else { continue };
                                if !sources.iter().any(|s| s.url == url) {
                                    let titre = c.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or(url);
                                    sources.push(Source { titre: titre.to_string(), url: url.to_string() });
                                }
                            }
                        }
                        "tool_use" | "server_tool_use" => {
                            if let Some(libelle) = libelle_etape(b) {
                                reponse.elements.push(Element::Etape { libelle });
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    clore(&mut messages, &mut sources);
    VueFil { messages, cout: (fil.couts.iter().sum::<f64>() * 1e6).round() / 1e6 }
}

/// Texte d'une question (un message fait seulement de résultats d'outils n'en est pas une).
fn texte_de_question(contenu: Option<&Value>) -> Option<String> {
    match contenu? {
        Value::String(s) => Some(s.clone()),
        Value::Array(blocs) => {
            let t: Vec<&str> =
                blocs.iter().filter(|b| type_de(b) == "text").filter_map(|b| b.get("text").and_then(Value::as_str)).collect();
            (!t.is_empty()).then(|| t.join("\n"))
        }
        _ => None,
    }
}

fn clore(messages: &mut [VueMessage], sources: &mut Vec<Source>) {
    if sources.is_empty() {
        return;
    }
    let liste = std::mem::take(sources);
    if let Some(d) = messages.last_mut().filter(|d| d.role == "conseiller") {
        d.elements.push(Element::Sources { sources: liste });
    }
}
