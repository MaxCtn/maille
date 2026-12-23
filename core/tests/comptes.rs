//! Comptes : noms et banques, comptes saisis à la main, app encore vide, « il te reste ». Données inventées.

use chrono::NaiveDate;
use maille_core::comptes::{self, CompteManuel};
use maille_core::{Payload, resume};
use std::fs;
use std::path::Path;

const ENTETE: &str =
    "compte_id;compte;type_compte;date;date_operation;montant;libelle;libelle_brut;type;categorie;a_venir\n";

fn jour(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn payload(racine: &Path, auj: &str) -> Payload {
    resume::charger(racine, jour(auj), "2026-10-20T12:00:00".into()).unwrap()
}

/// Un salaire le 28, un loyer le 5, une assurance le 22, trois mois de suite ; 1 000 € sur le compte au 20 octobre.
fn racine(dossier: &Path, comptes: &str) {
    let mut csv = String::from(ENTETE);
    for m in ["07", "08", "09"] {
        for (j, montant, libelle, genre) in [
            ("28", "2000,00", "VIR SEPA ACME SALAIRE", "TRANSFER"),
            ("05", "-600,00", "PRLV SEPA LOYER EXEMPLE", "ORDER"),
            ("22", "-40,00", "PRLV SEPA ASSURANCE EXEMPLE", "ORDER"),
        ] {
            csv += &format!("C1;C/C;CHECKING;2026-{m}-{j};2026-{m}-{j};{montant};{libelle};{libelle};{genre};;\n");
        }
    }
    csv += "C1;C/C;CHECKING;2026-10-05;2026-10-05;-600,00;PRLV SEPA LOYER EXEMPLE;PRLV SEPA LOYER EXEMPLE;ORDER;;\n";
    let exports = dossier.join("exports");
    fs::create_dir_all(&exports).unwrap();
    fs::write(exports.join("operations-2026-10-20.csv"), csv).unwrap();
    fs::write(exports.join("comptes-2026-10-20.csv"), comptes).unwrap();
}

const COMPTES: &str = "compte_id;compte;type_compte;solde;devise\nC1;COMPTE CHEQUES;CHECKING;1000,00;EUR\nC2;;SAVINGS;500,00;EUR\n";

#[test]
fn il_te_reste_jusqu_a_la_paie() {
    let tmp = tempfile::tempdir().unwrap();
    racine(tmp.path(), COMPTES);
    let l = payload(tmp.path(), "2026-10-20").libre.expect("solde connu");
    // 1 000 € moins l'assurance du 22 ; le loyer du 5 arrive après la paie du 28
    assert_eq!((l.montant, l.promis, l.jours), (960.0, 40.0, 8));
    assert_eq!(l.paie.map(|p| (p.date, p.montant)), Some(("2026-10-28".to_string(), 2000.0)));
}

#[test]
fn sans_solde_pas_de_reste() {
    let tmp = tempfile::tempdir().unwrap();
    racine(tmp.path(), "compte_id;compte;type_compte;solde;devise\nC1;;CHECKING;;EUR\n");
    assert!(payload(tmp.path(), "2026-10-20").libre.is_none());
}

#[test]
fn nom_banque_et_date_du_solde() {
    let tmp = tempfile::tempdir().unwrap();
    racine(
        tmp.path(),
        "compte_id;compte;type_compte;solde;devise;banque;solde_au\nC1;COMPTE CHEQUES;CHECKING;1000,00;EUR;Banque Exemple;2026-10-19\nC2;;SAVINGS;500,00;EUR;;\n",
    );
    let c = payload(tmp.path(), "2026-10-20").comptes;
    assert_eq!((c[0].nom.as_str(), c[0].banque.as_deref(), c[0].solde_au.as_deref()), ("Compte cheques", Some("Banque Exemple"), Some("2026-10-19")));
    // rien dans l'export : le nom vient du type, la date de celle de l'export
    assert_eq!((c[1].nom.as_str(), c[1].banque.as_deref(), c[1].solde_au.as_deref()), ("Livret", None, Some("2026-10-20")));
    assert!(!c[0].manuel);
}

#[test]
fn base_d_avant_reprise() {
    // finances.db créée par une version sans nom, banque ni date de solde
    let tmp = tempfile::tempdir().unwrap();
    let base = rusqlite::Connection::open(tmp.path().join("finances.db")).unwrap();
    base.execute_batch("CREATE TABLE comptes (compte_id TEXT PRIMARY KEY, type_compte TEXT, solde_cts INTEGER, export TEXT);").unwrap();
    drop(base);
    racine(tmp.path(), COMPTES);
    assert_eq!(payload(tmp.path(), "2026-10-20").comptes[0].solde, Some(1000.0));
}

#[test]
fn app_vide_sans_erreur() {
    let tmp = tempfile::tempdir().unwrap();
    let p = payload(tmp.path(), "2026-10-20");
    assert!(p.operations.is_empty() && p.comptes.is_empty() && p.export_du.is_none() && p.libre.is_none());
}

#[test]
fn compte_saisi_a_la_main() {
    let tmp = tempfile::tempdir().unwrap();
    let livret = |id: Option<&str>, solde: f64| CompteManuel {
        id: id.unwrap_or_default().into(),
        nom: " Livret A ".into(),
        banque: "Banque Exemple".into(),
        type_compte: "SAVINGS".into(),
        solde,
        solde_au: "2026-10-01".into(),
    };
    comptes::enregistrer(tmp.path(), livret(None, 1500.0)).unwrap();
    let c = payload(tmp.path(), "2026-10-20").comptes;
    assert_eq!((c.len(), c[0].nom.as_str(), c[0].solde, c[0].manuel), (1, "Livret A", Some(1500.0), true));
    // même identifiant : le solde est remplacé, pas ajouté
    comptes::enregistrer(tmp.path(), livret(Some(&c[0].id), 1600.0)).unwrap();
    let c = payload(tmp.path(), "2026-10-20").comptes;
    assert_eq!((c.len(), c[0].solde), (1, Some(1600.0)));
    comptes::supprimer(tmp.path(), &c[0].id).unwrap();
    assert!(payload(tmp.path(), "2026-10-20").comptes.is_empty());
    // un compte de la banque ne se supprime pas ainsi, et un nom vide est refusé
    assert!(comptes::supprimer(tmp.path(), "inconnu").is_err());
    let mut sans_nom = livret(None, 1.0);
    sans_nom.nom = "  ".into();
    assert!(comptes::enregistrer(tmp.path(), sans_nom).is_err());
}

#[test]
fn renommer_un_compte_de_la_banque() {
    let tmp = tempfile::tempdir().unwrap();
    racine(tmp.path(), COMPTES);
    comptes::renommer(tmp.path(), "C1", "Compte joint").unwrap();
    assert_eq!(payload(tmp.path(), "2026-10-20").comptes[0].nom, "Compte joint");
    comptes::renommer(tmp.path(), "C1", " ").unwrap(); // vide : retour au nom de la banque
    assert_eq!(payload(tmp.path(), "2026-10-20").comptes[0].nom, "Compte cheques");
}

/// Opérations du compte courant et de la carte différée : `(compte, type, date, achat, montant, libellé, genre)`.
fn ecrire_ops(dossier: &Path, lignes: &[(&str, &str, String, String, &str, &str, &str)]) {
    let exports = dossier.join("exports");
    fs::create_dir_all(&exports).unwrap();
    let corps: String = lignes
        .iter()
        .map(|(compte, genre, date, achat, montant, libelle, operation)| {
            format!("{compte};;{genre};{date};{achat};{montant};{libelle};{libelle};{operation};;\n")
        })
        .collect();
    fs::write(exports.join("operations-2026-10-20.csv"), String::from(ENTETE) + &corps).unwrap();
    fs::write(exports.join("comptes-2026-10-20.csv"), COMPTES).unwrap();
}

#[test]
fn abonnements_reconnus_meme_payes_par_carte() {
    let tmp = tempfile::tempdir().unwrap();
    let mut lignes = Vec::new();
    for m in ["07", "08", "09", "10"] {
        let jour = |j: &str| format!("2026-{m}-{j}");
        // carte immédiate : une musique, et deux applis au même nom ; carte différée : une vidéo
        lignes.push(("C1", "CHECKING", jour("03"), jour("03"), "-10,99", "MUSIQUE EXEMPLE", "CARD"));
        lignes.push(("C1", "CHECKING", jour("06"), jour("06"), "-2,99", "BOUTIQUE APPLIS", "CARD"));
        lignes.push(("C1", "CHECKING", jour("14"), jour("14"), "-9,99", "BOUTIQUE APPLIS", "CARD"));
        lignes.push(("C1-CB", "CARD", jour("28"), jour("11"), "-13,49", "VIDEO EXEMPLE", "DEFERRED_CARD"));
        // le café du coin, un matin sur deux au même prix : une habitude, pas un abonnement
        for j in ["01", "02", "04", "05", "07", "08", "09", "10", "12", "13", "15", "16", "17"] {
            lignes.push(("C1", "CHECKING", jour(j), jour(j), "-4,50", "CAFE EXEMPLE", "CARD"));
        }
    }
    ecrire_ops(tmp.path(), &lignes);
    let p = payload(tmp.path(), "2026-10-20");
    let vus: Vec<(&str, f64)> = p.recurrents.iter().map(|r| (r.nom.as_str(), r.montant)).collect();
    assert_eq!(vus, [("Video Exemple", 13.49), ("Musique Exemple", 10.99), ("Boutique Applis", 9.99), ("Boutique Applis", 2.99)]);
    // le café n'est pas annoncé non plus dans les prochains prélèvements, ni la vidéo (déjà dans le relevé de carte)
    let prevus: Vec<String> = p.resume.echeances.iter().map(|e| e.libelle.to_lowercase()).collect();
    assert!(prevus.iter().any(|l| l.contains("musique")), "{prevus:?}");
    assert!(prevus.iter().all(|l| !l.contains("cafe") && !l.contains("video")), "{prevus:?}");
}
