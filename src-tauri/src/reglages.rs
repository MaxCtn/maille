//! Réglages : où sont les données, les emporter, les effacer, savoir s'il existe une version plus récente.

use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow, bail};
use chrono::Utc;
use maille_core::banque;
use maille_core::conseiller::donnees;
use maille_core::reseau::{Http, Reseau};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::{Racine, avec_exports, avec_verrou, conseiller, en_fond};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const DEPOT: &str = "https://github.com/MaxCtn/maille";
const DERNIERE: &str = "https://api.github.com/repos/MaxCtn/maille/releases/latest";

/// Tout ce que l'app écrit dans le dossier des données. L'effacement s'en tient à cette liste : le dossier peut contenir
/// d'autres fichiers de la personne.
const FICHIERS: [&str; 10] = [
    "finances.db",
    "finances.db-wal",
    "finances.db-shm",
    "finances.db-journal",
    "resume.json",
    "resume.tmp",
    "comptes.json",
    "formats.json",
    "abonnements.csv",
    "regles.csv",
];
const DOSSIERS: [&str; 4] = ["exports", "enablebanking", "conseiller", "trade-republic"];

#[derive(Serialize)]
pub struct Infos {
    dossier: String,
    version: &'static str,
}

/// Chemin lisible : « ~/… » quand il est dans le dossier personnel.
fn lisible(chemin: &Path) -> String {
    let maison = std::env::home_dir().unwrap_or_default();
    match chemin.strip_prefix(&maison) {
        Ok(r) if !maison.as_os_str().is_empty() => Path::new("~").join(r).display().to_string(),
        _ => chemin.display().to_string(),
    }
}

#[tauri::command]
pub fn infos(app: AppHandle) -> Infos {
    Infos { dossier: lisible(&app.state::<Racine>().0), version: VERSION }
}

#[tauri::command]
pub async fn dossier_ouvrir(app: AppHandle) -> Result<(), String> {
    en_fond(move || {
        let racine = app.state::<Racine>().0.clone();
        std::fs::create_dir_all(&racine).with_context(|| format!("création de {}", racine.display()))?;
        Ok(app.opener().open_path(racine.display().to_string(), None::<&str>)?)
    })
    .await
}

/// Écrit un export dans les téléchargements, sans rien remplacer, et le montre. Renvoie où il est.
#[tauri::command]
pub async fn exporter(app: AppHandle, nom: String, texte: String) -> Result<String, String> {
    en_fond(move || {
        if nom.starts_with('.') || !nom.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
            bail!("Nom de fichier refusé.");
        }
        let fichier = libre(&app.path().download_dir()?, &nom);
        std::fs::write(&fichier, texte).with_context(|| format!("écriture de {}", fichier.display()))?;
        let _ = app.opener().reveal_item_in_dir(&fichier);
        Ok(lisible(&fichier))
    })
    .await
}

/// `nom`, ou « nom (2) », « nom (3) »… si la place est prise.
fn libre(dossier: &Path, nom: &str) -> PathBuf {
    let (base, extension) = nom.rsplit_once('.').unwrap_or((nom, "csv"));
    let mut fichier = dossier.join(nom);
    let mut i = 2;
    while fichier.exists() {
        fichier = dossier.join(format!("{base} ({i}).{extension}"));
        i += 1;
    }
    fichier
}

/// Efface tout ce que l'app a écrit, ici et chez Enable Banking (fin des accords), et la clé API. Le reste du dossier ne
/// bouge pas.
#[tauri::command]
pub async fn tout_effacer(app: AppHandle) -> Result<(), String> {
    conseiller::conseiller_oublier_cle().await?;
    en_fond(move || {
        avec_exports(&app, |racine| {
            // au mieux : sans réseau, les accords s'éteignent d'eux-mêmes à leur date de fin
            for c in banque::etat(racine, Utc::now()).map(|e| e.connexions).unwrap_or_default() {
                let _ = banque::retirer_banque(racine, &Reseau::new(), &c.id);
            }
            avec_verrou(&app, effacer)
        })?;
        if let Ok(d) = app.path().app_data_dir() {
            let _ = std::fs::remove_file(d.join(format!("{}.mcpb", maille_core::conseiller::APP)));
        }
        Ok(())
    })
    .await
}

