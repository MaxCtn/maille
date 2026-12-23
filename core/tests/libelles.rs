//! Libellés de toutes les banques : moyen de paiement, nom du commerçant, catégorie et date d'achat attendus.
//! Tout est inventé : les formats suivent des exemples publiés, les noms, montants et numéros non.
//! `cargo test -p maille_core --test libelles -- --nocapture` affiche le taux trouvé et chaque écart.

use chrono::NaiveDate;
use maille_core::calcul::Op;
use maille_core::libelle::{merchant, moyen, norm, purchase_date};
use maille_core::regles::{CATEGORIES_ENTETE, Regle, categorize, charger_regles};
use std::time::Instant;

/// Libellé tel que la banque l'écrit, sens, moyen, commerçant, catégorie.
type Ligne = (&'static str, i64, &'static str, &'static str, &'static str);
/// Sortie et entrée, en centimes.
const S: i64 = -1000;
const E: i64 = 1000;

const BNP_HELLO: &[Ligne] = &[
    ("FACTURE CARTE DU 041226 CARREFOUR CITY PARIS CARTE 4974XXXXXXXX1234", S, "carte", "CARREFOUR CITY PARIS", "Courses"),
    ("FACTURE CARTE DU 051226 UBER *EATS PARIS CARTE 4974XXXXXXXX1234 NLD 23,40EUR", S, "carte", "UBER EATS PARIS", "Restaurants et sorties"),
    ("FACTURE CARTE DU 281126 PAYPAL *PAIEMEN LU LUXEMBOURG CARTE 4974XXXXXXXX1234", S, "carte", "PAYPAL", "Achats en ligne (PayPal)"),
    ("FACTURE CARTE DU 021226 OPENAI *CHATGPT CARTE 4974XXXXXXXX1234 USA 24,00USD+COMMISSION : 0,89", S, "carte", "OPENAI CHATGPT", "Abonnements"),
    ("PRLV SEPA EDF CLIENTS PARTICULIERS ECH/051226 ID EMETTEUR/FR00ZZZ123456 MDT/MM1234567 REF/Z0123 LIB/FACTURE", S, "prelevement", "EDF CLIENTS PARTICULIERS", "Logement et énergie"),
    ("PRLV EUROPEEN SEPA SFR ECH/101226 ID EMETTEUR/FR00ZZZ123456 MDT/0001234 REF/987 LIB/FACTURE MOBILE", S, "prelevement", "SFR", "Télécom et internet"),
    ("VIR SEPA RECU /DE ACME CONSEIL /MOTIF SALAIRE DECEMBRE /REF NOTPROVIDED", E, "virement", "ACME CONSEIL", "Salaire"),
    ("VIR SEPA INST RECU /DE M DUPONT JEAN /REF NOTPROVIDED /MOTIF ANNIVERSAIRE", E, "virement", "DUPONT JEAN", "Virements reçus"),
    ("VIR SEPA EMIS /MOTIF LOYER DECEMBRE /BEN AGENCE DU PARC /REFDO NOTPROVIDED", S, "virement", "AGENCE DU PARC", "Logement et énergie"),
    ("VIR CPTE A CPTE EMIS /MOTIF VIREMENT VERS LIVRET A /BEN DUPONT JEAN /REFDO /REFBEN", S, "virement", "DUPONT JEAN", "Épargne et placements"),
    ("VIREMENT FAVEUR TIERS VR.PERMANENT VIREMENT DE MME DUPONT CLAIRE OU M DUPONT", E, "virement", "DUPONT CLAIRE", "Virements reçus"),
    ("RETRAIT DAB 04/12/26 18H12 PARIS 4974XXXXXXXX1234", S, "retrait", "PARIS", "Retraits d'espèces"),
    ("REMBOURST CB DU 021226 ZARA PARIS CARTE 4974XXXXXXXX1234", E, "carte", "ZARA PARIS", "Autres entrées"),
    ("FRAIS TENUE DE COMPTE", S, "frais", "FRAIS TENUE DE COMPTE", "Banque et frais"),
    ("COMMISSIONS PERCUES COTISATION DU 010126 AU 311226 CARTE NO 4974000000001234", S, "frais", "COMMISSIONS PERCUES COTISATION", "Banque et frais"),
];

const SOCIETE_GENERALE: &[Ligne] = &[
    ("CARTE X1234 04/12 MONOPRIX PARIS", S, "carte", "MONOPRIX PARIS", "Courses"),
    ("CARTE X1234 03/12 AMAZON EU SARL COMMERCE ELECTRONIQUE", S, "carte", "AMAZON", "Shopping"),
    ("CARTE X1234 02/12 SumUp *Creperie du Port", S, "carte", "CREPERIE DU PORT", "Restaurants et sorties"),
    ("CARTE X1234 RETRAIT DAB 04/12 12H34 PARIS BOURSE 00912345", S, "retrait", "PARIS BOURSE", "Retraits d'espèces"),
    ("CARTE X1234 REMBT 02/12 A 10H05 DECATHLON PARIS", E, "carte", "DECATHLON PARIS", "Autres entrées"),
    ("PRELEVEMENT EUROPEEN 1234567890 DE: ENGIE ID: FR00ZZZ123456 MOTIF: 123456 ENGIE REF: 9876 MANDAT 00S012345", S, "prelevement", "ENGIE", "Logement et énergie"),
    ("PRELEVEMENT EUROPEEN 2345678901 DE: NETFLIX INTERNATIONAL B.V. ID: NL00ZZZ123456 MOTIF: NETFLIX REF: 1234", S, "prelevement", "NETFLIX INTERNATIONAL", "Abonnements"),
    ("VIR RECU 1234567890S DE: CAF DE PARIS MOTIF: PRESTATIONS REF: XPX1234", E, "virement", "CAF DE PARIS", "Aides"),
    ("000001 VIR EUROPEEN EMIS LOGITEL POUR: DUPONT JEAN REF: 1234567890 MOTIF: CADEAU CHEZ: AGENCE", S, "virement", "DUPONT JEAN", "Virements envoyés"),
    ("VIR INST RE 123456789012 DE: MARTIN LUCAS DATE: 04/12/2026 10:22 REF: ABCD", E, "virement", "MARTIN LUCAS", "Virements reçus"),
    ("VIR INSTANTANE EMIS LOGITEL POUR: MARTIN LUCAS 04 12 SG 01234 CPTE 0005 DATE: 04/12/2026 12:30 REF: 123", S, "virement", "MARTIN LUCAS", "Virements envoyés"),
    ("COTISATION MENSUELLE SOBRIO", S, "frais", "COTISATION MENSUELLE SOBRIO", "Banque et frais"),
    ("DEBIT MENSUEL CARTE X1234", S, "releve_carte", "RELEVE CARTE", "Carte (détail indisponible)"),
];

const BOURSOBANK: &[Ligne] = &[
    ("CARTE 04/12/26 CARREFOUR CITY CB*1234", S, "carte", "CARREFOUR CITY", "Courses"),
    ("CARTE 28/11/26 SUMUP *CAFE DES AMIS CB*1234", S, "carte", "CAFE DES AMIS", "Restaurants et sorties"),
    ("110,04 GBP / 1 euro = 0,860763454 CARTE 13/11/26 STARBUCKS COFFEE CB*1234", S, "carte", "STARBUCKS COFFEE", "Restaurants et sorties"),
    ("CARTE 01/12/26 AMZN Mktp FR*AB1CD2EF3 CB*1234", S, "carte", "AMAZON", "Shopping"),
    ("CARTE 30/11/26 H & M 0123 CB*1234", S, "carte", "H&M", "Shopping"),
    ("RETRAIT DAB 30/11/26 PARIS CB*1234", S, "retrait", "PARIS", "Retraits d'espèces"),
    ("AVOIR 02/12/26 ZALANDO CB*1234", E, "carte", "ZALANDO", "Autres entrées"),
    ("VIR INST Dupont Jean", S, "virement", "DUPONT JEAN", "Virements envoyés"),
    ("VIR SEPA TRADE REPUBLIC BANK", S, "virement", "TRADE REPUBLIC BANK", "Épargne et placements"),
    ("PRLV SEPA FREE TELECOM", S, "prelevement", "FREE TELECOM", "Télécom et internet"),
    ("PRLV SEPA ACHEEL", S, "prelevement", "ACHEEL", "Assurances"),
    ("*COTISATION TRIMESTRIELLE", S, "frais", "COTISATION TRIMESTRIELLE", "Banque et frais"),
    ("RELEVE DIFFERE CARTE 4810********1234", S, "releve_carte", "RELEVE CARTE", "Carte (détail indisponible)"),
    ("CHQ. 1234567", S, "cheque", "CHQ", "Chèques émis"),
    ("ECH PRET:1234567", S, "pret", "PRET", "À classer"),
];

