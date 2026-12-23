//! Banques reliées, fichiers importés, comptes tenus à la main : ce que l'écran Comptes demande au cœur.
//! La page de retour de la banque rouvre l'app par `maille://retour?code=…&state=…` : l'adresse part telle quelle à
//! l'interface, et le cœur n'accepte que celle qui reprend la valeur tirée au sort de la demande en cours.

use std::sync::Mutex;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::Utc;
use maille_core::banque::{self, Application, Banque, Demande, EtatBanques, EtatConnexion, Probleme};
use maille_core::comptes::{self, CompteManuel};
use maille_core::fichiers::{self, Apercu, BilanFichier, Cible, Correspondance};
use maille_core::reseau::Reseau;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_opener::OpenerExt;

use crate::{Racine, avec_exports, avec_verrou, en_fond};

/// Accord demandé à une banque, en attente de sa réponse.
#[derive(Default)]
pub struct Attente(Mutex<Option<Demande>>);

/// Lien `maille://…` reçu du système.
pub const LIEN: &str = "maille";

#[tauri::command]
pub async fn banques_etat(app: AppHandle) -> Result<EtatBanques, String> {
    en_fond(move || banque::etat(&app.state::<Racine>().0, Utc::now())).await
}

#[tauri::command]
pub async fn banques_application(app: AppHandle, nom: String, pem: String) -> Result<Application, String> {
    en_fond(move || banque::enregistrer_application(&app.state::<Racine>().0, &Reseau::new(), &nom, &pem)).await
}

#[tauri::command]
pub async fn banques_verifier(app: AppHandle) -> Result<Application, String> {
    en_fond(move || banque::verifier_application(&app.state::<Racine>().0, &Reseau::new())).await
}

#[tauri::command]
pub async fn banques_liste(app: AppHandle, pays: String) -> Result<Vec<Banque>, String> {
    en_fond(move || banque::banques(&app.state::<Racine>().0, &Reseau::new(), &pays)).await
}

/// Ce que l'interface sait de la demande : la valeur tirée au sort reste ici.
#[derive(Serialize)]
pub struct DemandeVue {
    url: String,
    banque: String,
}

/// Prépare l'accord et ouvre la page de la banque dans le navigateur de la personne.
#[tauri::command]
pub async fn banques_demander(app: AppHandle, banque: String, pays: String) -> Result<DemandeVue, String> {
    en_fond(move || {
        let demande = banque::demander_accord(&app.state::<Racine>().0, &Reseau::new(), &banque, &pays, Utc::now())?;
        app.opener().open_url(&demande.url, None::<&str>)?;
        let vue = DemandeVue { url: demande.url.clone(), banque: demande.banque.clone() };
        *app.state::<Attente>().0.lock().unwrap_or_else(|e| e.into_inner()) = Some(demande);
        Ok(vue)
    })
    .await
}

/// `adresse` : celle où la banque renvoie. La demande reste en attente si elle est refusée : on peut en coller une autre.
#[tauri::command]
pub async fn banques_terminer(app: AppHandle, adresse: String) -> Result<EtatConnexion, String> {
    en_fond(move || {
        let attente = app.state::<Attente>();
        let demande = attente.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(demande) = demande else { anyhow::bail!("Aucune demande en cours. Choisis ta banque à nouveau.") };
        let connexion = banque::terminer_accord(&app.state::<Racine>().0, &Reseau::new(), &demande, &adresse)?;
        *attente.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(connexion)
    })
    .await
}

#[tauri::command]
pub async fn banques_retirer(app: AppHandle, id: String) -> Result<(), String> {
    en_fond(move || banque::retirer_banque(&app.state::<Racine>().0, &Reseau::new(), &id)).await
}

/// Une banque qui n'est pas à jour ; `expire` : son accord est terminé, `incomplet` : le refaire comble ce qui manque.
#[derive(Serialize)]
pub struct ProblemeVue {
    banque: String,
    expire: bool,
    incomplet: bool,
    message: String,
}

/// Interroge toutes les banques reliées et complète l'export du jour. L'interface relit les comptes ensuite.
#[tauri::command]
pub async fn mettre_a_jour(app: AppHandle) -> Result<Vec<ProblemeVue>, String> {
    en_fond(move || {
        let bilan = avec_exports(&app, |r| banque::mettre_a_jour(r, &Reseau::new(), maille_core::aujourd_hui(), Utc::now(), true))?;
        let vue = |b: banque::BilanBanque| {
            let probleme = b.probleme?;
            let (expire, incomplet) = (probleme == Probleme::AccordExpire, matches!(probleme, Probleme::Incomplet { .. }));
            let message = match probleme {
                Probleme::AccordExpire => "l'accord est terminé, refais-le pour continuer à lire tes comptes.".to_string(),
                Probleme::Incomplet { message } | Probleme::Erreur { message } => message,
            };
            Some(ProblemeVue { banque: b.banque, expire, incomplet, message })
        };
        Ok(bilan.banques.into_iter().filter_map(vue).collect())
    })
    .await
}

// ---------- retour de la banque ----------

/// Un lien `maille://` est arrivé : la fenêtre revient devant, l'interface finit la connexion.
pub fn lien_recu(app: &AppHandle, liens: Vec<Url>) {
    let Some(lien) = liens.into_iter().find(|l| l.scheme() == LIEN) else { return };
    crate::montrer(app);
    let _ = app.emit("retour-banque", lien.as_str());
}

// ---------- fichiers de la banque ----------

fn octets(contenu: &str) -> anyhow::Result<Vec<u8>> {
    STANDARD.decode(contenu).map_err(|_| anyhow::anyhow!("Ce fichier n'a pas pu être lu."))
}

#[tauri::command]
pub async fn fichier_apercu(
    app: AppHandle,
    nom: String,
    contenu: String,
    correspondance: Option<Correspondance>,
) -> Result<Apercu, String> {
    en_fond(move || fichiers::apercu(&app.state::<Racine>().0, &octets(&contenu)?, &nom, correspondance.as_ref())).await
}

#[tauri::command]
pub async fn fichier_importer(
    app: AppHandle,
    nom: String,
    contenu: String,
    correspondance: Option<Correspondance>,
    cible: Cible,
) -> Result<BilanFichier, String> {
    en_fond(move || {
        let octets = octets(&contenu)?;
        avec_exports(&app, |r| fichiers::importer(r, &octets, &nom, correspondance.as_ref(), &cible, maille_core::aujourd_hui()))
    })
    .await
}

// ---------- comptes tenus à la main ----------

#[tauri::command]
pub async fn compte_enregistrer(app: AppHandle, compte: CompteManuel) -> Result<(), String> {
    en_fond(move || avec_verrou(&app, |r| comptes::enregistrer(r, compte))).await
}

#[tauri::command]
pub async fn compte_retirer(app: AppHandle, id: String) -> Result<(), String> {
    en_fond(move || avec_verrou(&app, |r| comptes::supprimer(r, &id))).await
}

#[tauri::command]
pub async fn compte_renommer(app: AppHandle, id: String, nom: String) -> Result<(), String> {
    en_fond(move || avec_verrou(&app, |r| comptes::renommer(r, &id, &nom))).await
}
