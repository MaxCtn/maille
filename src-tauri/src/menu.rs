//! Le menu du Mac, en français : celui de Tauri n'existe qu'en anglais. Chaque entrée garde son raccourci habituel.

use tauri::menu::{AboutMetadata, Menu, PredefinedMenuItem as Entree, Submenu, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Runtime};

pub fn francais<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let paquet = app.package_info();
    let a_propos = AboutMetadata {
        name: Some("Maille".into()),
        short_version: Some(paquet.version.to_string()),
        version: Some(String::new()), // sinon le Mac écrit deux fois le numéro
        copyright: Some("Tes comptes restent sur ton ordinateur.".into()),
        ..Default::default()
    };
    let filet = || Entree::separator(app);
    let maille = Submenu::with_items(
        app,
        "Maille",
        true,
        &[
            &Entree::about(app, Some("À propos de Maille"), Some(a_propos))?,
            &filet()?,
            &Entree::services(app, Some("Services"))?,
            &filet()?,
            &Entree::hide(app, Some("Masquer Maille"))?,
            &Entree::hide_others(app, Some("Masquer les autres"))?,
            &Entree::show_all(app, Some("Tout afficher"))?,
            &filet()?,
            &Entree::quit(app, Some("Quitter Maille"))?,
        ],
    )?;
    let edition = Submenu::with_items(
        app,
        "Édition",
        true,
        &[
            &Entree::undo(app, Some("Annuler"))?,
            &Entree::redo(app, Some("Rétablir"))?,
            &filet()?,
            &Entree::cut(app, Some("Couper"))?,
            &Entree::copy(app, Some("Copier"))?,
            &Entree::paste(app, Some("Coller"))?,
            &Entree::select_all(app, Some("Tout sélectionner"))?,
        ],
    )?;
    let presentation =
        Submenu::with_items(app, "Présentation", true, &[&Entree::fullscreen(app, Some("Activer le mode plein écran"))?])?;
    let fenetre = Submenu::with_id_and_items(
        app,
        WINDOW_SUBMENU_ID,
        "Fenêtre",
        true,
        &[
            &Entree::minimize(app, Some("Placer dans le Dock"))?,
            &Entree::maximize(app, Some("Réduire/Agrandir"))?,
            &filet()?,
            &Entree::close_window(app, Some("Fermer la fenêtre"))?,
        ],
    )?;
    Menu::with_items(app, &[&maille, &edition, &presentation, &fenetre])
}