const CREDIT_AGRICOLE: &[Ligne] = &[
    ("PAIEMENT PAR CARTE X1234 AUCHAN PARIS 04/12", S, "carte", "AUCHAN PARIS", "Courses"),
    ("PAIEMENT PAR CARTE X1234 SNCF INTERNET PARIS 03/12", S, "carte", "SNCF INTERNET PARIS", "Transports"),
    ("X1234 BOULANGERIE DU MARCHE VILLE 02/12", S, "carte", "BOULANGERIE DU MARCHE", "Courses"),
    ("AVOIR CARTE X1234 KIABI PARIS 01/12", E, "carte", "KIABI PARIS", "Autres entrées"),
    ("PRELEVEMENT ORANGE SA - ORANGE - 1234567890", S, "prelevement", "ORANGE SA", "Télécom et internet"),
    ("PRELEVEMENT BASIC FIT FRANCE - BASIC FIT - ABONNEMENT 12/2026", S, "prelevement", "BASIC FIT FRANCE", "Sport"),
    ("PRELEVEMENT CARTE DEPENSES CARTE X1234 AU 30/11/26", S, "releve_carte", "RELEVE CARTE", "Carte (détail indisponible)"),
    ("VIREMENT EMIS WEB DUPONT JEAN REMBOURSEMENT", S, "virement", "DUPONT JEAN REMBOURSEMENT", "Virements envoyés"),
    ("VIREMENT EMIS VIR INST VERS MARTIN LUCAS - CADEAU COMMUN", S, "virement", "MARTIN LUCAS", "Virements envoyés"),
    ("VIREMENT EN VOTRE FAVEUR DE FRANCE TRAVAIL - ALLOCATION 11/2026", E, "virement", "FRANCE TRAVAIL", "Aides"),
    ("VIREMENT EN VOTRE FAVEUR VIR INST DE MARTIN LUCAS - RESTO", E, "virement", "MARTIN LUCAS", "Virements reçus"),
    ("VIREMENT EN VOTRE FAVEUR VIR INST WERO DE MARTIN LUCAS - PIZZA", E, "virement", "WERO MARTIN LUCAS", "Virements reçus"),
    ("RETRAIT AU DISTRIBUTEUR X1234 PARIS 04/12 10H30", S, "retrait", "PARIS", "Retraits d'espèces"),
    ("REMBOURSEMENT DE PRET 12345678901 ECHEANCE 05/12/26", S, "pret", "REMBOURSEMENT DE PRET", "À classer"),
    ("COTISATION OFFRE ESSENTIEL", S, "frais", "COTISATION OFFRE ESSENTIEL", "Banque et frais"),
    ("REMISE DE CHEQUE 1234567", E, "cheque", "REMISE DE CHEQUE", "Chèques et dépôts"),
];

const LCL: &[Ligne] = &[
    ("CB  LIDL 1234 PARIS   04/12/26", S, "carte", "LIDL PARIS", "Courses"),
    ("CB  SEPHORA PARIS   28/11/26", S, "carte", "SEPHORA PARIS", "Shopping"),
    ("CB  DOTT PARIS   28/11/26", S, "carte", "DOTT PARIS", "Transports"),
    ("CB RETRAIT DU 04/12 PARIS", S, "retrait", "PARIS", "Retraits d'espèces"),
    ("PRLV SEPA MACIF", S, "prelevement", "MACIF", "Assurances"),
    ("VIREMENT SEPA RECU /FRM ACME CONSEIL SALAIRE", E, "virement", "ACME CONSEIL SALAIRE", "Salaire"),
    ("VIR.PERMANENT DUPONT CLAIRE", S, "virement", "DUPONT CLAIRE", "Virements envoyés"),
    ("RELEVE CB AU 30/11/26", S, "releve_carte", "RELEVE CARTE", "Carte (détail indisponible)"),
    ("ABON LCL ACCESS", S, "frais", "ABON LCL ACCESS", "Banque et frais"),
];

const CAISSE_EPARGNE: &[Ligne] = &[
    ("CB FRANPRIX 5063 FACT 041226", S, "carte", "FRANPRIX", "Courses"),
    ("CB DELIVEROO FACT 031226", S, "carte", "DELIVEROO", "Restaurants et sorties"),
    ("*CB TOTAL ACCESS VILLE 021226", S, "carte", "TOTAL ACCESS VILLE", "Carburant"),
    ("RETRAIT DAB PARIS 041226 12H34", S, "retrait", "PARIS", "Retraits d'espèces"),
    ("PRLV MGEN", S, "prelevement", "MGEN", "Santé"),
    ("VIREMENT CPAM DE PARIS", E, "virement", "CPAM DE PARIS", "Santé"),
    ("* COTISATION FORMULE", S, "frais", "COTISATION FORMULE", "Banque et frais"),
    ("CB ****1234 TOT DIF NOVEMBRE", S, "releve_carte", "RELEVE CARTE", "Carte (détail indisponible)"),
];

const BANQUE_POPULAIRE: &[Ligne] = &[
    ("041226 CB****1234 INTERMARCHE 75PARIS", S, "carte", "INTERMARCHE", "Courses"),
    ("021226 CB****1234 PHARMACIE CENTRALE 75PARIS", S, "carte", "PHARMACIE CENTRALE", "Santé"),
    ("RET DAB PARIS RETRAIT DU 041226 CARTE 1234", S, "retrait", "PARIS", "Retraits d'espèces"),
    ("VIR.PERIODIQUE SCI DU PARC LOYER", S, "virement", "SCI DU PARC", "Logement et énergie"),
    ("PRLV SEPA GMF ASSURANCES", S, "prelevement", "GMF ASSURANCES", "Assurances"),
];

const BANQUE_POSTALE: &[Ligne] = &[
    ("ACHAT CB CARREFOUR MARKET 04.12.26 EUR 23,40 CARTE NO 123", S, "carte", "CARREFOUR MARKET", "Courses"),
    ("ACHAT CB RATP PARIS 03.12.26", S, "carte", "RATP PARIS", "Transports"),
    ("PRELEVEMENT DE BOUYGUES TELECOM REF : 1234567", S, "prelevement", "BOUYGUES TELECOM", "Télécom et internet"),
    ("VIREMENT INSTANTANE A DUPONT JEAN", S, "virement", "DUPONT JEAN", "Virements envoyés"),
    ("VIREMENT DE CAF DE PARIS", E, "virement", "CAF DE PARIS", "Aides"),
    ("VIREMENT PERMANENT POUR LIVRET A", S, "virement", "LIVRET", "Épargne et placements"),
    ("RETRAIT DAB 04/12/26 12H34 PARIS", S, "retrait", "PARIS", "Retraits d'espèces"),
    ("CREDIT CARTE BANCAIRE FNAC PARIS 01.12.26", E, "carte", "FNAC PARIS", "Autres entrées"),
    ("DEBIT CARTE BANCAIRE DIFFERE", S, "releve_carte", "RELEVE CARTE", "Carte (détail indisponible)"),
    ("CHEQUE N° 1234567", S, "cheque", "CHEQUE", "Chèques émis"),
    ("VERSEMENT DAB 04/12/26", E, "depot", "VERSEMENT DAB", "Chèques et dépôts"),
    ("TELEREGLEMENT DE IMPOT TAXE FONCIERE", S, "prelevement", "IMPOT TAXE FONCIERE", "Impôts et administration"),
];

const CREDIT_MUTUEL_CIC: &[Ligne] = &[
    ("PAIEMENT CB 0412 PARIS CARREFOUR CITY CARTE 12345678", S, "carte", "PARIS CARREFOUR CITY", "Courses"),
    ("PAIEMENT PSC 0312 PARIS", S, "carte", "PARIS", "Carte (détail indisponible)"),
    ("PAIEMENT PSC 0312 PARIS CARTE 12345678", S, "carte", "PARIS", "Carte (détail indisponible)"),
    ("PAIEMENT CB 0212 PARIS ZEPHYR BOUTIQUE CARTE 12345678", S, "carte", "PARIS ZEPHYR BOUTIQUE", "À classer"),
    ("PAIEMENT CB 0212 PARIS NETFLIX.COM PAYWEB12345678", S, "carte", "PARIS NETFLIX COM", "Abonnements"),
    ("REGROUPEMENT 3 PAIEMENTS 0412 PARIS CARTE 12345678", S, "carte", "PARIS", "Carte (détail indisponible)"),
    ("PRLV SEPA FREE MOBILE", S, "prelevement", "FREE MOBILE", "Télécom et internet"),
    ("VIR INST M DUPONT JEAN", S, "virement", "DUPONT JEAN", "Virements envoyés"),
    ("RETRAIT DAB 0412 PARIS CARTE 12345678", S, "retrait", "PARIS", "Retraits d'espèces"),
    ("F COTIS EUROCOMPTE", S, "frais", "COTIS EUROCOMPTE", "Banque et frais"),
    ("RELEVE CARTE NOV 2026", S, "releve_carte", "RELEVE CARTE", "Carte (détail indisponible)"),
    ("CB NOV. 2026", S, "releve_carte", "RELEVE CARTE", "Carte (détail indisponible)"),
    ("CB JUILL. 2026", S, "releve_carte", "RELEVE CARTE", "Carte (détail indisponible)"),
];

