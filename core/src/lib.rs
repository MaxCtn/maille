//! Cœur de Maille : connexion aux banques, import des relevés, base SQLite locale, classement, prévisions.

pub mod banque;
pub mod base;
pub mod calcul;
pub mod carte;
pub mod comptes;
pub mod conseiller;
pub mod contrat;
pub mod fichiers;
pub mod libelle;
pub mod regles;
pub mod reseau;
pub mod resume;

pub use contrat::Payload;
pub use resume::{charger, classer, ecrire_resume};

use std::path::{Path, PathBuf};

/// Dossier des données : $MAILLE_RACINE s'il est défini (données inventées pour développer), sinon les vraies.
pub fn racine_par_defaut() -> PathBuf {
    std::env::var_os("MAILLE_RACINE").map_or_else(vraie_racine, PathBuf::from)
}

/// Dossier des vraies données : celui que le système réserve aux apps. Jamais Documents ni Bureau : iCloud et OneDrive
/// les copient souvent en ligne.
pub fn vraie_racine() -> PathBuf {
    if cfg!(target_os = "macos") {
        variable("HOME").join("Library/Application Support/Maille")
    } else if cfg!(windows) {
        // pas %LOCALAPPDATA%\Maille : l'installateur y met l'app. Ce dossier-ci part avec elle, si la personne le coche.
        variable("LOCALAPPDATA").join("io.github.maxctn.maille").join("donnees")
    } else {
        std::env::var_os("XDG_DATA_HOME").map_or_else(|| variable("HOME").join(".local/share"), PathBuf::from).join("Maille")
    }
}

fn variable(nom: &str) -> PathBuf {
    std::env::var_os(nom).map(PathBuf::from).unwrap_or_default()
}

/// Dossier des exports CSV : `racine/exports`. S'il n'existe pas, le premier sous-dossier (par ordre alphabétique)
/// qui contient des `operations-*.csv`, pour qui range déjà ses exports ailleurs dans la racine.
pub fn dossier_exports(racine: &Path) -> PathBuf {
    let exports = racine.join("exports");
    if exports.is_dir() {
        return exports;
    }
    let mut autres: Vec<PathBuf> = fichiers(racine).filter(|p| p.is_dir() && fichiers(p).any(|f| est_export(&f))).collect();
    autres.sort();
    autres.into_iter().next().unwrap_or(exports)
}

fn fichiers(dossier: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dossier).into_iter().flatten().flatten().map(|e| e.path())
}

fn est_export(f: &Path) -> bool {
    f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("operations-") && n.ends_with(".csv"))
}

/// Heure locale de calcul, au format de `genere_le` dans resume.json.
pub fn maintenant() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Date du jour locale.
pub fn aujourd_hui() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}
