//! Import des exports dans `finances.db` : un ancien export est une photo de tout l'historique, un export
//! Enable Banking n'apporte que des opérations nouvelles. Données inventées.

use std::fs;
use std::path::Path;

const ENTETE: &str =
    "compte_id;compte;type_compte;date;date_operation;montant;libelle;libelle_brut;type;categorie;a_venir\n";
/// Un café de 2,50 € acheté le 03/12 avec la carte à débit différé, prélevé fin décembre.
const CAFE: &str = "C1-CB;CARTE;CARD;2026-12-31;2026-12-03;-2,50;CAFE DU COIN;CAFE DU COIN;DEFERRED_CARD;;\n";

/// Écrit l'export du jour ; `diagnostic` : première ligne du diagnostic écrit à côté (aucun pour une photo).
fn exporter(racine: &Path, jour: &str, lignes: &[&str], diagnostic: Option<&str>) {
    let dossier = racine.join("exports");
    fs::create_dir_all(&dossier).unwrap();
    fs::write(dossier.join(format!("operations-{jour}.csv")), String::from(ENTETE) + &lignes.concat()).unwrap();
    fs::write(dossier.join(format!("comptes-{jour}.csv")), "compte_id;compte;type_compte;solde;devise\nC1-CB;CARTE;CARD;;EUR\n")
        .unwrap();
    if let Some(d) = diagnostic {
        fs::write(dossier.join(format!("diagnostic-{jour}.txt")), format!("{d}\n\nComptes : 1\n")).unwrap();
    }
}

/// Première ligne du diagnostic d'une lecture par Enable Banking.
fn enable_banking(jour: &str) -> String {
    format!("Diagnostic export Enable Banking du {jour} (aucun montant, libellé ni numéro de compte)")
}

/// Importe, puis compte les cafés en base et les opérations que cet import a ajoutées.
fn cafes(racine: &Path) -> (usize, usize) {
    let a = maille_core::resume::analyser(racine).unwrap();
    (a.ops.iter().filter(|o| o.compte == "C1-CB" && o.cts == -250).count(), a.ajoutees)
}

#[test]
fn achat_identique_signale_dans_un_autre_export_arrive_en_base() {
    // deux cafés identiques le même jour, la banque signale le second une semaine plus tard
    let tmp = tempfile::tempdir().unwrap();
    exporter(tmp.path(), "2026-12-07", &[CAFE], Some(&enable_banking("2026-12-07")));
    exporter(tmp.path(), "2026-12-14", &[CAFE], Some(&enable_banking("2026-12-14")));
    assert_eq!(cafes(tmp.path()), (2, 2));
    assert_eq!(cafes(tmp.path()), (2, 0)); // rejouer l'import ne double rien
}

#[test]
fn ajout_apres_une_photo() {
    let tmp = tempfile::tempdir().unwrap();
    exporter(tmp.path(), "2026-11-20", &[CAFE], None);
    exporter(tmp.path(), "2026-12-07", &[CAFE], Some(&enable_banking("2026-12-07")));
    assert_eq!(cafes(tmp.path()), (2, 2));
}

#[test]
fn photos_comptees_une_fois() {
    let tmp = tempfile::tempdir().unwrap();
    exporter(tmp.path(), "2026-11-10", &[CAFE], None);
    exporter(tmp.path(), "2026-11-20", &[CAFE], None);
    assert_eq!(cafes(tmp.path()), (1, 1));
}

#[test]
fn photo_completee_le_meme_jour_reste_une_photo() {
    // l'export Enable Banking a complété la photo du jour : le fichier contient tout l'historique
    let tmp = tempfile::tempdir().unwrap();
    exporter(tmp.path(), "2026-11-10", &[CAFE], None);
    let complete = "Diagnostic export Enable Banking ajouté à la photo du 2026-11-20 (aucun montant, libellé ni numéro de compte)";
    exporter(tmp.path(), "2026-11-20", &[CAFE, CAFE], Some(complete));
    assert_eq!(cafes(tmp.path()), (2, 2));
}