/// Fortuneo, Monabanq, ING, BRED, AXA Banque, Crédit du Nord.
const AUTRES_BANQUES: &[Ligne] = &[
    ("CARTE 04/12 BIOCOOP PARIS", S, "carte", "BIOCOOP PARIS", "Courses"),
    ("CARTE DU 03/12 DOCTOLIB 8,00 EUR", S, "carte", "DOCTOLIB", "Santé"),
    ("PRLV YOMONI SCOR/1234", S, "prelevement", "YOMONI", "Épargne et placements"),
    ("VIR RECU TIERS /FRM MARTIN LUCAS", E, "virement", "MARTIN LUCAS", "Virements reçus"),
    ("ANN CARTE 01/12 FNAC PARIS", E, "carte", "FNAC PARIS", "Autres entrées"),
    ("PAIEMENT CB 0412 PARIS LEROY MERLIN CARTE 12345678", S, "carte", "PARIS LEROY MERLIN", "Shopping"),
    ("PAIEMENT PAR CARTE 04/12/2026 LEROY MERLIN PARIS", S, "carte", "LEROY MERLIN PARIS", "Shopping"),
    ("VIREMENT SEPA EMIS VERS DUPONT JEAN", S, "virement", "DUPONT JEAN", "Virements envoyés"),
    ("PRELEVEMENT SEPA EN FAVEUR DE DEEZER", S, "prelevement", "DEEZER", "Abonnements"),
    ("NATURALIA PARIS CARTE 1234567 CB.XXXXX123 LE 04/12/26", S, "carte", "NATURALIA PARIS", "Courses"),
    ("PRELEV SEPA VEOLIA EAU", S, "prelevement", "VEOLIA EAU", "Logement et énergie"),
    ("CB ETRANGER 04/12 BOOKING.COM", S, "carte", "BOOKING COM", "Voyages"),
    ("CB PICARD SURGELES LE 04.12", S, "carte", "PICARD SURGELES", "Courses"),
];

/// Revolut, N26, Wise, Qonto : le nom seul, parfois une phrase en anglais.
const NEOBANQUES: &[Ligne] = &[
    ("To Martin Lucas", S, "virement", "MARTIN LUCAS", "Virements envoyés"),
    ("Payment from Dupont Jean", E, "virement", "DUPONT JEAN", "Virements reçus"),
    ("Carrefour", S, "autre", "CARREFOUR", "Courses"),
    ("Uber Eats", S, "autre", "UBER EATS", "Restaurants et sorties"),
    ("Uber", S, "autre", "UBER", "Transports"),
    ("Boulangerie Dupont", S, "autre", "BOULANGERIE DUPONT", "Courses"),
    ("Total", S, "autre", "TOTAL", "Carburant"),
    ("Action", S, "autre", "ACTION", "Shopping"),
    ("EDF", S, "autre", "EDF", "Logement et énergie"),
    ("Cash at Paris", S, "retrait", "PARIS", "Retraits d'espèces"),
    ("Premium plan fee", S, "frais", "PREMIUM PLAN FEE", "Banque et frais"),
    ("Martin Lucas Loyer decembre", S, "autre", "MARTIN LUCAS LOYER", "Logement et énergie"),
    ("SNCF Connect", S, "autre", "SNCF CONNECT", "Transports"),
    ("Card transaction of 6.80 GBP issued by Starbucks Paris", S, "carte", "STARBUCKS PARIS", "Restaurants et sorties"),
    ("Sent money to Dupont Jean", S, "virement", "DUPONT JEAN", "Virements envoyés"),
    ("Received money from Acme Ltd with reference SALARY", E, "virement", "ACME LTD", "Salaire"),
    ("Wise Charges for: CARD-123456", S, "frais", "WISE CHARGES FOR", "Banque et frais"),
    ("Google Workspace", S, "autre", "GOOGLE WORKSPACE", "Abonnements"),
    ("OVH SAS", S, "autre", "OVH SAS", "Abonnements"),
    ("URSSAF", S, "autre", "URSSAF", "Impôts et administration"),
];

