//! Tests du cœur sur des données inventées.

use chrono::NaiveDate;
use maille_core::libelle::{categorie_carte_differee, cents, merchant, ville_seule};
use std::fs;
use std::path::Path;

fn jour(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

#[test]
fn marchand_sans_prefixe_bancaire() {
    assert_eq!(merchant("VIR SEPA ACME INDUSTRIES SALAIRE NOV"), "ACME INDUSTRIES SALAIRE");
    assert_eq!(merchant("VIR SEPA A LUCAS MARTIN"), "LUCAS MARTIN");
    assert_eq!(merchant("VIREMENT DE M LEFEUVRE"), "LEFEUVRE");
    assert_eq!(merchant("PRLV SEPA ENGIE HOME REF 123"), "ENGIE HOME");
    assert_eq!(merchant("PAIEMENT CB 1011 FRANPRIX NANTES"), "FRANPRIX NANTES");
    assert_eq!(merchant("CB DIFFERE 0211 SQ*ATELIER KOKO"), "SQ ATELIER KOKO");
    assert_eq!(merchant("RETRAIT DAB 0910 RENNES"), "RENNES");
    assert_eq!(merchant("12345"), "?");
    assert_eq!(merchant("3 PAIEMENTS 0412 ANGERS"), "ANGERS");
    // la catégorie que la banque colle en fin d'achat de carte différée n'est pas un morceau du nom
    assert_eq!(merchant("CB DIFFERE 0211 SNACK EXEMPLE SNACKS / REPAS AU TRAVAIL"), "SNACK EXEMPLE");
    assert_eq!(merchant("CB DIFFERE 0211 ZEPHYR ESCALADE SPORT"), "ZEPHYR ESCALADE");
    assert_eq!(categorie_carte_differee("CB DIFFERE 0211 ZEPHYR ESCALADE SPORT").map(|c| c.1), Some(Some("Sport")));
    assert_eq!(categorie_carte_differee("CB DIFFERE 0211 BOUTIQUE EXEMPLE A CATEGORISER, DIVERS").map(|c| c.1), Some(None));
    assert_eq!(categorie_carte_differee("PAIEMENT CB 0211 ZEPHYR ESCALADE SPORT"), None);
    assert!(ville_seule("PAIEMENT PSC 2310 LIMOGES") && ville_seule("3 PAIEMENTS 0412 NANTES"));
    assert!(!ville_seule("CB DIFFERE 0211 EPICERIE EXEMPLE GRANDE SURFACE") && !ville_seule("PRLV SEPA ENGIE"));
}

#[test]
fn montants_en_centimes() {
    assert_eq!(cents("-1 234,56"), Some(-123_456));
    assert_eq!(cents("1\u{202f}000,5"), Some(100_050));
    assert_eq!(cents("+12"), Some(1200));
    assert_eq!(cents("0,005"), Some(0)); // arrondi au pair
    assert_eq!(cents("0,015"), Some(2));
    assert_eq!(cents("abc"), None);
    assert_eq!(cents(""), None);
}

const ENTETE: &str =
    "compte_id;compte;type_compte;date;date_operation;montant;libelle;libelle_brut;type;categorie;a_venir\n";

fn ligne(date: &str, montant: &str, libelle: &str, wtype: &str, a_venir: bool) -> String {
    format!(
        "C1;C/C;CHECKING;{date};{date};{montant};{libelle};{libelle};{wtype};;{}\n",
        if a_venir { "oui" } else { "" }
    )
}

/// Racine factice : Engie prélevé 3 mois de suite, la banque annonce déjà le prochain, un commerçant inconnu.
fn racine(dossier: &Path) {
    let mut csv = String::from(ENTETE);
    for d in ["2026-08-12", "2026-09-12", "2026-10-12"] {
        csv += &ligne(d, "-62,00", "PRLV SEPA ENGIE HOME", "ORDER", false);
    }
    // selon la banque, la carte immédiate ne donne que la ville, la carte différée le commerçant suivi de sa catégorie
    csv += &ligne("2026-10-20", "-23,40", "PAIEMENT CB 2010 CAEN ZZ", "UNKNOWN", false);
    csv += &ligne("2026-10-21", "-12,00", "BOUTIQUE INCONNUE ZZ A catégoriser, divers", "DEFERRED_CARD", false);
    csv += &ligne("2026-10-22", "-31,50", "EPICERIE ZORBA 12 Grande surface", "DEFERRED_CARD", false);
    csv += &ligne("2026-11-12", "-62,00", "PRLV SEPA ENGIE HOME", "ORDER", true);
    fs::create_dir_all(dossier.join("exports")).unwrap();
    fs::write(dossier.join("exports/operations-2026-11-10.csv"), csv).unwrap();
    fs::write(dossier.join("exports/comptes-2026-11-10.csv"), "compte_id;compte;type_compte;solde;devise\nC1;C/C;CHECKING;500,00;EUR\n")
        .unwrap();
}

#[test]
fn echeance_annoncee_comptee_une_fois_et_point_bas() {
    let tmp = tempfile::tempdir().unwrap();
    racine(tmp.path());
    let p = maille_core::charger(tmp.path(), jour("2026-11-10"), "t".into()).unwrap();
    let energie: Vec<_> = p.resume.echeances.iter().filter(|e| e.libelle == "Engie Home").collect();
    // récurrente le 12/11 + annoncée le 12/11 : une seule ; puis la récurrente du 12/12
    assert_eq!(energie.len(), 2, "{energie:?}");
    assert_eq!(energie[0].source, "a_venir");
    assert_eq!(energie[1].date, "2026-12-12");
    let bas = p.resume.point_bas.unwrap();
    assert_eq!((bas.date.as_str(), bas.solde), ("2026-12-12", 376.0));
}

#[test]
fn classer_un_marchand_le_retire_de_a_classer() {
    let tmp = tempfile::tempdir().unwrap();
    racine(tmp.path());
    let avant = maille_core::charger(tmp.path(), jour("2026-11-10"), "t".into()).unwrap();
    assert!(avant.a_classer.iter().any(|m| m.marchand == "BOUTIQUE INCONNUE ZZ"));
    // ville seule : rien à classer, c'est une carte sans détail ; carte différée : catégorie donnée par la banque
    assert!(!avant.a_classer.iter().any(|m| m.marchand == "CAEN ZZ"));
    let cat = |m: &str| avant.operations.iter().find(|o| o.marchand == m).map(|o| o.categorie.clone());
    assert_eq!(cat("CAEN ZZ").as_deref(), Some("Carte (détail indisponible)"));
    assert_eq!(cat("EPICERIE ZORBA").as_deref(), Some("Courses"));
    let apres = maille_core::classer(tmp.path(), "BOUTIQUE INCONNUE ZZ", "Shopping", jour("2026-11-10"), "t".into()).unwrap();
    assert!(!apres.a_classer.iter().any(|m| m.marchand == "BOUTIQUE INCONNUE ZZ"));
    let op = apres.operations.iter().find(|o| o.marchand == "BOUTIQUE INCONNUE ZZ").unwrap();
    assert_eq!(op.categorie, "Shopping");
    // rejouer l'import ne double rien
    assert_eq!(apres.operations.len(), avant.operations.len());
    assert_eq!(apres.nouvelles, 0);
    // la règle est refusée si elle casserait le CSV
    assert!(maille_core::classer(tmp.path(), "A;B", "Shopping", jour("2026-11-10"), "t".into()).is_err());
}

/// Wero envoyé : de l'argent entre amis, plus rien à ranger. Un message reconnu passe avant (« Netflix » reste
/// un abonnement) ; un Wero reçu reste un virement reçu.
#[test]
fn wero_envoye_va_dans_virements_entre_amis() {
    let tmp = tempfile::tempdir().unwrap();
    racine(tmp.path());
    let chemin = tmp.path().join("exports/operations-2026-11-10.csv");
    let mut csv = fs::read_to_string(&chemin).unwrap();
    csv += &ligne("2026-10-23", "-15,00", "VIR INST WERO A LUCAS MARTIN", "TRANSFER", false);
    csv += &ligne("2026-10-24", "-4,50", "VIR INST WERO A LUCAS MARTIN NETFLIX", "TRANSFER", false);
    csv += &ligne("2026-10-25", "20,00", "VIR INST WERO DE LUCAS MARTIN", "TRANSFER", false);
    fs::write(&chemin, csv).unwrap();
    let p = maille_core::charger(tmp.path(), jour("2026-11-10"), "t".into()).unwrap();
    let cat = |d: &str| p.operations.iter().find(|o| o.date == d).map(|o| o.categorie.clone());
    assert_eq!(cat("2026-10-23").as_deref(), Some("Virements entre amis"));
    assert_eq!(cat("2026-10-24").as_deref(), Some("Abonnements"));
    assert_eq!(cat("2026-10-25").as_deref(), Some("Virements reçus"));
    assert!(!p.a_classer.iter().any(|m| m.marchand.starts_with("WERO")), "{:?}", p.a_classer);
}

#[test]
fn categories_a_partir_du_premier_mois_detaille() {
    use maille_core::calcul::{StatMois, debut_categories};
    use std::collections::BTreeMap;
    let mois = |sans_detail: i64| StatMois {
        sorties: 100,
        cats: vec![("Carte (détail indisponible)".into(), sans_detail), ("Courses".into(), 100 - sans_detail)],
        ..Default::default()
    };
    let suite = |v: &[i64]| -> BTreeMap<String, StatMois> {
        v.iter().enumerate().map(|(i, &s)| (format!("2026-{:02}", i + 1), mois(s))).collect()
    };
    // avant : la carte ne donne que la ville ; depuis mars : le détail
    assert_eq!(debut_categories(&suite(&[80, 90, 10, 0])).as_deref(), Some("2026-03"));
    // un mois flou au milieu coupe tout ce qui précède
    assert_eq!(debut_categories(&suite(&[0, 70, 0, 0])).as_deref(), Some("2026-03"));
    // tout est détaillé : rien à couper ; le dernier mois est flou : on montre tout
    assert_eq!(debut_categories(&suite(&[10, 0, 20])), None);
    assert_eq!(debut_categories(&suite(&[0, 0, 60])), None);
}

#[test]
fn dossier_des_exports_trouve_un_autre_sous_dossier() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(maille_core::dossier_exports(tmp.path()), tmp.path().join("exports"));
    fs::create_dir_all(tmp.path().join("archives")).unwrap(); // sans export : ignoré
    fs::create_dir_all(tmp.path().join("banque")).unwrap();
    fs::write(tmp.path().join("banque/operations-2026-11-10.csv"), "").unwrap();
    assert_eq!(maille_core::dossier_exports(tmp.path()), tmp.path().join("banque"));
    fs::create_dir_all(tmp.path().join("exports")).unwrap();
    assert_eq!(maille_core::dossier_exports(tmp.path()), tmp.path().join("exports"));
}
