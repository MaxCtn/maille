//! Import d'un relevé : un fichier inventé par format de banque dans `tests/releves/`, dans son encodage d'origine, puis
//! ce que chaque banque écrit à sa façon (dates, montants, colonnes), les refus et le rangement sans doublon.

use std::fs;
use std::path::Path;

use chrono::NaiveDate;
use maille_core::fichiers::{self, Apercu, BilanFichier, Cible, Correspondance, Format};
use maille_core::resume::{self, Analyse};
use tempfile::TempDir;

macro_rules! releve {
    ($nom:literal) => {
        &include_bytes!(concat!("releves/", $nom))[..]
    };
}

fn jour(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

/// Ce que Maille comprend seul d'un fichier, sans rien savoir d'avant.
fn voir(octets: &[u8]) -> Apercu {
    fichiers::apercu(Path::new("/dossier-absent"), octets, "releve.csv", None).unwrap()
}

/// Message rendu à la place d'un aperçu.
fn refus(octets: &[u8]) -> String {
    fichiers::apercu(Path::new("/dossier-absent"), octets, "releve.csv", None).unwrap_err().to_string()
}

/// « 2026-11-13 -4.20 CAFÉ DU COIN »
fn lignes(a: &Apercu) -> Vec<String> {
    a.operations.iter().map(|o| format!("{} {:+.2} {}", o.date, o.montant, o.libelle)).collect()
}

/// Dates et montants d'un CSV écrit dans le test.
fn operations(csv: &str) -> Vec<String> {
    lignes(&voir(csv.as_bytes()))
}

/// Vérifie banque, compte, type et solde ; renvoie l'aperçu.
fn compte(octets: &[u8], banque: &str, numero: &str, nature: &str, solde: Option<(f64, &str)>) -> Apercu {
    let a = voir(octets);
    let ou_rien = |t: &Option<String>| t.clone().unwrap_or_default();
    assert_eq!((ou_rien(&a.banque), ou_rien(&a.compte), ou_rien(&a.type_compte)), (banque.into(), numero.into(), nature.into()));
    assert_eq!((a.solde, a.solde_au.as_deref()), (solde.map(|s| s.0), solde.map(|s| s.1)));
    assert_eq!(a.nb, a.operations.len());
    a
}

// ---------- chaque banque se reconnaît seule ----------

#[test]
fn boursobank() {
    // deux colonnes « Solde » : le montant (virgule), puis le solde du compte (point)
    let a = compte(releve!("boursobank-2026.csv"), "BoursoBank", "5678", "", Some((1250.30, "2026-11-14")));
    let attendues = [
        "2026-11-14 -4.20 CARTE 13/11/26 BOULANGERIE DU PORT CB*1234",
        "2026-11-12 +2195.16 VIR SEPA ACME INDUSTRIES",
        "2026-11-10 -31.08 PRLV SEPA EAU DU CANAL",
    ];
    assert_eq!(lignes(&a), attendues);
    assert_eq!((a.format, a.illisibles), (Format::Csv, 0));
    assert_eq!((a.du.as_deref(), a.au.as_deref()), (Some("2026-11-10"), Some("2026-11-14")));
    let colonnes = Correspondance { date: 0, libelle: vec![2], montant: Some(6), ..Default::default() };
    assert_eq!(a.correspondance, Some(colonnes));
    assert_eq!((a.colonnes.len(), a.lignes.len(), a.lignes[0][7].as_str()), (12, 3, ""));
}

#[test]
fn boursobank_d_avant() {
    let recent = releve!("boursobank-2023.csv");
    let attendues = ["2023-11-14 -23.50 VIR Loyer partagé", "2023-11-13 +1000.00 VIR SEPA CAMILLE EXEMPLE"];
    let a = compte(recent, "BoursoBank", "5679", "SAVINGS", Some((976.5, "2023-11-14")));
    assert_eq!(lignes(&a), attendues);

    // `supplierFound` n'existait pas en 2022, `comment` non plus en 2019
    let sans = |texte: &str, colonne: usize| -> String {
        let garder = |l: &str| l.split(';').enumerate().filter(|(i, _)| *i != colonne).map(|(_, c)| c).collect::<Vec<_>>().join(";");
        texte.lines().map(|l| garder(l) + "\n").collect()
    };
    let de_2022 = sans(std::str::from_utf8(recent).unwrap(), 5);
    let de_2019 = sans(&de_2022, 6);
    assert!(de_2019.lines().next().unwrap().ends_with("categoryParent;amount;accountNum;accountLabel;accountbalance"));
    for ancien in [de_2022, de_2019] {
        let a = compte(ancien.as_bytes(), "BoursoBank", "5679", "SAVINGS", Some((976.5, "2023-11-14")));
        assert_eq!(lignes(&a), attendues);
    }
}

#[test]
fn credit_agricole() {
    // préambule, libellés sur plusieurs lignes, débit et crédit tous deux positifs
    let octets = releve!("credit-agricole.csv");
    let a = compte(octets, "Crédit Agricole", "8901", "CHECKING", Some((1234.56, "2026-11-15")));
    let attendues = [
        "2026-11-13 -4.20 PAIEMENT PAR CARTE X1234 CAFÉ DU COIN 12/11",
        "2026-11-12 +2195.16 VIREMENT EN VOTRE FAVEUR ACME INDUSTRIES SALAIRE NOVEMBRE",
        "2026-11-10 -31.08 PRELEVEMENT EAU DU CANAL",
    ];
    assert_eq!((lignes(&a), a.illisibles), (attendues.map(String::from).to_vec(), 0));
    let texte = encoding_rs::WINDOWS_1252.decode(octets).0.replace("Euros;", "euros;");
    assert_eq!(lignes(&compte(texte.as_bytes(), "Crédit Agricole", "8901", "CHECKING", a.solde.zip(a.solde_au.as_deref()))), attendues);
}

#[test]
fn societe_generale() {
    let a = compte(releve!("societe-generale-2022.csv"), "Société Générale", "", "", None);
    let attendues = [
        "2026-11-13 -4.20 CARTE X1234 12/11 CAFÉ DU COIN",
        "2026-11-12 +2195.16 VIR RECU DE: ACME INDUSTRIES MOTIF: SALAIRE",
        "2026-11-10 -31.08 PRELEVEMENT EUROPEEN DE: EAU DU CANAL",
    ];
    assert_eq!(lignes(&a), attendues);

    let ancien = releve!("societe-generale-2018.csv");
    let monnaie = encoding_rs::WINDOWS_1252.decode(ancien).0.replace("Devise", "Monnaie");
    for octets in [ancien, monnaie.as_bytes()] {
        let a = compte(octets, "Société Générale", "5678", "", Some((1234.56, "2020-11-15")));
        assert_eq!(lignes(&a), ["2020-11-13 -4.20 CARTE X1234 12/11 CAFÉ DU COIN", "2020-11-12 +2195.16 VIR RECU ACME INDUSTRIES"]);
    }
}

#[test]
fn lcl_sans_en_tete() {
    let a = compte(releve!("lcl.csv"), "LCL", "456X", "", Some((1234.56, "2026-11-15")));
    let attendues = [
        "2026-11-13 -4.20 CB CAFÉ DU COIN 12/11/26",
        "2026-11-12 +2195.16 VIREMENT ACME INDUSTRIES",
        "2026-11-10 -31.08 PRLV SEPA EAU DU CANAL",
        "2026-11-09 -50.00 CHEQUE EMIS",
    ];
    assert_eq!((lignes(&a), a.illisibles, a.colonnes.len()), (attendues.map(String::from).to_vec(), 0, 0));
    // un livret n'a que des entrées : ses lignes de solde suffisent à reconnaître le format
    let livret = "31/12/2026;12,5;Intérêts;;;INTERETS 2026;0;\n31/12/2026;1012,5;;01234 123457Y;;;;\n";
    let a = compte(livret.as_bytes(), "LCL", "457Y", "", Some((1012.5, "2026-12-31")));
    assert_eq!(lignes(&a), ["2026-12-31 +12.50 INTERETS 2026"]);
}

#[test]
fn revolut() {
    // net = montant moins frais ; un paiement en attente ou annulé n'a pas eu lieu
    let a = compte(releve!("revolut-en.csv"), "Revolut", "", "", Some((75.30, "2026-11-12")));
    let anglais = [
        "2026-11-10 +100.00 Payment from Camille Exemple",
        "2026-11-12 -4.20 Café du Coin",
        "2026-11-12 -20.50 Cash withdrawal",
    ];
    assert_eq!((lignes(&a), a.illisibles), (anglais.map(String::from).to_vec(), 0));
    assert_eq!(a.correspondance.unwrap().date_operation, Some(2));
    let a = compte(releve!("revolut-fr.csv"), "Revolut", "", "", Some((75.30, "2026-11-12")));
    let francais = [
        "2026-11-10 +100.00 Paiement de Camille Exemple",
        "2026-11-12 -4.20 Café du Coin",
        "2026-11-12 -20.50 Retrait d'espèces",
    ];
    assert_eq!((lignes(&a), a.illisibles), (francais.map(String::from).to_vec(), 0));
    // une poche d'épargne dans le même fichier : aucun des deux soldes n'est celui du tout
    let deux = String::from_utf8_lossy(releve!("revolut-fr.csv")).replace("Retrait,Actuel", "Retrait,Épargne");
    assert_eq!(compte(deux.as_bytes(), "Revolut", "", "", None).nb, 3);
}

#[test]
fn n26() {
    let a = compte(releve!("n26.csv"), "N26", "", "", None);
    let attendues =
        ["2026-11-12 +2195.16 ACME INDUSTRIES Salaire novembre", "2026-11-13 -4.20 Café du Coin", "2026-11-14 -11.55 Harbour Books"];
    assert_eq!((lignes(&a), a.illisibles), (attendues.map(String::from).to_vec(), 0));
    // une colonne Category peut suivre Payment Reference
    let avec = String::from_utf8_lossy(releve!("n26.csv")).replace("\"Account Name\"", "\"Category\",\"Account Name\"").replace("\"Compte principal\"", "\"Divers\",\"Compte principal\"");
    assert_eq!(lignes(&compte(avec.as_bytes(), "N26", "", "", None)), attendues);

    // « Numéro de compte » est celui du bénéficiaire : deux numéros ne font pas deux comptes
    let a = compte(releve!("n26-ancien.csv"), "N26", "", "", None);
    let attendues =
        ["2021-11-12 +2195.16 ACME INDUSTRIES Salaire novembre", "2021-11-13 -4.20 Café du Coin", "2021-11-14 -31.08 EAU DU CANAL Facture 12"];
    assert_eq!(lignes(&a), attendues);
}

#[test]
fn fortuneo() {
    let a = compte(releve!("fortuneo.csv"), "Fortuneo", "", "", None);
    let attendues = ["2026-11-13 -4.20 CARTE 12/11 CAFÉ DU COIN", "2026-11-12 +2195.16 VIR ACME INDUSTRIES", "2026-11-10 -31.08 PRLV EAU DU CANAL"];
    assert_eq!(lignes(&a), attendues);
}

#[test]
fn cic_et_credit_mutuel() {
    // les deux écrivent le même fichier : la banque reste à dire. ISO-8859-15 (« œ »), du plus ancien au plus récent
    let attendues = ["2026-11-10 -31.08 PRLV SEPA EAU DU CANAL", "2026-11-12 +2195.16 VIR ACME INDUSTRIES", "2026-11-13 -4.20 PAIEMENT CB 1211 AU CŒUR DU PAIN"];
    for octets in [releve!("cic.csv"), releve!("cic-montant.csv")] {
        assert_eq!(lignes(&compte(octets, "", "", "", Some((1250.30, "2026-11-13")))), attendues);
    }
}

#[test]
fn caisse_d_epargne_et_banque_populaire() {
    let a = compte(releve!("caisse-epargne.csv"), "Caisse d'Épargne", "", "", None);
    let attendues = [
        "2026-11-13 -4.20 CB CAFE DU COIN FACT 121126",
        "2026-11-12 +2195.16 VIR SEPA ACME INDUSTRIES SALAIRE NOVEMBRE",
        "2026-11-10 -31.08 PRLV EAU DU CANAL",
    ];
    assert_eq!(lignes(&a), attendues);
    let colonnes = Correspondance { date: 0, libelle: vec![2, 4], montant: None, debit: Some(8), credit: Some(9), date_operation: Some(10) };
    assert_eq!(a.correspondance, Some(colonnes));

    let a = compte(releve!("banque-populaire.csv"), "Banque Populaire", "", "", None);
    assert_eq!(lignes(&a), ["2026-11-13 -4.20 CAFE DU COIN 121126 CB****1234", "2026-11-12 +2195.16 ACME INDUSTRIES SALAIRE NOVEMBRE"]);
}

#[test]
fn la_banque_postale() {
    let attendues =
        ["2026-11-13 -4.20 ACHAT CB CAFÉ DU COIN 12.11.26", "2026-11-12 +2195.16 VIREMENT DE ACME INDUSTRIES", "2026-11-10 -31.08 PRELEVEMENT DE EAU DU CANAL"];
    for octets in [releve!("la-banque-postale.csv"), releve!("la-banque-postale.tsv")] {
        assert_eq!(lignes(&compte(octets, "La Banque Postale", "A020", "CHECKING", Some((1234.56, "2026-11-15")))), attendues);
    }
}

#[test]
fn trade_republic() {
    // espèces = montant + frais + taxe ; un transfert de titres ne bouge pas d'argent
    let a = compte(releve!("trade-republic.csv"), "Trade Republic", "", "", None);
    let attendues = [
        "2026-11-10 +500.00 Virement reçu Camille Exemple Épargne",
        "2026-11-12 -101.00 Achat Fonds Monde Exemple",
        "2026-11-14 +1.05 Intérêts",
    ];
    assert_eq!((lignes(&a), a.illisibles), (attendues.map(String::from).to_vec(), 0));
}

#[test]
fn paypal() {
    // le net, frais déduits ; les livres sterling ne s'additionnent pas aux euros
    let a = compte(releve!("paypal.csv"), "PayPal", "", "", None);
    let attendues = ["2026-11-13 -23.50 Librairie des Quais", "2026-11-12 +50.00 General Deposit", "2026-11-11 +19.06 Vente Exemple"];
    assert_eq!((lignes(&a), a.illisibles), (attendues.map(String::from).to_vec(), 1));
}

#[test]
fn ancien_csv_sans_en_tete() {
    // une ligne sur le compte, puis date, catégories, libellé et montant
    let a = compte(releve!("bnp-ancien.csv"), "", "", "CHECKING", None);
    let attendues =
        ["2026-11-13 -4.20 FACTURE CARTE DU 121126 CAFE DU COIN", "2026-11-12 +2195.16 VIR SEPA RECU ACME INDUSTRIES", "2026-11-10 -31.08 PRLV SEPA EAU DU CANAL"];
    assert_eq!((lignes(&a), a.illisibles), (attendues.map(String::from).to_vec(), 0));
}

// ---------- OFX et QIF ----------

#[test]
fn ofx_sans_balises_fermantes() {
    // le solde comptable, pas le disponible ; un « & » seul reste un « & »
    let a = compte(releve!("compte.ofx"), "Banque Exemple", "5678", "CHECKING", Some((1250.30, "2026-11-15")));
    let attendues = [
        "2026-11-13 -4.20 CAFÉ DU COIN & FILS PAIEMENT CB",
        "2026-11-12 +2195.16 VIR ACME INDUSTRIES SALAIRE",
        "2026-11-10 -31.08 CHEQUE 1234567",
    ];
    assert_eq!((lignes(&a), a.format, a.illisibles), (attendues.map(String::from).to_vec(), Format::Ofx, 0));
    assert!(a.colonnes.is_empty() && a.lignes.is_empty() && a.correspondance.is_none());
}

#[test]
fn ofx_en_xml() {
    // le compte à l'autre bout du virement n'est pas celui du relevé
    let a = compte(releve!("livret-xml.ofx"), "", "5679", "SAVINGS", Some((1000.45, "2026-11-13")));
    assert_eq!(lignes(&a), ["2026-11-12 +1000.00 Virement épargne & projets", "2026-11-13 +0.45 Intérêts"]);
    // tout sur une seule ligne : la même chose
    let serre = String::from_utf8_lossy(releve!("livret-xml.ofx")).lines().map(str::trim).collect::<String>();
    assert_eq!(lignes(&voir(serre.as_bytes())), lignes(&a));
}

#[test]
fn ofx_de_carte() {
    let a = compte(releve!("carte.ofx"), "", "1234", "CARD", Some((-20.50, "2026-11-22")));
    assert_eq!(lignes(&a), ["2026-11-12 -12.50 LIBRAIRIE DES QUAIS", "2026-11-21 -8.00 CAFE DU COIN"]);
}

#[test]
fn ofx_de_plusieurs_comptes() {
    let un = "<STMTRS><CURDEF>EUR<BANKACCTFROM><ACCTID>111111</BANKACCTFROM><BANKTRANLIST><STMTTRN><DTPOSTED>20261112<TRNAMT>-1.00<NAME>UN</STMTTRN></BANKTRANLIST></STMTRS>";
    let deux = un.replace("111111", "222222");
    let ofx = |corps: &str| format!("OFXHEADER:100\n\n<OFX><BANKMSGSRSV1><STMTTRNRS>{corps}</STMTTRNRS></BANKMSGSRSV1></OFX>");
    assert!(refus(ofx(&format!("{un}{deux}")).as_bytes()).starts_with("Ce fichier réunit plusieurs comptes."));
    // le même compte sur deux périodes, ou un second compte sans opération : un seul relevé
    assert_eq!(voir(ofx(&un.repeat(2)).as_bytes()).nb, 2);
    let vide = "<STMTRS><CURDEF>EUR<BANKACCTFROM><ACCTID>222222</BANKACCTFROM><LEDGERBAL><BALAMT>5.00<DTASOF>20261115</LEDGERBAL></STMTRS>";
    let a = voir(ofx(&format!("{vide}{un}")).as_bytes());
    assert_eq!((a.nb, a.compte.as_deref(), a.solde), (1, Some("1111"), None));
}

#[test]
fn ofx_dans_une_autre_devise() {
    let livres = String::from_utf8_lossy(releve!("carte.ofx")).replace("<CURDEF>EUR", "<CURDEF>GBP");
    assert_eq!(refus(livres.as_bytes()), "Ce compte est en GBP : Maille ne compte que les euros.");
}

#[test]
fn qif() {
    // le solde de départ n'est pas une opération
    let a = compte(releve!("compte.qif"), "", "", "CHECKING", None);
    let attendues = ["2026-11-13 -4.20 CAFÉ DU COIN PAIEMENT CB", "2026-11-12 +2195.16 VIR ACME INDUSTRIES", "2026-11-10 -31.08 CHEQUE 1234567"];
    assert_eq!((lignes(&a), a.format, a.illisibles), (attendues.map(String::from).to_vec(), Format::Qif, 0));
    let a = compte(releve!("carte.qif"), "", "", "CARD", None);
    assert_eq!(lignes(&a), ["2026-11-12 -1234.56 Librairie des Quais", "2026-11-03 -8.00 Café du Coin"]);
    // une liste de catégories avant les opérations, comme les logiciels de comptes en écrivent
    let avec = [&b"!Type:Cat\nNLoisirs\nDCinema\nE\n^\n"[..], releve!("carte.qif")].concat();
    assert_eq!(voir(&avec).nb, 2);
    let deux = "!Account\nNCourant\nTBank\n^\n!Type:Bank\nD12/11/2026\nT-1,00\n^\n!Account\nNLivret\nTBank\n^\n!Type:Bank\nD12/11/2026\nT1,00\n^\n";
    assert!(refus(deux.as_bytes()).starts_with("Ce fichier réunit plusieurs comptes."));
}

// ---------- ce que chaque banque écrit à sa façon ----------

#[test]
fn encodages() {
    let csv = "Date;Libellé;Montant\n12/11/2026;CAFÉ DE LA MARÉE;-4,20\n";
    let latin = encoding_rs::WINDOWS_1252.encode(csv).0.into_owned();
    let utf16: Vec<u8> = "\u{feff}".chars().chain(csv.chars()).flat_map(|c| (c as u16).to_le_bytes()).collect();
    for octets in [csv.as_bytes().to_vec(), format!("\u{feff}{csv}").into_bytes(), latin, utf16] {
        assert_eq!(lignes(&voir(&octets)), ["2026-11-12 -4.20 CAFÉ DE LA MARÉE"]);
    }
    // « € » et « ’ » de Windows ne sont pas pris pour de l'ISO-8859-15
    let windows = encoding_rs::WINDOWS_1252.encode("Date;Libellé;Montant\n12/11/2026;L’ÉPICERIE ¼;-4,20 €\n").0.into_owned();
    assert_eq!(lignes(&voir(&windows)), ["2026-11-12 -4.20 L’ÉPICERIE ¼"]);
}

#[test]
fn separateurs_et_guillemets() {
    assert_eq!(operations("Date,Description,Amount\n2026-11-12,\"CAFE, BAR; TABAC\",\"-1,234.50\"\n"), ["2026-11-12 -1234.50 CAFE, BAR; TABAC"]);
    assert_eq!(operations("Date\tLibellé\tMontant\r\n12/11/2026\tCAFE; BAR\t-4,20\r\n"), ["2026-11-12 -4.20 CAFE; BAR"]);
    assert_eq!(operations("\"Date\";\"Libellé\";\"Montant\"\n\"12/11/2026\";\"LE \"\"PETIT\"\" COIN\";\"-4,20\"\n"), ["2026-11-12 -4.20 LE \"PETIT\" COIN"]);
    // un guillemet jamais refermé n'avale pas la suite du fichier
    let ouvert = "Date;Libellé;Montant\n12/11/2026;\"LE PETIT COIN;-4,20\n13/11/2026;LIBRAIRIE;-10,00\n14/11/2026;MARCHE;-7,00\n";
    assert_eq!(operations(ouvert), ["2026-11-12 -4.20 \"LE PETIT COIN", "2026-11-13 -10.00 LIBRAIRIE", "2026-11-14 -7.00 MARCHE"]);
    // l'indication d'Excel, des lignes vides, une ligne de séparateurs
    assert_eq!(operations("sep=;\n\nDate;Libellé;Montant\n;;\n12/11/2026;CAFE;-4,20\n\n;;\n"), ["2026-11-12 -4.20 CAFE"]);
}

#[test]
fn dates() {
    for date in ["12/11/2026", "12/11/26", "12-11-2026", "12.11.2026", "2026-11-12", "20261112", "2026-11-12 09:30:00", "2026-11-12T09:30:00Z", "12/11/2026 09:30"] {
        assert_eq!(operations(&format!("Date;Libellé;Montant\n{date};CAFE;-4,20\n")), ["2026-11-12 -4.20 CAFE"], "{date}");
    }
    // mois devant : seulement si une date du fichier le prouve
    let anglais = "Date,Description,Amount\n11/12/2026,CAFE,-4.20\n11/25/2026,LIBRAIRIE,-10.00\n";
    assert_eq!(operations(anglais), ["2026-11-12 -4.20 CAFE", "2026-11-25 -10.00 LIBRAIRIE"]);
    // une date impossible n'est pas remplacée par une autre
    let a = voir(b"Date;Libelle;Montant\n31/11/2026;CAFE;-4,20\n12/11/2026;PAIN;-1,20\n");
    assert_eq!((lignes(&a), a.illisibles), (vec!["2026-11-12 -1.20 PAIN".to_string()], 1));
}

#[test]
fn montants() {
    let vu = |montant: &str| {
        let a = voir(format!("Date;Libellé;Montant\n12/11/2026;CAFE;{montant}\n").as_bytes());
        a.operations.first().map(|o| (o.montant * 100.0).round() as i64)
    };
    for (texte, cts) in [
        ("1 234,56", 123456),
        ("1\u{a0}234,56", 123456),
        ("1\u{202f}234,56 €", 123456),
        ("1.234,56", 123456),
        ("1,234.56", 123456),
        ("1.234.567,89", 123456789),
        ("1.234", 123400),
        ("-12.5", -1250),
        ("+12,50 €", 1250),
        ("- 12,50", -1250),
        ("−12,50", -1250),
        ("12,50-", -1250),
        ("(12,50)", -1250),
        ("12,50 EUR", 1250),
        ("0,125", 12),
        ("12", 1200),
        ("0,00", 0),
    ] {
        assert_eq!(vu(texte), Some(cts), "{texte}");
    }
    for texte in ["", "abc", "12,50 USD", "1 23,45", "12/11/2026", "FR7600000000000000000000001", "99999999999999"] {
        let a = voir(format!("Date;Libellé;Montant\n12/11/2026;CAFE;{texte}\n12/11/2026;PAIN;-1,00\n").as_bytes());
        assert_eq!((a.nb, a.illisibles), (1, 1), "{texte}");
    }
    // trois décimales : les montants voisins prouvent que le point n'y sépare pas des milliers
    assert_eq!(operations("Date,Description,Amount\n2026-11-12,A,-1.234\n2026-11-12,B,-12.50\n"), ["2026-11-12 -1.23 A", "2026-11-12 -12.50 B"]);
}

#[test]
fn debit_et_credit() {
    // un débit sort toujours, écrit en positif ou en négatif
    let attendues = ["2026-11-12 -4.20 CAFE", "2026-11-11 +100.00 VIR", "2026-11-10 -7.00 PAIN"];
    for debit in ["4,20;", "-4,20;", "4,20;0,00", "-4,20;0,00"] {
        let csv = format!("Date;Libellé;Débit;Crédit\n12/11/2026;CAFE;{debit}\n11/11/2026;VIR;;100,00\n10/11/2026;PAIN;-7,00;\n");
        assert_eq!(operations(&csv), attendues, "{debit}");
    }
    assert_eq!(operations("Date,Description,Debit,Credit,Balance\n2026-11-12,CAFE,4.20,,95.80\n"), ["2026-11-12 -4.20 CAFE"]);
    // une carte n'a parfois que des débits
    assert_eq!(operations("Date;Libellé;Débit\n12/11/2026;CAFE;4,20\n"), ["2026-11-12 -4.20 CAFE"]);
}

#[test]
fn devises_et_etats() {
    let a = voir("Date;Libellé;Montant;Devise\n12/11/2026;CAFE;-4,20;EUR\n12/11/2026;BOOKS;-10,00;GBP\n11/11/2026;PAIN;-1,00;€\n".as_bytes());
    assert_eq!((lignes(&a), a.illisibles), (vec!["2026-11-12 -4.20 CAFE".to_string(), "2026-11-11 -1.00 PAIN".into()], 1));
    assert_eq!(
        refus("Date;Libellé;Montant;Devise\n12/11/2026;CAFE;-4,20;chf\n".as_bytes()),
        "Ce compte est en CHF : Maille ne compte que les euros."
    );
    // ce qui n'a pas eu lieu, ou pas encore, n'est ni une opération ni une ligne illisible
    let etats = ["Terminé", "En attente", "Annulé", "Refusée", "Pending", "Cancelled", "Reverted", "Failed", "Effectué", ""];
    let csv: String = etats.iter().map(|e| format!("12/11/2026;CAFE {e};-4,20;{e}\n")).collect();
    let a = voir(format!("Date;Libellé;Montant;État\n{csv}").as_bytes());
    assert_eq!((lignes(&a), a.illisibles), (vec!["2026-11-12 -4.20 CAFE Terminé".to_string(), "2026-11-12 -4.20 CAFE Effectué".into(), "2026-11-12 -4.20 CAFE".into()], 0));
}

#[test]
fn lignes_de_solde_et_totaux() {
    // une station dont le nom commence par TOTAL reste une dépense ; un total en bas du tableau n'en est pas une
    let csv = "Date;Libellé;Débit;Crédit\n01/11/2026;SOLDE INITIAL;;500,00\n12/11/2026;TOTAL STATION DU PORT;50,00;\n13/11/2026;VIR ACME;;100,00\n15/11/2026;SOLDE AU 15/11/2026;;550,00\n;Total;50,00;100,00\n";
    let a = voir(csv.as_bytes());
    assert_eq!(lignes(&a), ["2026-11-12 -50.00 TOTAL STATION DU PORT", "2026-11-13 +100.00 VIR ACME"]);
    assert_eq!((a.solde, a.solde_au.as_deref(), a.illisibles), (Some(550.0), Some("2026-11-15"), 0));
}

#[test]
fn solde_le_plus_recent() {
    let ligne = |date: &str, solde: &str| format!("{date};CAFE;-1,00;{solde}\n");
    let fichier = |lignes: &[String]| format!("Date;Libellé;Montant;Solde\n{}", lignes.concat());
    // du plus récent au plus ancien, puis l'inverse : à date égale, le sens du fichier départage
    let recentes = [ligne("13/11/2026", "8,00"), ligne("13/11/2026", "9,00"), ligne("12/11/2026", "10,00")];
    let mut anciennes = recentes.clone();
    anciennes.reverse();
    for lignes in [recentes, anciennes] {
        let a = voir(fichier(&lignes).as_bytes());
        assert_eq!((a.solde, a.solde_au.as_deref()), (Some(8.0), Some("2026-11-13")));
    }
    // annoncé sans date avant l'en-tête : il vaut au moins jusqu'à la dernière opération
    let a = voir("Solde;-12,50\n\nDate;Libellé;Montant\n12/11/2026;CAFE;-4,20\n".as_bytes());
    assert_eq!((a.solde, a.solde_au.as_deref()), (Some(-12.5), Some("2026-11-12")));
    let a = voir("Solde débiteur au 14/11/2026 : 12,50 €;;\n\nDate;Libellé;Montant\n12/11/2026;CAFE;-4,20\n".as_bytes());
    assert_eq!((a.solde, a.solde_au.as_deref()), (Some(-12.5), Some("2026-11-14")));
}

#[test]
fn plusieurs_comptes_dans_un_csv() {
    let deux = String::from_utf8_lossy(releve!("boursobank-2026.csv")).replacen("00012345678", "00012345679", 1);
    assert_eq!(refus(deux.as_bytes()), "Ce fichier réunit plusieurs comptes. Sur le site de ta banque, télécharge un fichier par compte.");
}

// ---------- colonnes choisies à la main ----------

/// Un en-tête que Maille ne connaît pas : deux colonnes peuvent être le montant.
const INCONNU: &str = "Quand;Quoi;Combien;Reste au 12/11/2026\n12/11/2026;CAFE DU COIN;-4,20;95,80\n11/11/2026;VIR ACME;100,00;100,00\n";

fn a_la_main() -> Correspondance {
    Correspondance { date: 0, libelle: vec![1], montant: Some(2), ..Default::default() }
}

#[test]
fn fichier_inconnu() {
    let vide = Path::new("/dossier-absent");
    let a = voir(INCONNU.as_bytes());
    assert_eq!((a.nb, a.illisibles, a.correspondance.is_none(), a.banque.is_none()), (0, 0, true, true));
    assert_eq!(a.colonnes, ["Quand", "Quoi", "Combien", "Reste au 12/11/2026"]);
    assert_eq!(a.lignes[0], ["12/11/2026", "CAFE DU COIN", "-4,20", "95,80"]);

    let a = fichiers::apercu(vide, INCONNU.as_bytes(), "x.csv", Some(&a_la_main())).unwrap();
    assert_eq!(lignes(&a), ["2026-11-12 -4.20 CAFE DU COIN", "2026-11-11 +100.00 VIR ACME"]);
    assert_eq!(a.correspondance, Some(a_la_main()));
    // des colonnes hors du fichier, ou sans montant
    for fausses in [Correspondance { montant: Some(9), ..a_la_main() }, Correspondance { montant: None, ..a_la_main() }] {
        let e = fichiers::apercu(vide, INCONNU.as_bytes(), "x.csv", Some(&fausses)).unwrap_err().to_string();
        assert_eq!(e, "Ces colonnes ne sont pas dans ce fichier. Choisis-les à nouveau.");
    }
    // la mauvaise colonne : tout est illisible, rien n'est inventé
    let a = fichiers::apercu(vide, INCONNU.as_bytes(), "x.csv", Some(&Correspondance { montant: Some(1), ..a_la_main() })).unwrap();
    assert_eq!((a.nb, a.illisibles), (0, 2));
}

#[test]
fn contenu_sans_nom_connu() {
    // une seule colonne peut être le montant et elle a des sorties : pas besoin de demander
    let a = voir("Quand;Quoi;Combien\n12/11/2026;CAFE DU COIN;-4,20\n11/11/2026;VIR ACME;100,00\n".as_bytes());
    assert_eq!(lignes(&a), ["2026-11-12 -4.20 CAFE DU COIN", "2026-11-11 +100.00 VIR ACME"]);
    // que des montants positifs : dépenses ou entrées, c'est à la personne de le dire
    let a = voir("Quand;Quoi;Combien\n12/11/2026;CAFE DU COIN;4,20\n11/11/2026;LIBRAIRIE;10,00\n".as_bytes());
    assert_eq!((a.nb, a.correspondance), (0, None));
    // un nom de libellé inconnu à côté d'une date et d'un montant reconnus : la colonne qui a le plus de texte
    assert_eq!(operations("Date;Code;Texte libre;Montant\n12/11/2026;X1;CAFE DU COIN;4,20\n"), ["2026-11-12 +4.20 CAFE DU COIN"]);
    // un libellé vide laisse sa place au type d'opération
    assert_eq!(operations("Date;Type;Libellé;Montant\n12/11/2026;Virement;;4,20\n"), ["2026-11-12 +4.20 Virement"]);
}

/// Dossier de données neuf, et des imports dedans.
struct Dossier(TempDir);

impl Dossier {
    fn neuf() -> Self {
        Dossier(tempfile::tempdir().unwrap())
    }

    fn racine(&self) -> &Path {
        self.0.path()
    }

    fn essayer(&self, octets: &[u8], cible: &Cible, le: &str) -> anyhow::Result<BilanFichier> {
        fichiers::importer(self.racine(), octets, "releve", None, cible, jour(le))
    }

    /// (ajoutées, déjà là, illisibles)
    fn importer(&self, octets: &[u8], cible: &Cible, le: &str) -> (usize, usize, usize) {
        let b = self.essayer(octets, cible, le).unwrap();
        (b.ajoutees, b.deja_la, b.illisibles)
    }

    fn export(&self, nom: &str) -> String {
        fs::read_to_string(self.racine().join("exports").join(nom)).unwrap()
    }

    /// Lignes d'un export, sans l'en-tête.
    fn lignes(&self, nom: &str) -> Vec<String> {
        self.export(nom).lines().skip(1).map(String::from).collect()
    }

    fn formats(&self) -> Option<String> {
        fs::read_to_string(self.racine().join("formats.json")).ok()
    }

    /// Ce que l'app affiche ensuite.
    fn analyse(&self) -> Analyse {
        resume::analyser(self.racine()).unwrap()
    }
}

fn courant() -> Cible {
    Cible { nom: "Compte courant".into(), type_compte: "CHECKING".into(), banque: "Banque Exemple".into(), ..Default::default() }
}

fn dans(id: &str) -> Cible {
    Cible { compte_id: Some(id.into()), ..Default::default() }
}

fn id_neuf(d: &Dossier, octets: &[u8], cible: &Cible, le: &str) -> String {
    d.essayer(octets, cible, le).unwrap().compte_id
}

#[test]
fn colonnes_retenues_pour_le_releve_suivant() {
    let d = Dossier::neuf();
    let apercu = |octets: &str, colonnes: Option<&Correspondance>| fichiers::apercu(d.racine(), octets.as_bytes(), "x.csv", colonnes).unwrap();
    // regarder n'écrit rien : seul un import réussi retient les colonnes
    assert_eq!(apercu(INCONNU, Some(&a_la_main())).nb, 2);
    assert_eq!((d.formats(), apercu(INCONNU, None).correspondance), (None, None));
    fichiers::importer(d.racine(), INCONNU.as_bytes(), "x.csv", Some(&a_la_main()), &courant(), jour("2026-11-13")).unwrap();

    // le mois suivant, le même en-tête (sa date a changé) : rien à redonner, ni pour voir ni pour importer
    let suivant = "Quand;Quoi;Combien;Reste au 12/12/2026\n12/12/2026;PAIN;-1,20;94,60\n";
    let a = apercu(suivant, None);
    assert_eq!((lignes(&a), a.correspondance), (vec!["2026-12-12 -1.20 PAIN".to_string()], Some(a_la_main())));
    let id = id_neuf(&d, suivant.as_bytes(), &courant(), "2026-12-13");
    assert_eq!(d.analyse().ops.iter().filter(|o| o.compte == id).count(), 3);

    // seulement les noms des colonnes et le séparateur : ni date, ni libellé, ni montant
    let formats: serde_json::Value = serde_json::from_str(&d.formats().unwrap()).unwrap();
    let attendu = serde_json::json!({ "date": 0, "libelle": [1], "montant": 2, "debit": null, "credit": null, "date_operation": null });
    assert_eq!(formats, serde_json::json!({ "QUAND;QUOI;COMBIEN;RESTE AU //": attendu }));

    // un autre en-tête, ou un autre séparateur, n'est pas concerné
    assert_eq!(apercu(&INCONNU.replace("Combien", "Somme"), None).correspondance, None);
    assert_eq!(apercu(&INCONNU.replace(',', ".").replace(';', ","), None).correspondance, None);
}

#[test]
fn colonnes_changees_puis_rendues() {
    // la personne lit autrement un fichier que Maille reconnaît : ses dépenses sont écrites en positif
    let csv = "Date;Libellé;Montant\n12/11/2026;CAFE;4,20\n";
    let d = Dossier::neuf();
    let importer = |colonnes: &Correspondance| fichiers::importer(d.racine(), csv.as_bytes(), "x.csv", Some(colonnes), &courant(), jour("2026-11-13")).unwrap();
    let vu = || fichiers::apercu(d.racine(), csv.as_bytes(), "x.csv", None).unwrap();
    let trouvees = vu().correspondance.unwrap();
    // celles que Maille a trouvées seul ne sont pas retenues : elles suivront ses progrès
    importer(&trouvees);
    assert_eq!(d.formats(), None);

    let depenses = Correspondance { montant: None, debit: Some(2), ..trouvees.clone() };
    importer(&depenses);
    assert_eq!((vu().correspondance, lignes(&vu())), (Some(depenses), vec!["2026-11-12 -4.20 CAFE".to_string()]));
    importer(&trouvees);
    assert_eq!((vu().correspondance, d.formats().as_deref()), (Some(trouvees), Some("{}")));
}

#[test]
fn colonnes_retenues_abimees() {
    // un formats.json illisible, faux ou impossible à écrire n'empêche jamais un import
    let connu = "Date;Libellé;Montant\n12/11/2026;CAFE;-4,20\n";
    for contenu in ["pas du json", "[1, 2]", r#"{ "DATE;LIBELLE;MONTANT": { "date": "zéro" } }"#, r#"{ "DATE;LIBELLE;MONTANT": { "date": 0, "libelle": [1], "montant": 12 } }"#] {
        let d = Dossier::neuf();
        fs::write(d.racine().join("formats.json"), contenu).unwrap();
        assert_eq!(d.importer(connu.as_bytes(), &courant(), "2026-11-13"), (1, 0, 0), "{contenu}");
        fichiers::importer(d.racine(), INCONNU.as_bytes(), "x.csv", Some(&a_la_main()), &courant(), jour("2026-11-13")).unwrap();
        assert_eq!(fichiers::apercu(d.racine(), INCONNU.as_bytes(), "x.csv", None).unwrap().nb, 2, "{contenu}");
    }
    let d = Dossier::neuf();
    fs::create_dir(d.racine().join("formats.json")).unwrap();
    let b = fichiers::importer(d.racine(), INCONNU.as_bytes(), "x.csv", Some(&a_la_main()), &courant(), jour("2026-11-13")).unwrap();
    assert_eq!(b.ajoutees, 2);
}

// ---------- ce qui n'est pas un relevé ----------

#[test]
fn fichiers_refuses() {
    let quoi_prendre = "Sur le site de ta banque, télécharge tes opérations en OFX ou en CSV.";
    let xlsx = [&b"PK\x03\x04\x14\0\x06\0"[..], b"[Content_Types].xml", b"xl/workbook.xml"].concat();
    let ods = [&b"PK\x03\x04\x14\0\0\0"[..], b"mimetypeapplication/vnd.oasis.opendocument.spreadsheet"].concat();
    for (octets, debut) in [
        (&b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1"[..], "C'est un fichier Excel (.xls)."),
        (&xlsx, "C'est un fichier Excel (.xlsx)."),
        (&ods, "C'est un fichier LibreOffice (.ods)."),
        (b"<?xml version=\"1.0\"?><Workbook xmlns=\"urn:schemas-microsoft-com:office:spreadsheet\">", "C'est un fichier Excel (.xml)."),
        (b"\n<html><body><table><tr><td>12/11/2026</td></tr></table></body></html>", "C'est un fichier Excel ou une page web."),
    ] {
        let message = refus(octets);
        assert!(message.starts_with(debut), "{message}");
        assert!(message.contains(quoi_prendre) && message.ends_with("enregistre-le en CSV."), "{message}");
    }
    for (octets, debut) in [
        (&b"%PDF-1.7"[..], "C'est un PDF :"),
        (b"\x89PNG\r\n\x1a\n\0\0", "C'est une image :"),
        (b"\xFF\xD8\xFF\xE0\0\x10JFIF", "C'est une image :"),
        (b"\0\0\0\x18ftypheic", "C'est une image :"),
        (b"\x01\0\x02\0\x03", "Ce fichier n'est pas un relevé."),
        (b"Bonjour,\nvoici mes comptes.\n", "Aucune opération trouvée dans ce fichier."),
    ] {
        let message = refus(octets);
        assert!(message.starts_with(debut) && message.ends_with(quoi_prendre), "{message}");
    }
    assert_eq!(refus(b""), "Ce fichier est vide. Télécharge-le à nouveau.");
    assert!(refus(b"PK\x03\x04releve.csv").starts_with("C'est une archive .zip."));
    // un relevé sans opération n'est pas un fichier inconnu
    for vide in ["Date;Libellé;Montant\n", "!Type:Bank\n", "<OFX><STMTRS><CURDEF>EUR</STMTRS></OFX>"] {
        assert_eq!(refus(vide.as_bytes()), "Ce fichier ne contient aucune opération. Télécharge une période où il y en a.");
    }
}

#[test]
fn fichiers_trop_gros() {
    let trop = "Télécharge une période plus courte.";
    assert_eq!(refus(&vec![b'a'; 20 * 1024 * 1024 + 1]), format!("Ce fichier dépasse 20 Mo. {trop}"));
    let lignes = String::from("Date;Libellé;Montant\n") + &"12/11/2026;A;-1\n".repeat(200_001);
    assert_eq!(refus(lignes.as_bytes()), format!("Ce fichier dépasse 200 000 lignes. {trop}"));
}

// ---------- rangement ----------

#[test]
fn premier_import() {
    let d = Dossier::neuf();
    let cible = Cible { solde: Some(1250.3), solde_au: Some("2026-11-14".into()), ..courant() };
    let b = d.essayer(releve!("boursobank-2026.csv"), &cible, "2026-11-15").unwrap();
    assert_eq!((b.ajoutees, b.deja_la, b.illisibles), (3, 0, 0));
    let id = &b.compte_id;
    assert!(id.len() == 14 && id.starts_with("F-") && id[2..].bytes().all(|o| o.is_ascii_hexdigit()), "{id}");
    assert_eq!(
        d.export("comptes-2026-11-15.csv"),
        format!("\u{feff}compte_id;compte;type_compte;solde;devise;banque;solde_au\r\n{id};Compte courant;CHECKING;1250,30;EUR;Banque Exemple;2026-11-14\r\n")
    );
    let operations = d.lignes("operations-2026-11-15.csv");
    let cafe = "CARTE 13/11/26 BOULANGERIE DU PORT CB*1234";
    assert_eq!(operations[0], format!("{id};Compte courant;CHECKING;2026-11-14;;-4,20;{cafe};{cafe};;;"));
    // le diagnostic ne dit rien des comptes ni des opérations
    let diagnostic = d.export("diagnostic-2026-11-15.txt");
    assert_eq!(
        diagnostic,
        "Diagnostic export Enable Banking du 2026-11-15 (aucun montant, libellé ni numéro de compte)\n\nRelevé importé (CSV) : 3 opérations lues, 3 ajoutées, 0 déjà là, 0 illisibles\n"
    );

    // et l'app le lit
    let p = maille_core::charger(d.racine(), jour("2026-11-15"), "2026-11-15T12:00:00".into()).unwrap();
    let c = &p.comptes[0];
    assert_eq!((c.id.as_str(), c.nom.as_str(), c.banque.as_deref(), c.solde, c.solde_au.as_deref()), (id.as_str(), "Compte courant", Some("Banque Exemple"), Some(1250.3), Some("2026-11-14")));
    let mut cts: Vec<i64> = d.analyse().ops.iter().map(|o| o.cts).collect();
    cts.sort();
    assert_eq!(cts, [-3108, -420, 219516]);
}

#[cfg(unix)]
#[test]
fn lisible_par_toi_seul() {
    use std::os::unix::fs::PermissionsExt;
    let d = Dossier::neuf();
    let racine = d.racine().join("neuf");
    fichiers::importer(&racine, INCONNU.as_bytes(), "x.csv", Some(&a_la_main()), &courant(), jour("2026-11-13")).unwrap();
    let droits = |chemin: &Path| fs::metadata(chemin).unwrap().permissions().mode() & 0o777;
    assert_eq!((droits(&racine), droits(&racine.join("exports")), droits(&racine.join("formats.json"))), (0o700, 0o700, 0o600));
    for f in fs::read_dir(racine.join("exports")).unwrap() {
        assert_eq!(droits(&f.unwrap().path()), 0o600);
    }
}

#[test]
fn rejouer_n_ajoute_rien() {
    for octets in [releve!("boursobank-2026.csv"), releve!("lcl.csv"), releve!("compte.ofx"), releve!("compte.qif"), releve!("revolut-fr.csv")] {
        let d = Dossier::neuf();
        let (n, ..) = d.importer(octets, &courant(), "2026-11-20");
        assert!(n >= 3);
        let avant = d.export("operations-2026-11-20.csv");
        // le même jour, puis plus tard : rien n'est écrit
        assert_eq!(d.importer(octets, &courant(), "2026-11-20").0, 0);
        assert_eq!(d.importer(octets, &courant(), "2026-12-20"), (0, n, 0));
        assert_eq!(d.export("operations-2026-11-20.csv"), avant);
        assert!(!d.racine().join("exports/operations-2026-12-20.csv").exists());
        assert_eq!(d.analyse().ops.len(), n);
    }
}

#[test]
fn periodes_qui_se_chevauchent() {
    let d = Dossier::neuf();
    let novembre = "Date;Libellé;Montant\n28/11/2026;MARCHE;-12,00\n30/11/2026;CAFE;-2,50\n30/11/2026;CAFE;-2,50\n";
    // le second café, identique, est bien un autre achat ; un troisième n'était pas dans le premier relevé
    assert_eq!(d.importer(novembre.as_bytes(), &courant(), "2026-11-30"), (3, 0, 0));
    let decembre = "Date;Libellé;Montant\n30/11/2026;CAFE;-2,50\n30/11/2026;CAFE;-2,50\n30/11/2026;CAFE;-2,50\n01/12/2026;PAIN;-1,20\n";
    assert_eq!(d.importer(decembre.as_bytes(), &courant(), "2026-12-01"), (2, 2, 0));
    // un vieux relevé importé après coup complète le passé
    let octobre = "Date;Libellé;Montant\n12/10/2026;LIBRAIRIE;-23,50\n28/11/2026;MARCHE;-12,00\n";
    assert_eq!(d.importer(octobre.as_bytes(), &courant(), "2026-12-01"), (1, 1, 0));
    let mut cts: Vec<i64> = d.analyse().ops.iter().map(|o| o.cts).collect();
    cts.sort();
    assert_eq!(cts, [-2350, -1200, -250, -250, -250, -120]);
}

/// Un export de banque connectée : un compte courant, une carte à débit différé, un achat de chaque et une opération à venir.
fn connecte(d: &Dossier) {
    let exports = d.racine().join("exports");
    fs::create_dir_all(&exports).unwrap();
    let operations = "\u{feff}compte_id;compte;type_compte;date;date_operation;montant;libelle;libelle_brut;type;categorie;a_venir\r\n\
        FR7600000000000001234567801;COMPTE COURANT;CHECKING;2026-11-12;;-4,20;CAFE DU COIN;CAFE DU COIN 1211;;;\r\n\
        FR7600000000000001234567801;COMPTE COURANT;CHECKING;2026-12-05;;-600,00;LOYER;LOYER;;;oui\r\n\
        EB-carte;Carte;CARD;2026-11-30;2026-11-10;-9,00;LIBRAIRIE;LIBRAIRIE;DEFERRED_CARD;;\r\n";
    let comptes = "\u{feff}compte_id;compte;type_compte;solde;devise;banque;solde_au\r\n\
        FR7600000000000001234567801;COMPTE COURANT;CHECKING;1000,00;EUR;Banque Exemple;2026-11-14\r\n\
        EB-carte;Carte;CARD;;EUR;Banque Exemple;\r\n";
    fs::write(exports.join("operations-2026-11-14.csv"), operations).unwrap();
    fs::write(exports.join("comptes-2026-11-14.csv"), comptes).unwrap();
    let diagnostic = "Diagnostic export Enable Banking du 2026-11-14 (aucun montant, libellé ni numéro de compte)\n\nComptes : 2\n";
    fs::write(exports.join("diagnostic-2026-11-14.txt"), diagnostic).unwrap();
}

const COURANT_CONNECTE: &str = "FR7600000000000001234567801";

#[test]
fn compte_deja_connecte() {
    // le même achat, écrit autrement par la banque et par le fichier, compte une fois
    let d = Dossier::neuf();
    connecte(&d);
    let csv = "Date;Libellé;Montant\n12/11/2026;CARTE 12/11 CAFE DU COIN X1234;-4,20\n13/11/2026;PAIN;-1,20\n";
    assert_eq!(d.importer(csv.as_bytes(), &dans(COURANT_CONNECTE), "2026-11-14"), (1, 1, 0));
    // le fichier du jour est complété : l'autre compte, le solde, ce qui est à venir et le diagnostic restent
    let operations = d.lignes("operations-2026-11-14.csv");
    assert_eq!(operations.len(), 4);
    assert!(operations[3].starts_with(&format!("{COURANT_CONNECTE};COMPTE COURANT;CHECKING;2026-11-13;;-1,20;PAIN;")), "{}", operations[3]);
    assert!(operations.iter().any(|l| l.ends_with("LOYER;LOYER;;;oui")));
    assert_eq!(d.lignes("comptes-2026-11-14.csv").len(), 2);
    assert!(d.lignes("comptes-2026-11-14.csv")[0].contains(";1000,00;EUR;Banque Exemple;2026-11-14"));
    let diagnostic = d.export("diagnostic-2026-11-14.txt");
    assert!(diagnostic.contains("\nComptes : 2\nRelevé importé (CSV) : 2 opérations lues, 1 ajoutées, 1 déjà là"), "{diagnostic}");
    assert_eq!(d.analyse().a_venir.len(), 1);
}

#[test]
fn compte_reconnu_a_son_numero() {
    let d = Dossier::neuf();
    connecte(&d);
    // le numéro du relevé est dans l'IBAN du compte connecté : un « nouveau » compte serait le même en double
    let numero = releve!("compte.ofx");
    assert_eq!(id_neuf(&d, numero, &courant(), "2026-11-14"), COURANT_CONNECTE);
    // sans numéro, rien ne le dit
    assert!(id_neuf(&d, releve!("compte.qif"), &courant(), "2026-11-14").starts_with("F-"));

    // un fichier d'un compte connu, rangé dans un autre : refusé avant d'écrire
    let livret = Cible { nom: "Livret".into(), type_compte: "SAVINGS".into(), ..courant() };
    let livret = id_neuf(&d, releve!("cic.csv"), &livret, "2026-11-14");
    let avant = d.export("operations-2026-11-14.csv");
    let e = d.essayer(numero, &dans(&livret), "2026-11-14").unwrap_err().to_string();
    assert_eq!(e, "Ce fichier porte le numéro d'un autre compte, « Compte courant ». Choisis celui-là, ou un autre fichier.");
    assert_eq!(d.export("operations-2026-11-14.csv"), avant);
    // un compte retiré entre-temps
    assert_eq!(d.essayer(numero, &dans("F-parti"), "2026-11-14").unwrap_err().to_string(), "Ce compte n'existe plus. Choisis-en un autre.");
}

#[test]
fn identifiants_des_comptes_neufs() {
    let d = Dossier::neuf();
    let le = "2026-11-20";
    // le numéro lu dans l'OFX, sinon une empreinte du nom et de la banque : la même d'un import à l'autre
    assert_eq!(id_neuf(&d, releve!("compte.ofx"), &courant(), le), "00012345678");
    let qif = id_neuf(&d, releve!("compte.qif"), &courant(), le);
    assert_eq!(id_neuf(&d, releve!("cic.csv"), &Cible { nom: " compte  COURANT ".into(), ..courant() }, le), qif);
    assert_ne!(id_neuf(&d, releve!("cic.csv"), &Cible { banque: "Autre Banque".into(), ..courant() }, le), qif);
    assert_ne!(id_neuf(&d, releve!("cic.csv"), &Cible { nom: "Compte joint".into(), ..courant() }, le), qif);
    // jamais le numéro d'une carte, ni entier ni masqué
    let carte = Cible { nom: "Carte".into(), type_compte: "CARD".into(), ..courant() };
    let carte = id_neuf(&d, releve!("carte.ofx"), &carte, le);
    assert!(carte.starts_with("F-") && !carte.contains("1234"), "{carte}");
    assert_eq!(d.essayer(releve!("cic.csv"), &Cible { type_compte: "MARKET".into(), ..courant() }, le).unwrap_err().to_string(), "Type de compte inconnu : MARKET.");
}

#[test]
fn soldes() {
    let d = Dossier::neuf();
    let csv = |jour: &str| format!("Date;Libellé;Montant\n{jour}/11/2026;CAFE {jour};-1,00\n");
    let avec = |solde: f64, au: Option<&str>| Cible { solde: Some(solde), solde_au: au.map(String::from), ..courant() };
    let solde = |le: &str| d.lignes(&format!("comptes-{le}.csv"))[0].split(';').map(String::from).collect::<Vec<_>>();
    // sans solde donné, il reste inconnu
    d.importer(csv("10").as_bytes(), &courant(), "2026-11-12");
    assert_eq!((solde("2026-11-12")[3].as_str(), solde("2026-11-12")[6].as_str()), ("", ""));
    // sans date : d'aujourd'hui ; un solde d'avance ne vaut pas plus
    d.importer(csv("11").as_bytes(), &avec(-12.345, None), "2026-11-12");
    assert_eq!((solde("2026-11-12")[3].as_str(), solde("2026-11-12")[6].as_str()), ("-12,34", "2026-11-12"));
    // un relevé plus ancien ne remplace pas un solde plus récent
    d.importer(csv("09").as_bytes(), &avec(50.0, Some("2026-11-09")), "2026-11-13");
    assert_eq!((solde("2026-11-13")[3].as_str(), solde("2026-11-13")[6].as_str()), ("-12,34", "2026-11-12"));
    // le solde seul a changé : l'export est écrit, sans opération nouvelle
    assert_eq!(d.importer(csv("09").as_bytes(), &avec(75.0, Some("2027-01-01")), "2026-11-14"), (0, 1, 0));
    assert_eq!((solde("2026-11-14")[3].as_str(), solde("2026-11-14")[6].as_str()), ("75,00", "2026-11-14"));
    assert_eq!(d.essayer(csv("09").as_bytes(), &avec(f64::NAN, None), "2026-11-14").unwrap_err().to_string(), "Ce solde n'est pas un montant.");
}

#[test]
fn carte_a_debit_differe() {
    // les achats sont comptés au jour de l'achat, et datés de leur prélèvement : arrêté le 20, débit en fin de mois
    let d = Dossier::neuf();
    let carte = Cible { nom: "Carte".into(), type_compte: "CARD".into(), ..courant() };
    let id = id_neuf(&d, releve!("carte.ofx"), &carte, "2026-11-22");
    let lignes = d.lignes("operations-2026-11-22.csv");
    let livres = "LIBRAIRIE DES QUAIS";
    assert_eq!(lignes[0], format!("{id};Carte;CARD;2026-11-30;2026-11-12;-12,50;{livres};{livres};DEFERRED_CARD;;"));
    assert!(lignes[1].starts_with(&format!("{id};Carte;CARD;2026-12-31;2026-11-21;-8,00;")), "{}", lignes[1]);
    assert_eq!(d.importer(releve!("carte.ofx"), &carte, "2026-11-23"), (0, 2, 0));
    let achat = d.analyse().ops.into_iter().find(|o| o.cts == -1250).unwrap();
    assert_eq!((achat.depense, achat.date, achat.moyen), (jour("2026-11-12"), jour("2026-11-30"), "carte"));

    // le relevé donne lui-même le prélèvement : il est gardé
    let d = Dossier::neuf();
    let csv = "Date opération;Date valeur;Libellé;Montant\n03/11/2026;04/12/2026;LIBRAIRIE;-9,00\n01/12/2026;04/12/2026;CAFE;-2,50\n";
    let id = id_neuf(&d, csv.as_bytes(), &carte, "2026-12-02");
    let lignes = d.lignes("operations-2026-12-02.csv");
    assert!(lignes[0].starts_with(&format!("{id};Carte;CARD;2026-12-04;2026-11-03;-9,00;")), "{}", lignes[0]);
    assert!(lignes[1].starts_with(&format!("{id};Carte;CARD;2026-12-04;2026-12-01;-2,50;")), "{}", lignes[1]);
}

#[test]
fn carte_d_une_banque_connectee() {
    // l'achat déjà donné par la banque n'est pas compté deux fois
    let d = Dossier::neuf();
    connecte(&d);
    let csv = "Date;Libellé;Montant\n10/11/2026;CB LIBRAIRIE DES QUAIS;-9,00\n11/11/2026;CAFE;-2,50\n";
    assert_eq!(d.importer(csv.as_bytes(), &dans("EB-carte"), "2026-11-15"), (1, 1, 0));
    assert_eq!(d.analyse().ops.iter().filter(|o| o.compte == "EB-carte").count(), 2);
}

#[test]
fn operations_a_venir() {
    // datées d'après aujourd'hui : annoncées, pas encore comptées
    let d = Dossier::neuf();
    let csv = b"Date;Libelle;Montant\n12/11/2026;PAIN;-1,20\n05/12/2026;LOYER;-600,00\n";
    assert_eq!(d.importer(csv, &courant(), "2026-11-14"), (2, 0, 0));
    assert!(d.lignes("operations-2026-11-14.csv")[1].ends_with(";LOYER;LOYER;;;oui"));
    let a = d.analyse();
    assert_eq!((a.ops.len(), a.a_venir.len()), (1, 1));
    assert_eq!(d.importer(csv, &courant(), "2026-11-15"), (0, 2, 0));
    // le jour venu, le loyer passe pour de bon, une seule fois
    assert_eq!(d.importer(csv, &courant(), "2026-12-06"), (1, 1, 0));
    let a = d.analyse();
    assert_eq!((a.ops.len(), a.a_venir.len()), (2, 0));
}

#[test]
fn rien_a_importer() {
    let d = Dossier::neuf();
    let e = fichiers::importer(d.racine(), INCONNU.as_bytes(), "x.csv", None, &courant(), jour("2026-11-13")).unwrap_err().to_string();
    assert_eq!(e, "Aucune opération n'a pu être lue. Choisis à quoi servent les colonnes, ou télécharge ce relevé en OFX.");
    assert!(!d.racine().join("exports").exists());
}