/// Enseignes et services courants, dans des formats de banques différentes.
const ENSEIGNES: &[Ligne] = &[
    // courses
    ("CARTE 04/12/26 SUPER U PARIS CB*1234", S, "carte", "SUPER U PARIS", "Courses"),
    ("CB G20 PARIS FACT 041226", S, "carte", "G20 PARIS", "Courses"),
    ("CARTE X1234 04/12 MARIE BLACHERE PARIS", S, "carte", "MARIE BLACHERE PARIS", "Courses"),
    ("CARTE 04/12/26 TOO GOOD TO GO CB*1234", S, "carte", "TOO GOOD TO GO", "Courses"),
    ("ACHAT CB THIRIET PARIS 04.12.26", S, "carte", "THIRIET PARIS", "Courses"),
    ("Delhaize", S, "autre", "DELHAIZE", "Courses"),
    ("Migros", S, "autre", "MIGROS", "Courses"),
    // restaurants et sorties
    ("CARTE 04/12/26 MC DONALD S PARIS CB*1234", S, "carte", "MC DONALD PARIS", "Restaurants et sorties"),
    ("FACTURE CARTE DU 041226 PRET A MANGER PARIS CARTE 4974XXXXXXXX1234", S, "carte", "PRET MANGER PARIS", "Restaurants et sorties"),
    ("CB PIZZERIA DU PORT FACT 041226", S, "carte", "PIZZERIA DU PORT", "Restaurants et sorties"),
    ("CARTE 04/12/26 CREPERIE BRETONNE CB*1234", S, "carte", "CREPERIE BRETONNE", "Restaurants et sorties"),
    ("CARTE X1234 04/12 CINEMA PATHE PARIS", S, "carte", "CINEMA PATHE PARIS", "Restaurants et sorties"),
    // transports et carburant
    ("CARTE 04/12/26 TISSEO CB*1234", S, "carte", "TISSEO", "Transports"),
    ("CARTE 04/12/26 ILEVIA CB*1234", S, "carte", "ILEVIA", "Transports"),
    ("PRLV SEPA COMUTITRES", S, "prelevement", "COMUTITRES", "Transports"),
    ("CB TAXI G7 FACT 041226", S, "carte", "TAXI G7", "Transports"),
    ("CARTE 04/12/26 PAYBYPHONE CB*1234", S, "carte", "PAYBYPHONE", "Transports"),
    ("PRLV SEPA ULYS", S, "prelevement", "ULYS", "Transports"),
    ("CARTE X1234 04/12 LUFTHANSA", S, "carte", "LUFTHANSA", "Transports"),
    ("ACHAT CB SPEEDY PARIS 04.12.26", S, "carte", "SPEEDY PARIS", "Transports"),
    ("CARTE 04/12/26 STATION LECLERC CB*1234", S, "carte", "STATION LECLERC", "Carburant"),
    ("CARTE 04/12/26 IONITY CB*1234", S, "carte", "IONITY", "Carburant"),
    // logement et énergie
    ("PRLV SEPA OCTOPUS ENERGY", S, "prelevement", "OCTOPUS ENERGY", "Logement et énergie"),
    ("PRLV SEPA EAU DE PARIS", S, "prelevement", "EAU DE PARIS", "Logement et énergie"),
    ("PRLV SEPA TOTALENERGIES ELECTRICITE ET GAZ FRANCE", S, "prelevement", "TOTALENERGIES ELECTRICITE ET GAZ", "Logement et énergie"),
    ("PRLV SEPA PARIS HABITAT OPH", S, "prelevement", "PARIS HABITAT OPH", "Logement et énergie"),
    ("PRLV SEPA SYNDICAT DES COPROPRIETAIRES 12 RUE", S, "prelevement", "SYNDICAT DES COPROPRIETAIRES", "Logement et énergie"),
    ("PRLV SEPA CROUS DE PARIS", S, "prelevement", "CROUS DE PARIS", "Logement et énergie"),
    ("Electrabel", S, "autre", "ELECTRABEL", "Logement et énergie"),
    // assurances
    ("PRLV SEPA DIRECT ASSURANCE", S, "prelevement", "DIRECT ASSURANCE", "Assurances"),
    ("PRLV SEPA PACIFICA", S, "prelevement", "PACIFICA", "Assurances"),
    ("PRLV SEPA LEOCARE", S, "prelevement", "LEOCARE", "Assurances"),
    ("PRLV SEPA CARDIF IARD", S, "prelevement", "CARDIF IARD", "Assurances"),
    // télécom
    ("PRLV SEPA LA POSTE MOBILE", S, "prelevement", "LA POSTE MOBILE", "Télécom et internet"),
    ("PRLV SEPA NRJ MOBILE", S, "prelevement", "NRJ MOBILE", "Télécom et internet"),
    ("Proximus", S, "autre", "PROXIMUS", "Télécom et internet"),
    ("Swisscom", S, "autre", "SWISSCOM", "Télécom et internet"),
    // abonnements
    ("CARTE 04/12/26 CANAL+ FRANCE CB*1234", S, "carte", "CANAL FRANCE", "Abonnements"),
    ("CARTE 04/12/26 CLAUDE.AI SUBSCRIPTION CB*1234", S, "carte", "CLAUDE AI SUBSCRIPTION", "Abonnements"),
    ("CARTE 04/12/26 MISTRAL AI CB*1234", S, "carte", "MISTRAL AI", "Abonnements"),
    ("CARTE 04/12/26 APPLE.COM/BILL CB*1234", S, "carte", "APPLE COM BILL", "Abonnements"),
    ("FACTURE CARTE DU 041226 GOOGLE *YOUTUBEPREMIUM CARTE 4974XXXXXXXX1234", S, "carte", "GOOGLE YOUTUBEPREMIUM", "Abonnements"),
    ("PRLV SEPA MEDIAPART", S, "prelevement", "MEDIAPART", "Abonnements"),
    ("CARTE 04/12/26 AMAZON PRIME FR CB*1234", S, "carte", "AMAZON PRIME", "Abonnements"),
    ("CARTE 04/12/26 NORDVPN CB*1234", S, "carte", "NORDVPN", "Abonnements"),
    // sport
    ("PRLV SEPA L ORANGE BLEUE PARIS", S, "prelevement", "ORANGE BLEUE PARIS", "Sport"),
    ("PRLV SEPA FITNESS PARK", S, "prelevement", "FITNESS PARK", "Sport"),
    ("CARTE 04/12/26 PISCINE MUNICIPALE CB*1234", S, "carte", "PISCINE MUNICIPALE", "Sport"),
    ("CARTE 04/12/26 ARKOSE PARIS CB*1234", S, "carte", "ARKOSE PARIS", "Sport"),
    // santé
    ("CARTE 04/12/26 GRANDE PHARMACIE LECLERC CB*1234", S, "carte", "GRANDE PHARMACIE LECLERC", "Santé"),
    ("CARTE 04/12/26 CABINET DENTAIRE CB*1234", S, "carte", "CABINET DENTAIRE", "Santé"),
    ("CARTE 04/12/26 DR MARTIN CB*1234", S, "carte", "DR MARTIN", "Santé"),
    ("PRLV SEPA HARMONIE MUTUELLE", S, "prelevement", "HARMONIE MUTUELLE", "Santé"),
    ("PRLV SEPA ALAN SA", S, "prelevement", "ALAN SA", "Santé"),
    ("CARTE 04/12/26 CERBALLIANCE CB*1234", S, "carte", "CERBALLIANCE", "Santé"),
    // shopping
    ("CARTE 04/12/26 KLARNA*ASOS CB*1234", S, "carte", "ASOS", "Shopping"),
    ("CARTE 04/12/26 MGP*VINTED CB*1234", S, "carte", "VINTED", "Shopping"),
    ("CARTE 04/12/26 GALERIES LAFAYETTE CB*1234", S, "carte", "GALERIES LAFAYETTE", "Shopping"),
    ("CARTE 04/12/26 MAISONS DU MONDE CB*1234", S, "carte", "MAISONS DU MONDE", "Shopping"),
    ("CARTE 04/12/26 COIFFURE MIREILLE CB*1234", S, "carte", "COIFFURE MIREILLE", "Shopping"),
    ("CARTE 04/12/26 PAYPAL *BACKMARKET CB*1234", S, "carte", "BACKMARKET", "Shopping"),
    ("CARTE 04/12/26 C&A PARIS CB*1234", S, "carte", "C&A PARIS", "Shopping"),
    ("Coolblue", S, "autre", "COOLBLUE", "Shopping"),
    ("Galaxus", S, "autre", "GALAXUS", "Shopping"),
    // voyages et loisirs
    ("CARTE 04/12/26 AIRBNB * HM12345 CB*1234", S, "carte", "AIRBNB", "Voyages"),
    ("CARTE 04/12/26 IBIS BUDGET PARIS CB*1234", S, "carte", "IBIS BUDGET PARIS", "Voyages"),
    ("CARTE 04/12/26 CAMPING DES PINS CB*1234", S, "carte", "CAMPING DES PINS", "Voyages"),
    ("CARTE 04/12/26 HOTELS.COM CB*1234", S, "carte", "HOTELS COM", "Voyages"),
    ("CARTE 04/12/26 DISNEYLAND PARIS CB*1234", S, "carte", "DISNEYLAND PARIS", "Loisirs"),
    ("CARTE 04/12/26 MUSEE DU LOUVRE CB*1234", S, "carte", "MUSEE DU LOUVRE", "Loisirs"),
    ("CARTE 04/12/26 LIBRAIRIE CENTRALE CB*1234", S, "carte", "LIBRAIRIE CENTRALE", "Loisirs"),
    ("CARTE 04/12/26 WINAMAX CB*1234", S, "carte", "WINAMAX", "Loisirs"),
    // dons, études, administration, épargne, revenus
    ("PRLV SEPA CROIX ROUGE FRANCAISE", S, "prelevement", "CROIX ROUGE FRANCAISE", "Cadeaux et dons"),
    ("PRLV SEPA MEDECINS SANS FRONTIERES", S, "prelevement", "MEDECINS SANS FRONTIERES", "Cadeaux et dons"),
    ("CARTE 04/12/26 LEETCHI CB*1234", S, "carte", "LEETCHI", "Cadeaux et dons"),
    ("CARTE 04/12/26 INTERFLORA CB*1234", S, "carte", "INTERFLORA", "Cadeaux et dons"),
    ("PRLV SEPA UNIVERSITE DE PARIS", S, "prelevement", "UNIVERSITE DE PARIS", "Études"),
    ("CARTE 04/12/26 CVEC CB*1234", S, "carte", "CVEC", "Études"),
    ("CARTE 04/12/26 ORNIKAR CB*1234", S, "carte", "ORNIKAR", "Études"),
    ("PRLV SEPA DIRECTION GENERALE DES FINANCES PUBLIQUES", S, "prelevement", "DIRECTION GENERALE DES FINANCES", "Impôts et administration"),
    ("CARTE 04/12/26 AMENDE.GOUV CB*1234", S, "carte", "AMENDE GOUV", "Impôts et administration"),
    ("VIR SEPA BOURSE DIRECT", S, "virement", "BOURSE DIRECT", "Épargne et placements"),
    ("PRLV SEPA GENERALI VIE", S, "prelevement", "GENERALI VIE", "Assurances"),
    ("VIR SEPA RECU /DE CARSAT ILE DE FRANCE /MOTIF RETRAITE 112026", E, "virement", "CARSAT ILE DE FRANCE", "Salaire"),
    ("VIR SEPA RECU /DE DRFIP /MOTIF PAYE 122026", E, "virement", "DRFIP", "Salaire"),
];