fn effacer(racine: &Path) -> anyhow::Result<()> {
    let absent = |r: std::io::Result<()>| match r {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    for f in FICHIERS {
        absent(std::fs::remove_file(racine.join(f))).with_context(|| format!("effacement de {f}"))?;
    }
    for d in DOSSIERS {
        absent(std::fs::remove_dir_all(racine.join(d))).with_context(|| format!("effacement du dossier {d}"))?;
    }
    Ok(())
}

/// Le texte exact que Claude reçoit quand il consulte le budget.
#[tauri::command]
pub async fn conseiller_envoi(app: AppHandle) -> Result<Value, String> {
    en_fond(move || donnees::budget(&app.state::<Racine>().0, maille_core::aujourd_hui())).await
}

#[derive(Serialize)]
pub struct Version {
    derniere: String,
    nouvelle: bool,
    url: String,
}

/// Demande à GitHub la dernière version publiée. Rien n'est téléchargé : la personne va la chercher elle-même.
#[tauri::command]
pub async fn version_verifier() -> Result<Version, String> {
    en_fond(|| lire_version(&Reseau::new())).await
}

fn lire_version(http: &dyn Http) -> anyhow::Result<Version> {
    let r = http.requete("GET", DERNIERE, &[("Accept", "application/vnd.github+json")], None)?;
    let actuelle = || Version { derniere: VERSION.into(), nouvelle: false, url: format!("{DEPOT}/releases/latest") };
    match r.statut {
        200 => {}
        404 => return Ok(actuelle()), // aucune version publiée
        s => bail!("GitHub n'a pas répondu ({s}). Réessaie plus tard."),
    }
    let v: Value = serde_json::from_str(&r.corps).map_err(|_| anyhow!("La réponse de GitHub est illisible. Réessaie plus tard."))?;
    let derniere = v["tag_name"].as_str().unwrap_or_default().trim_start_matches('v').to_string();
    let url = v["html_url"].as_str().filter(|u| u.starts_with(&format!("{DEPOT}/"))).map(String::from);
    let nouvelle = numeros(&derniere) > numeros(VERSION);
    Ok(Version { derniere, nouvelle, url: url.unwrap_or_else(|| actuelle().url) })
}

/// « 1.12.3-beta » -> (1, 12, 3) ; ce qui n'est pas un nombre compte pour zéro.
fn numeros(v: &str) -> (u32, u32, u32) {
    let mut n = v.split(['.', '-', '+']).map(|x| x.parse().unwrap_or(0));
    let mut suivant = || n.next().unwrap_or(0);
    (suivant(), suivant(), suivant())
}

#[cfg(test)]
mod tests {
    use super::*;
    use maille_core::reseau::{ErreurReseau, Reponse};

    struct Faux(u16, &'static str);
    impl Http for Faux {
        fn requete(&self, _: &str, url: &str, _: &[(&str, &str)], corps: Option<&str>) -> Result<Reponse, ErreurReseau> {
            assert!(url.starts_with("https://api.github.com/") && corps.is_none());
            Ok(Reponse { statut: self.0, corps: self.1.into() })
        }
    }

    #[test]
    fn versions_comparees() {
        assert!(numeros("0.10.0") > numeros("0.9.9"));
        assert!(numeros("1.0.0-beta") == numeros("1.0.0"));
        assert!(numeros("n'importe quoi") == (0, 0, 0));

        let v = lire_version(&Faux(200, r#"{"tag_name":"v99.1.0","html_url":"https://github.com/MaxCtn/maille/releases/tag/v99.1.0"}"#)).unwrap();
        assert!(v.nouvelle && v.derniere == "99.1.0" && v.url.ends_with("v99.1.0"));
        // une adresse qui mène ailleurs n'est jamais proposée
        let v = lire_version(&Faux(200, r#"{"tag_name":"v99.1.0","html_url":"https://exemple.test/x"}"#)).unwrap();
        assert_eq!(v.url, format!("{DEPOT}/releases/latest"));
        assert!(!lire_version(&Faux(404, "")).unwrap().nouvelle);
        assert!(lire_version(&Faux(500, "")).is_err());
    }

    #[test]
    fn efface_seulement_ses_fichiers() {
        let d = tempfile::tempdir().unwrap();
        for f in FICHIERS {
            std::fs::write(d.path().join(f), "x").unwrap();
        }
        for x in DOSSIERS {
            std::fs::create_dir(d.path().join(x)).unwrap();
            std::fs::write(d.path().join(x).join("a"), "x").unwrap();
        }
        std::fs::write(d.path().join("mes-notes.txt"), "à moi").unwrap();
        std::fs::create_dir(d.path().join("factures")).unwrap();
        effacer(d.path()).unwrap();
        let mut reste: Vec<_> = std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        reste.sort();
        assert_eq!(reste, ["factures", "mes-notes.txt"]);
        effacer(d.path()).unwrap(); // rien à effacer : pas une erreur
    }

    #[test]
    fn export_sans_rien_remplacer() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(libre(d.path(), "a.csv"), d.path().join("a.csv"));
        std::fs::write(d.path().join("a.csv"), "").unwrap();
        std::fs::write(d.path().join("a (2).csv"), "").unwrap();
        assert_eq!(libre(d.path(), "a.csv"), d.path().join("a (3).csv"));
    }
}
