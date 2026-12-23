//! Coque Tauri de Maille : les commandes de l'interface et la surveillance du dossier des exports.
//! Tout le calcul est dans maille_core ; ici seulement le pont avec l'interface.

mod banques;
mod conseiller;
mod extension;
pub mod mcp;
#[cfg(target_os = "macos")]
mod menu;
mod reglages;

use maille_core::Payload;
use notify::{EventKind, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;

/// Dossier des données : $MAILLE_RACINE (développement, données factices), sinon celui de l'app.
struct Racine(PathBuf);
/// Un seul calcul à la fois : la base SQLite et les réglages n'ont qu'un auteur.
struct Verrou(Mutex<()>);
/// Une seule écriture d'exports à la fois. À part, car une mise à jour attend les banques : le reste de l'app continue.
struct VerrouExports(Mutex<()>);

/// Hors du fil de l'interface ; l'erreur devient un texte pour elle.
async fn en_fond<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce() -> anyhow::Result<T> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?.map_err(|e| format!("{e:#}"))
}

/// Une panne au milieu d'un calcul ne bloque pas les suivants : SQLite annule ce qui n'était pas fini.
fn prendre(verrou: &Mutex<()>) -> MutexGuard<'_, ()> {
    verrou.lock().unwrap_or_else(|e| e.into_inner())
}

fn avec_verrou<T>(app: &AppHandle, f: impl FnOnce(&Path) -> anyhow::Result<T>) -> anyhow::Result<T> {
    let verrou = app.state::<Verrou>();
    let _garde = prendre(&verrou.0);
    f(&app.state::<Racine>().0)
}

fn avec_exports<T>(app: &AppHandle, f: impl FnOnce(&Path) -> anyhow::Result<T>) -> anyhow::Result<T> {
    let verrou = app.state::<VerrouExports>();
    let _garde = prendre(&verrou.0);
    f(&app.state::<Racine>().0)
}

/// Importe les nouveaux exports puis renvoie tout le Payload.
#[tauri::command]
async fn charger(app: AppHandle) -> Result<Payload, String> {
    en_fond(move || avec_verrou(&app, |r| maille_core::charger(r, maille_core::aujourd_hui(), maille_core::maintenant()))).await
}

/// Range un marchand dans une catégorie (ajoute la règle à regles.csv), puis renvoie tout recalculé.
#[tauri::command]
async fn classer(app: AppHandle, motif: String, categorie: String) -> Result<Payload, String> {
    en_fond(move || {
        avec_verrou(&app, |r| maille_core::classer(r, &motif, &categorie, maille_core::aujourd_hui(), maille_core::maintenant()))
    })
    .await
}

/// Liste des dépenses récurrentes tenue dans l'app (abonnements, charges fixes), dans le dossier de données.
const ABONNEMENTS: &str = "abonnements.csv";

/// Contenu brut d'abonnements.csv, ou rien s'il n'existe pas encore. L'interface le lit elle-même.
#[tauri::command]
fn abonnements(app: AppHandle) -> Result<Option<String>, String> {
    match std::fs::read_to_string(app.state::<Racine>().0.join(ABONNEMENTS)) {
        Ok(texte) => Ok(Some(texte)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("lecture de {ABONNEMENTS} impossible : {e}")),
    }
}

/// Réécrit abonnements.csv (notes, résiliations modifiées dans l'app), lisible par la personne seule.
#[tauri::command]
fn enregistrer_abonnements(app: AppHandle, texte: String) -> Result<(), String> {
    let racine = &app.state::<Racine>().0;
    std::fs::create_dir_all(racine).map_err(|e| format!("création du dossier des données impossible : {e}"))?;
    maille_core::conseiller::fil::ecrire_prive(&racine.join(ABONNEMENTS), texte.as_bytes()).map_err(|e| format!("{e:#}"))
}

/// Remet la fenêtre devant.
fn montrer(app: &AppHandle) {
    if let Some(f) = app.get_webview_window("main") {
        let _ = f.unminimize();
        let _ = f.show();
        let _ = f.set_focus();
    }
}

/// Surveille le dossier des exports : dès qu'un export `operations-*.csv` est écrit (puis 2 s de calme), l'interface recharge.
fn surveiller(app: AppHandle, dossier: PathBuf) {
    std::thread::spawn(move || {
        if std::fs::create_dir_all(&dossier).is_err() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let Ok(mut veille) = notify::recommended_watcher(tx) else { return };
        if veille.watch(&dossier, RecursiveMode::NonRecursive).is_err() {
            return;
        }
        let est_export = |e: &notify::Event| {
            matches!(e.kind, EventKind::Create(_) | EventKind::Modify(_))
                && e.paths.iter().any(|p| {
                    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("operations-") && n.ends_with(".csv"))
                })
        };
        while let Ok(evt) = rx.recv() {
            if !evt.as_ref().is_ok_and(est_export) {
                continue;
            }
            // l'export écrit plusieurs fichiers : attendre que le dossier se taise
            while rx.recv_timeout(Duration::from_secs(2)).is_ok() {}
            let _ = app.emit("donnees-mises-a-jour", ());
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let app = app.menu(menu::francais);
    app
        // en premier : une seconde ouverture (dont celle d'un lien, sur Windows et Linux) revient à la fenêtre déjà là
        .plugin(tauri_plugin_single_instance::init(|app, _, _| montrer(app)))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Racine(maille_core::racine_par_defaut()))
        .manage(Verrou(Mutex::new(())))
        .manage(VerrouExports(Mutex::new(())))
        .manage(banques::Attente::default())
        .manage(conseiller::EtatConseiller::default())
        .setup(|app| {
            surveiller(app.handle().clone(), maille_core::dossier_exports(&app.state::<Racine>().0));
            // Mac et installateurs déclarent le lien eux-mêmes ; une AppImage ne le peut pas
            #[cfg(target_os = "linux")]
            let _ = app.deep_link().register_all();
            let poignee = app.handle().clone();
            app.deep_link().on_open_url(move |e| banques::lien_recu(&poignee, e.urls()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            charger,
            classer,
            abonnements,
            enregistrer_abonnements,
            banques::banques_etat,
            banques::banques_application,
            banques::banques_verifier,
            banques::banques_liste,
            banques::banques_demander,
            banques::banques_terminer,
            banques::banques_retirer,
            banques::mettre_a_jour,
            banques::fichier_apercu,
            banques::fichier_importer,
            banques::compte_enregistrer,
            banques::compte_retirer,
            banques::compte_renommer,
            reglages::infos,
            reglages::dossier_ouvrir,
            reglages::exporter,
            reglages::tout_effacer,
            reglages::version_verifier,
            reglages::conseiller_envoi,
            conseiller::conseiller_etat,
            conseiller::conseiller_demander,
            conseiller::conseiller_arreter,
            conseiller::conseiller_nouvelle,
            conseiller::conseiller_trancher_memoire,
            conseiller::conseiller_enregistrer_cle,
            conseiller::conseiller_oublier_cle,
            conseiller::conseiller_ouvrir,
            extension::claude_etat,
            extension::claude_extension
        ])
        .run(tauri::generate_context!())
        .expect("Maille n'a pas pu démarrer");
}