/// Noms qui ressemblent à un mot de banque ou à une enseigne connue.
const FAUX_AMIS: &[Ligne] = &[
    ("CARTE 04/12/26 CARTERIE DU CENTRE CB*1234", S, "carte", "CARTERIE DU CENTRE", "À classer"),
    ("CARTERIE DU CENTRE", S, "autre", "CARTERIE DU CENTRE", "À classer"),
    ("CB DECATHLON 2044", S, "carte", "CB DECATHLON", "Shopping"),
    ("CARTE 04/12/26 FRANPRIX MALAKOFF CB*1234", S, "carte", "FRANPRIX MALAKOFF", "Courses"),
    ("PRLV SEPA MALAKOFF HUMANIS", S, "prelevement", "MALAKOFF HUMANIS", "Santé"),
    ("L'Eau Vive", S, "autre", "L'EAU VIVE", "Courses"),
    ("CARTE 04/12/26 KINEPOLIS CB*1234", S, "carte", "KINEPOLIS", "Restaurants et sorties"),
    ("VIRGIN MEGASTORE", S, "autre", "VIRGIN MEGASTORE", "À classer"),
    ("TIP TOP COUTURE", S, "autre", "TIP TOP COUTURE", "À classer"),
    ("DEPOT VENTE DU CENTRE", S, "autre", "DEPOT VENTE DU CENTRE", "À classer"),
    ("REMISE EN FORME PARIS", S, "autre", "REMISE EN FORME", "À classer"),
    ("CARTE 04/12/26 GRAND FRAIS PARIS CB*1234", S, "carte", "GRAND FRAIS PARIS", "Courses"),
    ("CARTE 04/12/26 E.LECLERC ORANGE CB*1234", S, "carte", "LECLERC ORANGE", "Courses"),
    ("CARTE 04/12/26 AELIA DUTY FREE CB*1234", S, "carte", "AELIA DUTY FREE", "Shopping"),
    ("CARTE 04/12/26 MEDECIN GENERALISTE CB*1234", S, "carte", "MEDECIN GENERALISTE", "Santé"),
    ("CARTE 04/12/26 HOTEL DU CANAL CB*1234", S, "carte", "HOTEL DU CANAL", "Voyages"),
    ("CARTE 04/12/26 BRASSERIE DU MARCHE CB*1234", S, "carte", "BRASSERIE DU MARCHE", "Restaurants et sorties"),
    ("CARTE 04/12/26 UBER *TRIP HELP.UBER.COM CB*1234", S, "carte", "UBER TRIP", "Transports"),
    ("RETRAIT DAB 04/12/26 CARREFOUR PARIS CB*1234", S, "retrait", "CARREFOUR PARIS", "Retraits d'espèces"),
    ("FRAIS RETRAIT DAB ZONE EURO", S, "frais", "FRAIS RETRAIT DAB", "Banque et frais"),
    ("VIR SEPA MME LECLERC ANNE", S, "virement", "LECLERC ANNE", "Virements envoyés"),
    ("VIR INST JULES DUPONT", S, "virement", "JULES DUPONT", "Virements envoyés"),
    ("To Paul Dupont", S, "virement", "PAUL DUPONT", "Virements envoyés"),
    ("VIR SEPA CAISSE D EPARGNE DUPONT", S, "virement", "CAISSE EPARGNE DUPONT", "Virements envoyés"),
    ("PRLV SEPA SYNDICAT CFDT", S, "prelevement", "SYNDICAT CFDT", "À classer"),
];

/// Écrits une fois le module terminé, pour mesurer ce qu'il trouve sur des libellés jamais vus : 66 sur 79 au premier
/// passage, puis 46 sur 50 une fois les défauts corrigés.
const JAMAIS_VUS: &[Ligne] = &[
    ("FACTURE CARTE DU 171126 PICARD SA 1234 VILLE CARTE 4974XXXXXXXX1234", S, "carte", "PICARD SA VILLE", "Courses"),
    ("FACTURE CARTE DU 091126 SNCF-VOYAGEURS PARIS 08 CARTE 4974XXXXXXXX1234", S, "carte", "SNCF VOYAGEURS PARIS", "Transports"),
    ("PRLV SEPA GROUPAMA GAN VIE ECH/051226 ID EMETTEUR/FR00ZZZ654321 MDT/12 REF/1 LIB/CONTRAT", S, "prelevement", "GROUPAMA GAN VIE", "Assurances"),
    ("VIR SEPA RECU /DE DUPONT JEAN ET CLAIRE /MOTIF VACANCES /REF NOTPROVIDED", E, "virement", "DUPONT JEAN ET CLAIRE", "Virements reçus"),
    ("VIR SEPA RECU /DE DGFIP /MOTIF REMBOURSEMENT IMPOT SUR LE REVENU", E, "virement", "DGFIP", "Impôts et administration"),
    ("VIR SEPA RECU /DE VINTED /MOTIF VINTED TRANSFERT", E, "virement", "VINTED", "Virements reçus"),
    ("VIR SEPA INST EMIS /MOTIF CADEAU /BEN MARTIN LUCAS /REFDO NOTPROVIDED", S, "virement", "MARTIN LUCAS", "Virements envoyés"),
    ("ECHEANCE PRET IMMOBILIER 60123456", S, "pret", "PRET IMMOBILIER", "Logement et énergie"),
    ("CARTE X1234 25/11 SNCF-VOYAGEURS", S, "carte", "SNCF VOYAGEURS", "Transports"),
    ("CARTE X1234 22/11 WWW.CDISCOUNT.COM COMMERCE ELECTRONIQUE", S, "carte", "CDISCOUNT COM", "Shopping"),
    ("PRELEVEMENT EUROPEEN 3456789012 DE: SFR ID: FR00ZZZ234567 MOTIF: FACTURE SFR REF: 1 MANDAT 1", S, "prelevement", "SFR", "Télécom et internet"),
    ("VIR RECU 2345678901S DE: ACME INDUSTRIES MOTIF: SALAIRE 11/2026 REF: AB", E, "virement", "ACME INDUSTRIES", "Salaire"),
    ("VIR PERM POUR: LIVRET JEUNE REF: 123 MOTIF: EPARGNE", S, "virement", "LIVRET JEUNE", "Épargne et placements"),
    ("CHEQUE 1234567", S, "cheque", "CHEQUE", "Chèques émis"),
    ("FRAIS PAIEMENT HORS ZONE EURO 1 PAIEMENT A 1,20 EUR", S, "frais", "FRAIS PAIEMENT HORS", "Banque et frais"),
    ("CARTE 15/11/26 LA POSTE 123456 CB*1234", S, "carte", "LA POSTE", "Divers"),
    ("CARTE 13/11/26 SNCF WEB MOBILE CB*1234", S, "carte", "SNCF WEB MOBILE", "Transports"),
    ("PRLV SEPA SPOTIFY AB", S, "prelevement", "SPOTIFY AB", "Abonnements"),
    ("VIR SEPA MR JEAN DUPONT", E, "virement", "JEAN DUPONT", "Virements reçus"),
    ("CARTE 12/11/26 ZETTLE_*LE PETIT ZINC CB*1234", S, "carte", "LE PETIT ZINC", "À classer"),
    ("CARTE 10/11/26 ALIEXPRESS.COM CB*1234", S, "carte", "ALIEXPRESS COM", "Shopping"),
    ("INTERETS CREDITEURS 2026", E, "autre", "INTERETS CREDITEURS", "Autres entrées"),
    ("PAIEMENT PAR CARTE X1234 PHARMACIE DU PARC VILLE 28/11", S, "carte", "PHARMACIE DU PARC", "Santé"),
    ("PAIEMENT PAR CARTE X1234 AMAZON PAYMENTS PARIS 27/11", S, "carte", "AMAZON PARIS", "Shopping"),
    ("PRELEVEMENT EDF CLIENTS PARTICULIERS - NUMERO DE CLIENT 1234567890", S, "prelevement", "EDF CLIENTS PARTICULIERS", "Logement et énergie"),
    ("VIREMENT EN VOTRE FAVEUR ACME INDUSTRIES - SALAIRE DE NOVEMBRE", E, "virement", "ACME INDUSTRIES", "Salaire"),
    ("VIREMENT EMIS VIR INST WERO VERS DUPONT CLAIRE - CINEMA", S, "virement", "WERO DUPONT CLAIRE", "Virements entre amis"),
    ("CHEQUE EMIS 1234567", S, "cheque", "CHEQUE EMIS", "Chèques émis"),
    ("INTERETS DEBITEURS AU 31/12/26", S, "frais", "INTERETS DEBITEURS", "Banque et frais"),
    ("CB  LA POSTE        20/11/26", S, "carte", "LA POSTE", "Divers"),
    ("CB  SUMUP  *TAXI DUPONT   19/11/26", S, "carte", "TAXI DUPONT", "Transports"),
    ("VIREMENT M DUPONT JEAN", E, "virement", "DUPONT JEAN", "Virements reçus"),
    ("PRLV SEPA ALLIANZ IARD", S, "prelevement", "ALLIANZ IARD", "Assurances"),
    ("CB SNCF INTERNET FACT 181126", S, "carte", "SNCF INTERNET", "Transports"),
    ("CB AUCHAN CARBURANT FACT 171126", S, "carte", "AUCHAN CARBURANT", "Carburant"),
    ("PRLV DIRECTION GENERALE DES FIN", S, "prelevement", "DIRECTION GENERALE DES FIN", "Impôts et administration"),
    ("ECH PRET IMMO 1234", S, "pret", "PRET IMMO", "Logement et énergie"),
    ("191126 CB****1234 SARL LE PETIT BISTRO 75PARIS", S, "carte", "LE PETIT BISTRO", "Restaurants et sorties"),
    ("PRLV SEPA CNP ASSURANCES", S, "prelevement", "CNP ASSURANCES", "Assurances"),
    ("ACHAT CB LIDL 1234 VILLE 16.11.26 CARTE NUMERO 123", S, "carte", "LIDL VILLE", "Courses"),
    ("ACHAT CB PAYPAL *LEBONCOIN 15.11.26", S, "carte", "LEBONCOIN", "Shopping"),
    ("PRELEVEMENT DE LA BANQUE POSTALE ASSURANCES IARD REF : 123", S, "prelevement", "LA BANQUE POSTALE", "Assurances"),
    ("VIREMENT DE M DUPONT JEAN REFERENCE : 12345", E, "virement", "DUPONT JEAN", "Virements reçus"),
    ("VIREMENT POUR LOYER DECEMBRE", S, "virement", "LOYER DECEMBRE", "Logement et énergie"),
    ("PAIEMENT CB 1411 VILLE LE PETIT ZINC CARTE 12345678", S, "carte", "VILLE LE PETIT ZINC", "À classer"),
    ("PAIEMENT CB 1311 PARIS SNCF INTERNET CARTE 12345678", S, "carte", "PARIS SNCF INTERNET", "Transports"),
    ("REMISE CHQ 1234567", E, "cheque", "REMISE CHQ", "Chèques et dépôts"),
    ("FACTURE SGT0912345678", S, "frais", "FACTURE", "Banque et frais"),
    ("CARTE 12/11 FNAC.COM", S, "carte", "FNAC COM", "Shopping"),
    ("PRLV ENGIE SA", S, "prelevement", "ENGIE SA", "Logement et énergie"),
    ("VIR MARTIN LUCAS", E, "virement", "MARTIN LUCAS", "Virements reçus"),
    ("Lidl", S, "autre", "LIDL", "Courses"),
    ("Transfer from Dupont Jean", E, "virement", "DUPONT JEAN", "Virements reçus"),
    ("Transfer to Martin Lucas", S, "virement", "MARTIN LUCAS", "Virements envoyés"),
    ("Top-Up by *1234", E, "virement", "TOPUP", "Virements reçus"),
    ("Exchanged to USD", S, "virement", "EXCHANGED TO USD", "Virements envoyés"),
    ("CARTE 04/12/26 PAUL 1234 PARIS CB*1234", S, "carte", "PAUL PARIS", "Restaurants et sorties"),
    ("CARTE 04/12/26 JULES 1234 PARIS CB*1234", S, "carte", "JULES PARIS", "Shopping"),
    ("CARTE 04/12/26 RELAY PARIS CB*1234", S, "carte", "RELAY PARIS", "À classer"),
    ("CARTE 04/12/26 LE PETIT CASINO CB*1234", S, "carte", "LE PETIT CASINO", "Courses"),
    ("CARTE 04/12/26 VELIB METROPOLE CB*1234", S, "carte", "VELIB METROPOLE", "Transports"),
    ("CARTE 04/12/26 AIR FRANCE 0571234567890 CB*1234", S, "carte", "AIR FRANCE", "Transports"),
    ("CARTE 04/12/26 SARL DUPONT AUTOMOBILES CB*1234", S, "carte", "DUPONT AUTOMOBILES", "À classer"),
    ("CARTE 04/12/26 TABAC PRESSE DU CENTRE CB*1234", S, "carte", "TABAC PRESSE DU CENTRE", "Restaurants et sorties"),
    ("CARTE 04/12/26 LE BISTROT DU COIN CB*1234", S, "carte", "LE BISTROT DU COIN", "Restaurants et sorties"),
    ("CARTE 04/12/26 CHEZ MARIO CB*1234", S, "carte", "CHEZ MARIO", "À classer"),
    ("CARTE 04/12/26 CHEZ JULES CB*1234", S, "carte", "CHEZ JULES", "À classer"),
    ("CARTE 04/12/26 PRESSING DU CENTRE CB*1234", S, "carte", "PRESSING DU CENTRE", "Divers"),
    ("CARTE 04/12/26 AUTO ECOLE DU CENTRE CB*1234", S, "carte", "AUTO ECOLE DU CENTRE", "Études"),
    ("CARTE 04/12/26 GARAGE PAUL DUPONT CB*1234", S, "carte", "GARAGE PAUL DUPONT", "Transports"),
    ("CARTE 04/12/26 VETERINAIRE DES LILAS CB*1234", S, "carte", "VETERINAIRE DES LILAS", "Santé"),
    ("CARTE 04/12/26 BAR A ONGLES CB*1234", S, "carte", "BAR ONGLES", "Shopping"),
    ("CARTE 04/12/26 TOTAL LOOK COIFFURE CB*1234", S, "carte", "TOTAL LOOK COIFFURE", "Shopping"),
    ("CARTE 04/12/26 ST PAUL PRESSE CB*1234", S, "carte", "ST PAUL PRESSE", "À classer"),
    ("PRLV SEPA FREE", S, "prelevement", "FREE", "Télécom et internet"),
    ("PRLV SEPA ORANGE", S, "prelevement", "ORANGE", "Télécom et internet"),
    ("VIR SEPA M BOULANGER PAUL", S, "virement", "BOULANGER PAUL", "Virements envoyés"),
    ("VIR INST CASINO LAURA", S, "virement", "CASINO LAURA", "Virements envoyés"),
    ("VIR INST M PICARD JEAN", S, "virement", "PICARD JEAN", "Virements envoyés"),
    ("FACTURE CARTE DU 021226 WWW.VINTED.COM VILNIUS CARTE 4974XXXXXXXX1234 LTU 12,50EUR", S, "carte", "VINTED COM VILNIUS", "Shopping"),
    ("VIREMENT SEPA EMIS /MOTIF REMBOURSEMENT /BEN DURAND ALICE /REFDO X /REFBEN Y", S, "virement", "DURAND ALICE", "Virements envoyés"),
    ("VIR SEPA RECU /DE CPAM VILLE /MOTIF 123456 /REF 1", E, "virement", "CPAM VILLE", "Santé"),
    ("PRLV SEPA BASIC-FIT FRANCE ECH/011226 ID EMETTEUR/FR12ZZZ123456 MDT/1 REF/1 LIB/BASIC FIT", S, "prelevement", "BASIC FIT FRANCE", "Sport"),
    ("RETRAIT DAB 02/12/26 09H05 00123 VILLE CENTRE 4974XXXXXXXX1234", S, "retrait", "VILLE CENTRE", "Retraits d'espèces"),
    ("AVOIR CARTE DU 011226 DECATHLON CARTE 4974XXXXXXXX1234", E, "carte", "DECATHLON", "Autres entrées"),
    ("INTERETS SUR DECOUVERT", S, "frais", "INTERETS SUR DECOUVERT", "Banque et frais"),
    ("ECHEANCE DE PRET 1234567", S, "pret", "PRET", "À classer"),
    ("VIR INST RE 234567890123 DE: M. DUPONT JEAN DATE: 01/12/2026 09:00 REF: X MOTIF: ANNIVERSAIRE", E, "virement", "DUPONT JEAN", "Virements reçus"),
    ("PRELEVEMENT EUROPEEN 4567890123 DE: MAIF ASSOCIATION ID: FR00ZZZ1 MOTIF: COTISATION REF: 1 MANDAT 2", S, "prelevement", "MAIF ASSOCIATION", "Assurances"),
    ("CARTE 01/12/26 PAYPAL *SPOTIFY CB*1234", S, "carte", "SPOTIFY", "Abonnements"),
    ("VIR SEPA LOYER DECEMBRE", S, "virement", "LOYER DECEMBRE", "Logement et énergie"),
    ("PRLV SEPA PayPal Europe S.a.r.l. et Cie", S, "prelevement", "PAYPAL EUROPE ET CIE", "Achats en ligne (PayPal)"),
    ("PAIEMENT PAR CARTE X1234 MCDO 1234 VILLE 02/12", S, "carte", "MCDO VILLE", "Restaurants et sorties"),
    ("PRELEVEMENT SEPA FREE MOBILE - FREE MOBILE - FACTURE", S, "prelevement", "FREE MOBILE", "Télécom et internet"),
    ("VIREMENT EMIS WEB M DUPONT JEAN LOYER", S, "virement", "DUPONT JEAN LOYER", "Logement et énergie"),
    ("VIREMENT EN VOTRE FAVEUR CAF DE LA VILLE - PRESTATIONS", E, "virement", "CAF DE LA VILLE", "Aides"),
    ("COTISATION CARTE BANCAIRE X1234", S, "frais", "COTISATION CARTE BANCAIRE", "Banque et frais"),
    ("PRLV SEPA CANAL+", S, "prelevement", "CANAL", "Abonnements"),
    ("CB LES HALLES BIO FACT 021226", S, "carte", "LES HALLES BIO", "À classer"),
    ("CB PAYPAL *VINTED FACT 011226", S, "carte", "VINTED", "Shopping"),
    ("021226 CB****1234 SNCF WEB MOBILE", S, "carte", "SNCF WEB MOBILE", "Transports"),
    ("VIREMENT INSTANTANE DE DURAND ALICE", E, "virement", "DURAND ALICE", "Virements reçus"),
    ("PAIEMENT CB 0212 SAINT DENIS CARREFOUR CARTE 12345678", S, "carte", "SAINT DENIS CARREFOUR", "Courses"),
    ("PAIEMENT CB 0212 SAINT DENIS CARTE 12345678", S, "carte", "SAINT DENIS", "Carte (détail indisponible)"),
    ("PRLV SEPA EI TELECOM", S, "prelevement", "EI TELECOM", "Télécom et internet"),
    ("Amazon.fr", S, "autre", "AMAZON", "Shopping"),
    ("McDonald's", S, "autre", "MCDONALD'S", "Restaurants et sorties"),
    ("Disney+", S, "autre", "DISNEY", "Abonnements"),
    ("Dupont Jean", S, "autre", "DUPONT JEAN", "À classer"),
    ("Google Pay Top-Up by *1234", E, "virement", "GOOGLE PAY TOPUP", "Virements reçus"),
    ("CARTE 04/12/26 L'OCCITANE PARIS CB*1234", S, "carte", "L'OCCITANE PARIS", "Shopping"),
    ("CARTE 04/12/26 AUX DELICES D'ANTAN CB*1234", S, "carte", "AUX DELICES D'ANTAN", "À classer"),
    ("CARTE 04/12/26 7 ELEVEN CB*1234", S, "carte", "ELEVEN", "À classer"),
    ("CARTE 04/12/26 LE 104 PARIS CB*1234", S, "carte", "LE PARIS", "À classer"),
    ("CARTE 04/12/26 SAS LA TABLE RONDE CB*1234", S, "carte", "LA TABLE RONDE", "À classer"),
    ("CARTE 04/12/26 CARTE NOIRE CAFE CB*1234", S, "carte", "CARTE NOIRE CAFE", "Restaurants et sorties"),
    ("CARTE 04/12/26 DEPOT DE PAIN CB*1234", S, "carte", "DEPOT DE PAIN", "À classer"),
    ("PRLV SEPA PRELEVEMENT EAU", S, "prelevement", "PRELEVEMENT EAU", "Logement et énergie"),
    ("PRLV SEPA RUM CONSEIL", S, "prelevement", "CONSEIL", "À classer"),
    ("VIR SEPA TOTALENERGIES", E, "virement", "TOTALENERGIES", "Virements reçus"),
    ("VIR SEPA DR DURAND", S, "virement", "DR DURAND", "Santé"),
    ("CHEQUE VACANCES CONNECT", S, "autre", "CHEQUE VACANCES CONNECT", "À classer"),
    ("CB CHEQUE DEJEUNER FACT 041226", S, "carte", "CHEQUE DEJEUNER", "À classer"),
    ("REMBOURSEMENT CB DECATHLON 01/12", E, "carte", "DECATHLON", "Autres entrées"),
    ("TIP SEPA EDF 123456", S, "prelevement", "EDF", "Logement et énergie"),
    ("ANNULATION CB 04/12 FNAC", E, "carte", "FNAC", "Autres entrées"),
    ("VERSEMENT ESPECES 04/12", E, "depot", "VERSEMENT ESPECES", "Chèques et dépôts"),
];

const LOTS: &[(&str, &[Ligne])] = &[
    ("BNP Paribas, Hello bank!", BNP_HELLO),
    ("Société Générale", SOCIETE_GENERALE),
    ("BoursoBank", BOURSOBANK),
    ("Crédit Agricole", CREDIT_AGRICOLE),
    ("LCL", LCL),
    ("Caisse d'Épargne", CAISSE_EPARGNE),
    ("Banque Populaire", BANQUE_POPULAIRE),
    ("La Banque Postale", BANQUE_POSTALE),
    ("Crédit Mutuel, CIC", CREDIT_MUTUEL_CIC),
    ("Autres banques", AUTRES_BANQUES),
    ("Néobanques", NEOBANQUES),
    ("Enseignes", ENSEIGNES),
    ("Faux amis", FAUX_AMIS),
    ("Libellés jamais vus", JAMAIS_VUS),
];

fn jour(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

/// Opération sans type, comme par open banking : tout se déduit du libellé.
fn operation(libelle: &str, cts: i64) -> Op {
    Op::new("C1".into(), Some("CHECKING".into()), jour("2026-12-07"), cts, norm(libelle), None)
}

/// Règles par défaut, précédées de celles d'un `regles.csv` éventuel.
fn regles(utilisateur: &str) -> Vec<Regle> {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("regles.csv"), format!("motif;categorie;sens;moyen\n{utilisateur}")).unwrap();
    charger_regles(tmp.path()).unwrap()
}

#[test]
fn libelles_de_toutes_les_banques() {
    let regles = regles("");
    let (mut total, mut justes, mut ecarts) = (0, [0; 4], Vec::new());
    for (banque, lignes) in LOTS {
        let avant = justes[3];
        for &(libelle, cts, moyen, marchand, categorie) in *lignes {
            let o = operation(libelle, cts);
            let obtenu = (o.moyen, o.cle.as_str(), categorize(&o, &regles));
            let ok = [obtenu.0 == moyen, obtenu.1 == marchand, obtenu.2 == categorie];
            for (n, juste) in justes.iter_mut().zip([ok[0], ok[1], ok[2], ok == [true; 3]]) {
                *n += usize::from(juste);
            }
            if ok != [true; 3] {
                ecarts.push(format!("{libelle}\n    attendu {:?}\n    obtenu  {obtenu:?}", (moyen, marchand, categorie)));
            }
        }
        total += lignes.len();
        println!("{:>3}/{:<3} {banque}", justes[3] - avant, lignes.len());
    }
    let [moyens, marchands, categories, tout] = justes;
    println!("{total} libellés : moyen {moyens}, commerçant {marchands}, catégorie {categories}, les trois {tout}");
    assert!(ecarts.is_empty(), "{} écarts :\n{}", ecarts.len(), ecarts.join("\n"));
}

/// L'import ajoute « CB DIFFERE jjmm » devant le libellé de toute carte à débit différé : celui de la banque suit.
#[test]
fn carte_a_debit_differe_de_toutes_les_banques() {
    for (libelle, marchand) in [
        ("CB DIFFERE 0412 CARTE 04/12/26 CARREFOUR CITY CB*1234", "CARREFOUR CITY"),
        ("CB DIFFERE 0412 CARTE X1234 04/12 MONOPRIX PARIS", "MONOPRIX PARIS"),
        ("CB DIFFERE 0412 FACTURE CARTE DU 041226 FNAC PARIS CARTE 4974XXXXXXXX1234", "FNAC PARIS"),
        ("CB DIFFERE 0412 ACHAT CB ZARA PARIS 04.12.26", "ZARA PARIS"),
        ("CB DIFFERE 0412 CB LIDL PARIS FACT 041226", "LIDL PARIS"),
        ("CB DIFFERE 0412 MP*CARREFOUR DRIVE", "CARREFOUR DRIVE"),
        ("CB DIFFERE 0412 CB AUTOMOBILES", "CB AUTOMOBILES"),
    ] {
        assert_eq!(moyen(Some("DEFERRED_CARD"), libelle), "carte", "{libelle}");
        assert_eq!(merchant(libelle), marchand, "{libelle}");
        assert_eq!(purchase_date(libelle, jour("2026-12-31")), jour("2026-12-04"), "{libelle}");
    }
}

#[test]
fn date_d_achat_selon_la_banque() {
    for (libelle, debit, achat) in [
        ("CARTE 04/12/26 CARREFOUR CITY CB*1234", "2026-12-07", "2026-12-04"),
        ("CARTE X1234 04/12 MONOPRIX PARIS", "2026-12-07", "2026-12-04"),
        ("CARTE 30/12 MONOPRIX PARIS", "2027-01-03", "2026-12-30"),
        ("FACTURE CARTE DU 041226 CARREFOUR CARTE 4974XXXXXXXX1234", "2026-12-07", "2026-12-04"),
        ("PAIEMENT PAR CARTE X1234 AUCHAN PARIS 04/12", "2026-12-07", "2026-12-04"),
        ("PAIEMENT PAR CARTE 04/12/2026 LEROY MERLIN PARIS", "2026-12-07", "2026-12-04"),
        ("CB LIDL 1234 PARIS 04/12/26", "2026-12-07", "2026-12-04"),
        ("CB FRANPRIX 5063 FACT 041226", "2026-12-07", "2026-12-04"),
        ("041226 CB****1234 INTERMARCHE 75PARIS", "2026-12-07", "2026-12-04"),
        ("ACHAT CB CARREFOUR 04.12.26 EUR 23,40 CARTE NO 123", "2026-12-07", "2026-12-04"),
        ("NATURALIA PARIS CARTE 1234567 CB.XXXXX123 LE 04/12/26", "2026-12-07", "2026-12-04"),
        // la date de la banque passe avant celle qui fait partie du nom
        ("CARTE 04/12/26 BROCANTE DU 01/12 CB*1234", "2026-12-07", "2026-12-04"),
        ("CB BROCANTE DU 01/12 PARIS 04/12/26", "2026-12-07", "2026-12-04"),
        // pas une date, ou une date impossible pour cet achat : jour du débit
        ("CARTE 04/12/26 TOTAL 24/24 CB*1234", "2026-12-03", "2026-12-03"),
        ("CARTE X1234 TOTAL 24/24", "2026-12-07", "2026-12-07"),
        ("CARTE 04/12/21 CARREFOUR CB*1234", "2026-12-07", "2026-12-07"),
        ("ACHAT CB CARREFOUR 12.30", "2026-12-31", "2026-12-31"),
        // seulement les achats par carte
        ("PRLV SEPA EDF ECH/041226", "2026-12-07", "2026-12-07"),
        ("RETRAIT DAB 04/12/26 PARIS CB*1234", "2026-12-07", "2026-12-07"),
        ("CARREFOUR 04/12", "2026-12-07", "2026-12-07"),
    ] {
        assert_eq!(purchase_date(&norm(libelle), jour(debit)), jour(achat), "{libelle}");
    }
}

#[test]
fn passerelles_de_paiement_hors_du_nom() {
    for (libelle, marchand) in [
        ("SUMUP *BOUTIQUE ZEPHYR", "BOUTIQUE ZEPHYR"),
        ("SumUp *Boutique Zephyr", "BOUTIQUE ZEPHYR"),
        ("ZETTLE *BOUTIQUE ZEPHYR", "BOUTIQUE ZEPHYR"),
        ("IZ *BOUTIQUE ZEPHYR", "BOUTIQUE ZEPHYR"),
        ("SQ *BOUTIQUE ZEPHYR", "BOUTIQUE ZEPHYR"),
        ("STRIPE*BOUTIQUE ZEPHYR", "BOUTIQUE ZEPHYR"),
        ("PAYPAL *BOUTIQUE ZEPHYR", "BOUTIQUE ZEPHYR"),
        ("LYF*BOUTIQUE ZEPHYR", "BOUTIQUE ZEPHYR"),
        ("ALMA*BOUTIQUE ZEPHYR", "BOUTIQUE ZEPHYR"),
        ("KLARNA*BOUTIQUE ZEPHYR", "BOUTIQUE ZEPHYR"),
        // rien d'autre à montrer : le nom de la passerelle reste
        ("PAYPAL *PAIEMENT", "PAYPAL"),
        ("SUMUP *", "SUMUP"),
        ("ALMA CONSEIL", "ALMA CONSEIL"),
    ] {
        assert_eq!(merchant(&norm(libelle)), marchand, "{libelle}");
    }
}

/// Une règle écrite avec un ancien nom (passerelle comprise, coupé au 3e mot) marche encore, comme une nouvelle.
#[test]
fn regles_deja_ecrites_toujours_suivies() {
    let regles = regles("SUMUP ZEPHYR DES;Sport\nATELIER DES LILAS;Loisirs\nCARTE BOUTIQUE ZINC;Divers\n");
    let categorie = |libelle: &str| categorize(&operation(libelle, S), &regles);
    assert_eq!(categorie("CB DIFFERE 0412 SUMUP *ZEPHYR DES MERS"), "Sport");
    assert_eq!(categorie("CARTE 04/12/26 SUMUP *ATELIER DES LILAS CB*1234"), "Loisirs");
    assert_eq!(categorie("CARTE 04/12/26 BOUTIQUE ZINC CB*1234"), "Divers");
    assert_eq!(categorie("CARTE 04/12/26 ZEPHYR DES MERS CB*1234"), "À classer");
}

/// Les noms de famille et prénoms les plus courants, dont ceux qui sont aussi des enseignes : un virement va à une personne.
#[test]
fn une_personne_n_est_pas_un_commerce() {
    let regles = regles("");
    let noms = "MARTIN BERNARD THOMAS PETIT ROBERT RICHARD DURAND DUBOIS MOREAU LAURENT SIMON MICHEL LEFEBVRE LEROY ROUX DAVID \
        MOREL FOURNIER GIRARD BONNET DUPONT LAMBERT FONTAINE ROUSSEAU VINCENT MULLER BARBIER BOUCHER BOULANGER CARPENTIER \
        CHEVALIER COLLET CREPEAU GIBERT LACOSTE LAFORET LECLERC LECLERCQ MARCHAND MEUNIER MOULIN PICARD TAVERNIER THIRIET \
        ALAN APRIL CELIO CLAIRE CORA EMMA JADE JULES KEVIN LEA LEO LINA LOUISE MANON MARIE NOEL PAUL PIERRE ROSE SACHA ZARA";
    for nom in noms.split_whitespace() {
        for libelle in [format!("VIR INST {nom} ZEPHYRIN"), format!("VIR INST ZEPHYRIN {nom}")] {
            assert_eq!(categorize(&operation(&libelle, S), &regles), "Virements envoyés", "{libelle}");
            assert_eq!(categorize(&operation(&libelle, E), &regles), "Virements reçus", "{libelle}");
        }
    }
}

/// Une faute de frappe dans regles-defaut.csv rendrait la règle muette.
#[test]
fn regles_par_defaut_bien_ecrites() {
    let propres = ["Salaire", "Aides", "Achats en ligne (PayPal)", "Virements entre amis"];
    let moyens = ["", "carte", "prelevement", "virement", "retrait", "cheque", "depot", "frais", "pret", "autre"];
    for r in regles("") {
        let motif = r.rx.as_str();
        assert!(CATEGORIES_ENTETE.contains(&r.categorie.as_str()) || propres.contains(&r.categorie.as_str()), "{motif}");
        assert!(["", "entree", "sortie"].contains(&r.sens.as_str()), "{motif}");
        assert!(r.moyen.split('|').all(|m| moyens.contains(&m)), "{motif}");
        assert!(!r.rx.is_match(""), "{motif}");
        let texte = motif.replace(r"\b", " ").replace(r"\w", " ").replace(r"\d", " ");
        assert!(texte.is_ascii() && !texte.contains(|c: char| c.is_ascii_lowercase()), "à écrire en majuscules sans accents : {motif}");
    }
}

/// `cargo test --release -p maille_core --test libelles -- --ignored --nocapture`
#[test]
#[ignore = "mesure de vitesse, à lancer en release"]
fn vingt_mille_operations_en_moins_d_une_seconde() {
    let regles = regles("BOUTIQUE ZEPHYR;Shopping\n");
    let libelles: Vec<&str> = LOTS.iter().flat_map(|(_, l)| l.iter().map(|l| l.0)).collect();
    let debut = Instant::now();
    let mut classees = 0;
    for i in 0..20_000 {
        let o = operation(libelles[i % libelles.len()], S);
        classees += usize::from(categorize(&o, &regles) != "À classer");
    }
    let duree = debut.elapsed();
    let long = "BOUTIQUE ".repeat(10_000);
    let debut_long = Instant::now();
    categorize(&operation(&long, S), &regles);
    println!("20 000 opérations ({classees} classées) en {duree:?}, un libellé de 90 000 caractères en {:?}", debut_long.elapsed());
    assert!(duree.as_secs_f64() < 1.0);
}
