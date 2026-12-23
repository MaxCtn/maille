//! Libellés bancaires et montants : normalisation, moyen de paiement, nom du commerçant,
//! date d'achat, mois, centimes.
//!
//! Chaque banque écrit à sa façon, mais presque toujours dans cet ordre : le moyen (parfois avec la date et la
//! carte), le nom, puis des références. « CARTE 04/12/26 CARREFOUR CB*1234 », « ACHAT CB CARREFOUR 04.12.26 »,
//! « PRLV SEPA EDF ECH/041226 ID… ». Les néobanques ne donnent souvent que le nom. Un exemple de chaque format
//! connu est dans `core/tests/libelles.rs`.

use chrono::{Datelike, NaiveDate};
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

/// Morceaux communs à plusieurs banques, écrits `<…>` dans les motifs et remplacés dans cet ordre.
const MORCEAUX: [(&str, &str); 6] = [
    // entre le moyen et le nom : « DU 041226 », « X1234 04/12 A 12H34 », « NO 1234 »
    ("<SUITE>", r"(?: ?(?:(?:DU|LE|NO?|NUMERO) )?(?:<JOUR>|<CARTE>|<HEURE>|\d{4}\b)| REMBT\b)"),
    // après le nom : « CB*1234 », « CARTE 4974XXXXXXXX1234 », « CARTE NO 123 », « PAYWEB1234 »
    ("<FIN>", r"(?:\b(?:CB ?[*.]+|CARTE (?:NO? |NUMERO )?)[X*]*\d|\bPAYWEB)"),
    // « 04/12 », « 04/12/26 », « 04.12.2026 », « 041226 »
    ("<JOUR>", r"(?:\d{2}[/.-]\d{2}(?:[/.-](?:\d{4}|\d{2}))?|\d{8}|\d{6})\b"),
    // « X1234 », « ****1234 », « 4974XXXXXXXX1234 »
    ("<CARTE>", r"(?:\d{4,6})?[X*]+ ?\d{2,6}\b"),
    ("<HEURE>", r"(?:A )?\d{2}[H:]\d{2}\b"),
    ("<CIVILITE>", r"(?:(?:M|MR|MME|MLLE|MELLE|MONSIEUR|MADAME|MADEMOISELLE)\b\.?(?: (?:OU|ET)\b)? ?)*"),
];

fn rx(motif: &str) -> Regex {
    let motif = MORCEAUX.iter().fold(motif.to_string(), |m, (nom, valeur)| m.replace(nom, valeur));
    Regex::new(&motif).expect("motif valide")
}

// « CB DIFFERE jjmm » : préfixe ajouté à l'import aux achats d'une carte à débit différé, devant le libellé de la banque.
pub(crate) static CARD_RX: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^(?:PAIEMENT (?:CB|PSC|MOB)|CB DIFFERE) (\d{2})(\d{2})\b"));
static DIFFERE_RX: LazyLock<Regex> = LazyLock::new(|| rx(r"^CB DIFFERE \d{4}\b ?"));
/// Étoiles, date ou numéro d'opération devant le moyen : « *CB… », « 041226 CB****1234… », « 000001 VIR… ».
static TETE_RX: LazyLock<Regex> = LazyLock::new(|| rx(r"^(?:\*+ ?|<JOUR> |\d{5,} |TP-[\d-]+ ?)+"));

/// Débit mensuel de la carte : le total du mois, pas un achat.
static SUMMARY_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^(?:RELEVES? (?:DIFFERE )?(?:CARTES?|CB)",
        // en toutes lettres : « CB DECATHLON 2044 » est un achat
        r"|CB (?:JAN(?:V(?:IER)?)?|FEV(?:R(?:IER)?)?|FEB|MARS?|AVR(?:IL)?|APR(?:IL)?|MA[IY]|JUIN?|JUNE?|JUILL?(?:ET)?|JULY?",
        r"|AOUT?|AUG|SEPT?(?:EMBRE)?|OCT(?:OBRE)?|NOV(?:EMBRE)?|DEC(?:EMBRE)?)\.? 20\d{2}",
        r"|(?:DEBIT|CREDIT) MENSUEL(?: CARTE| CB)?|DEBIT CARTE(?: BANCAIRE)? DIFFERE|REGLEMENT CARTES? A DEBIT DIFFERE",
        r"|TOTAL DES (?:FACTURES|ACHATS)|ACHATS (?:CARTE|CB)|PAIEMENTS (?:CARTE|CB)|PRELEVEMENT CARTE DEPENSES",
        r"|SOLDE DES OPERATIONS CB|(?:CARTE|CB)<SUITE>+ (?:TOT DIF|FACTURES CARTES?))\b",
    ))
});
static FRAIS_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^(?:FRAIS|COTIS(?:ATIONS?)?|COMMISSIONS?|RETROCESSION|TENUE DE COMPTE|(?:EXT\.? ?)?AGIOS|FACTURE SGT\w*|ABON LCL",
        r"|F (?:COTIS|MODIF|REJ(?:ET)?|ABON?|RETRO)|INT(?:ERETS)?\.? (?:DEB\w*|(?:DE|SUR) DECOUVERT)|WISE CHARGES|(?:\w+ )?PLAN FEE)\b",
    ))
});
/// « PRET » seul ne suffit pas : c'est aussi le début de noms de commerces.
static PRET_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^(?:ECH(?:EANCE)?\.? ?(?:DE |DU )?(?:PRET|CREDIT)|REMB(?:OURSEMENT)?\.? (?:DE |DU )?PRET",
        r"|PRET (?:NO?|\d+|IMMO\w*|HABITAT|CONSO\w*|PERSO\w*|AUTO|ETUDIANT))\b",
    ))
});
/// Espèces déposées. « DEPOT VENTE » et « REMISE EN FORME » sont des noms.
static DEPOT_RX: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^(?:VRST|VERSEMENT|DEPOT|REMISE)\b\.?(?: (?:(?:D.)?ESP\w*|DAB|GAB|EXPRESS|\d+)\b|$)"));
/// Un chèque a un numéro ou rien après lui, contrairement aux chèques vacances ou cadeaux.
static CHEQUE_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^(?:REM(?:ISE)?\.?(?: DE)?(?: \d+)? (?:CHEQUE|CHQ)",
        r"|(?:PAIEMENT DE )?(?:CHEQUES?|CHQ)\b\.?(?: ?[:.]? ?\d| (?:NO?|EMIS|PAYE)\b|$))",
    ))
});
/// Après la forme longue, « DE » annonce le nom ; après « PRLV », il en fait partie (« PRLV SEPA DE DIETRICH »).
static PRELEVEMENT_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^(?:(?:PRELEVEMENT|TELEREGLEMENT|TIP)(?: SEPA)?(?: EN FAVEUR)? DE\b",
        r"|(?:PRLV\w*|PRELEV(?:EMENTS?|MN?T)?\b|PRELVT\b|TELEREGL(?:EMENT)?\b|TIP (?:SEPA|\d{4,})\b|PE SEPA\b)\.?",
        r"(?: (?:SEPA|EUROP(?:EEN)?|PONCTUEL|RECURRENT|INTERENTREPRISES|B2B)\b)*) ?",
    ))
});
/// « DE », « A » ou « POUR » annonce le nom. « VERS » seulement après un mot de la banque : « VIR VERS COMPTE » garde
/// son texte. À la fin, les phrases des néobanques.
static VIREMENT_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^(?:(?:E-)?(?:VIR(?:EMENTS?|EM|T)?|EVI)\b\.?(?:",
        r"(?: ?(?:INST(?:ANTANEE?)?|SEPA|EUROPEEN|RECU|EMIS|PERM(?:ANENT)?|PERIODIQUE|PONCTUEL|IMMEDIAT|WEB|LOGITEL",
        r"|INTERN(?:E|ET|ATIONAL)|(?:EN VOTRE )?FAVEUR|TIERS|C(?:OM)?PTE A C(?:OM)?PTE|VR|VIR(?:EMENT)?)\b\.?)+(?: (?:DE|A|POUR|VERS)\b)?",
        r"|(?: (?:DE|A|POUR)\b)?)",
        r"|(?:(?:SENT|RECEIVED) MONEY |PAYMENT |TRANSFER |PAID )?(?:TO|FROM)\b) ?<CIVILITE>",
    ))
});
static RETRAIT_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^(?:(?:\d+ |(?:CARTE|CB)<SUITE>* )?(?:RETRAIT|RET\.? DAB|DAB)\b",
        r"(?: (?:DAB|GAB|CB|CARTE|ESPECES|AU DISTRIBUTEUR|MUR D.ARGENT|D.ESPECES A UN DAB|EFFECTUE)\b)*<SUITE>*|CASH AT\b) ?",
    ))
});
/// « CARTE » ou « CB » ne suffit pas (une carterie, un nom) : il faut un verbe devant, ou une date ou un numéro après.
static CARTE_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^(?:(?:ACHAT|PAIEMENT|FACTURE|FAC|CREDIT|AVOIR|ANN(?:UL(?:ATION)?)?|REMB(?:OURS(?:T|EMENT)?)?)\.? (?:PAR )?",
        r"(?:CARTE(?: BANCAIRE)?|CB|PSC|MOB)\b<SUITE>*|(?:CARTE|CB)(?: ETRANGER)?<SUITE>+|AVOIR<SUITE>+|X\d{4}\b<SUITE>*",
        r"|(?:REGROUPEMENT )?\d+ PAIEMENTS(?: CB)?\b<SUITE>*",
        // achat en devise : la ligne de change passe parfois devant
        r"|(?:[\d.,]+ )?[A-Z]{3} / 1 EURO = [\d.,]+ CARTE<SUITE>+|CARD TRANSACTION OF .*? ISSUED BY\b) ?",
    ))
});
/// Ceux-là suffisent pour le moyen, pas pour couper le nom. Les virements : rechargement et change d'une néobanque.
static VIREMENT_PROBABLE_RX: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^(?:(?:(?:APPLE|GOOGLE) PAY |AUTO |OPEN BANKING )?TOP-UP|EXCHANGED TO)\b"));
static CARTE_PROBABLE_RX: LazyLock<Regex> = LazyLock::new(|| rx(r"^(?:CB|CARTE)\b|<FIN>"));
static RETRAIT_PROBABLE_RX: LazyLock<Regex> = LazyLock::new(|| rx(r"\b(?:RETRAIT|DAB)\b"));
/// « CB CARREFOUR FACT 041226 » est un achat, « CB AUTOMOBILES » un nom.
static PREUVE_CARTE_RX: LazyLock<Regex> = LazyLock::new(|| rx(r"\bFACT\b|\b<JOUR>|<FIN>"));

/// Champ qui contient le nom : « /DE NOM », « /BEN NOM », « DE: NOM », « POUR: NOM ».
static BALISE_RX: LazyLock<Regex> = LazyLock::new(|| rx(r"(?:/(?:DE|BEN|FRM)\b|\b(?:DE|BEN|POUR) ?:) ?<CIVILITE>"));
/// Ce qui suit le nom : tiret, références, carte, date, montant…
static COUPURE_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r" - |\b(?:(?:WITH )?REF(?:ERENCE|DO|BEN)?|ICS|MANDAT|RUM|MOTIF|ECH(?:EANCE)?(?: D[EU])?|COMMERCE ELECTRONIQUE|RETRAIT DU|HELP\.UBER)\b",
        r"|\b(?:MDT|LIB|SCOR)/|\bID(?: EMETTEUR)? ?[:/]|\b(?:DATE|CHEZ) ?:|<FIN>|\b(?:FACT|LE|DU|AU) <JOUR>",
        r"|\d[.,]\d{2} ?(?:EUR|USD|GBP|CHF)\b|\b(?:EUR|USD|GBP|CHF) \d",
        // « DUPONT OU MME DUPONT », « DUPONT 04 12 SG 01234 », « PAYPAL *PAIEMENT »
        r"|\bOU (?:M|MR|MME|MLLE)\b|\b\d{2} \d{2} (?:SG|BQ)\b|\* ?PAIEMENT?\b",
    ))
});
/// Passerelles de paiement : le nom du commerce est après l'étoile.
static PASSERELLE_RX: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^(?:(?:SUMUP|SMP|I?ZETTLE|IZ|STRIPE|LYF(?:PAY)?|ALMA|KLARNA|HIPAY|HPY|PAYPLUG|MGP|MP|UEP|PPG|SP|LS|NYA|NYX|WL|CKO|CRV",
        r"|ADYEN|PADDLE(?:\.NET)?|PAYPAL|PP)[ _]?|SQ )\* ?",
    ))
});
/// « AMZN MKTP FR » est Amazon, « H & M » un seul mot, « WERO DE JEAN » est « WERO JEAN ». Ni « WWW. » ni la forme
/// juridique ne font partie du nom.
static REECRITURES: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
    const BRUIT: &str = r"(?:[ .*/-]+(?:MKTP|MARKETPLACE|PAYMENTS?|EU|SARL|FR|COM)\b)*";
    [
        (rx(&format!(r"^(?:AMZN|AMAZON)\b{BRUIT}( PRIME\b)?{BRUIT}")), "AMAZON$1"),
        (rx(r"\b([A-Z]) ?& ?([A-Z])\b"), "$1&$2"),
        (rx(r"^(WERO|PAYLIB|LYDIA|SUMERIA) (?:DE|A|VERS|POUR)\b"), "$1"),
        (rx(r"^(?:WWW\.|(?:SARL|SASU?|EURL|SNC|SELARL) )([A-Z])"), "$1"),
        (rx(r"\bTOP-UP(?: BY)?\b"), "TOPUP"),
    ]
});

// Python `\s` (str) = str.isspace(), qui inclut aussi \x1C-\x1F : on l'écrit explicitement.
static SEPARATEURS_RX: LazyLock<Regex> = LazyLock::new(|| rx(r"[\s\x1C-\x1F*/\\.,:;+_-]+"));
/// Un nom ne s'arrête pas sur ces mots : « BOULANGERIE DE LA GARE », pas « BOULANGERIE DE LA ».
const PETITS_MOTS: [&str; 16] =
    ["DE", "DU", "DES", "LA", "LE", "LES", "ET", "AU", "AUX", "EN", "SUR", "SOUS", "CHEZ", "TO", "OF", "THE"];
/// Mots gardés malgré leur chiffre ou leur unique lettre : ce sont des noms, pas des numéros de magasin.
const MOTS_GARDES: [&str; 10] = ["U", "G7", "G20", "MK2", "N26", "O2", "TF1", "5ASEC", "4MURS", "1PASSWORD"];

/// Paiement carte dont la banque ne donne souvent que la ville : « PAIEMENT CB 0412 PARIS », « 3 PAIEMENTS 0412 PARIS ».
static VILLE_SEULE_RX: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^(?:PAIEMENT (?:CB|PSC|MOB) \d{4}|(?:REGROUPEMENT )?\d+ PAIEMENTS)\b"));
static FIN_CARTE_RX: LazyLock<Regex> = LazyLock::new(|| rx("<FIN>"));
/// Jour, séparateur, mois, année éventuelle.
static DATE_RX: LazyLock<Regex> = LazyLock::new(|| rx(r"\b(\d{2})([/.-]?)(\d{2})(?:[/.-]?(\d{4}|\d{2}))?\b"));
/// Au-delà, la date lue n'est pas celle de l'achat.
const JOURS_ACHAT_DEBIT_MAX: i64 = 180;

/// Catégories que certaines banques collent à la fin des achats d'une carte à débit différé
/// (« CB DIFFERE 0412 EPICERIE EXEMPLE 1234 GRANDE SURFACE »), avec la catégorie Maille qui leur correspond.
/// `None` : la banque ne sait pas non plus, l'achat reste à classer (mais le suffixe sort du nom).
const CATEGORIES_BANQUE: [(&str, Option<&str>); 22] = [
    ("SOIN DU CORPS / COIFFEUR / COSMETIQUE", Some("Shopping")),
    ("SNACKS / REPAS AU TRAVAIL", Some("Restaurants et sorties")),
    ("EQUIPEMENT / AMEUBLEMENT", Some("Shopping")),
    ("AUTRES DEPENSES, DIVERS", None),
    ("SORTIES / RESTAURANT", Some("Restaurants et sorties")),
    ("FRAIS PROFESSIONNELS", None),
    ("A CATEGORISER, DIVERS", None),
    ("CAFE / JEUX / TABAC", Some("Restaurants et sorties")),
    ("NUMERIQUE, DIVERS", Some("Abonnements")),
    ("PETIT COMMERCANT", Some("Courses")),
    ("DONS CARITATIFS", Some("Cadeaux et dons")),
    ("PARKING / PEAGE", Some("Transports")),
    ("BOURSE / TITRES", Some("Épargne et placements")),
    ("LOYER / CHARGES", Some("Logement et énergie")),
    ("GRANDE SURFACE", Some("Courses")),
    ("HABILLEMENT", Some("Shopping")),
    ("TRANSPORT", Some("Transports")),
    ("CARBURANT", Some("Carburant")),
    ("SHOPPING", Some("Shopping")),
    ("CADEAUX", Some("Cadeaux et dons")),
    ("CULTURE", Some("Loisirs")),
    ("SPORT", Some("Sport")),
];

/// Catégorie de la banque en fin de libellé d'un achat de carte différée : position du suffixe et catégorie
/// Maille correspondante. `None` si le libellé n'en porte pas.
pub fn categorie_carte_differee(label: &str) -> Option<(usize, Option<&'static str>)> {
    if !label.starts_with("CB DIFFERE ") {
        return None;
    }
    CATEGORIES_BANQUE.iter().find_map(|&(suffixe, categorie)| {
        let debut = label.strip_suffix(suffixe)?.strip_suffix(' ')?.len();
        Some((debut, categorie))
    })
}

/// Paiement carte dont le libellé ne donne que la ville : aucun nom de commerçant à classer. Avec un numéro de carte à
/// la fin, certaines banques écrivent aussi le commerçant, après la ville : au moins trois vrais mots.
pub fn ville_seule(label: &str) -> bool {
    if !VILLE_SEULE_RX.is_match(label) || label.contains("PAIEMENTS CB ") {
        return false;
    }
    let nom = if FIN_CARTE_RX.is_match(label) { merchant(label) } else { String::new() };
    let vrai = |m: &&str| !PETITS_MOTS.contains(m) && !["ST", "STE", "SAINT", "SAINTE"].contains(m);
    nom.split(' ').filter(vrai).count() < 3
}

/// `str.isspace()` de Python : l'espace blanc Unicode, plus les séparateurs \x1C-\x1F.
pub(crate) fn est_espace(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// `str.strip()` de Python.
pub(crate) fn py_strip(s: &str) -> &str {
    s.trim_matches(est_espace)
}

/// NFKD, caractères non ASCII retirés, majuscules, espaces réduits (`norm`).
pub fn norm(s: &str) -> String {
    let ascii: String = s.nfkd().filter(char::is_ascii).map(|c| c.to_ascii_uppercase()).collect();
    ascii.split(est_espace).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Ce qui suit un début de libellé reconnu, sinon le texte entier.
fn apres<'a>(debut: &Regex, s: &'a str) -> &'a str {
    debut.find(s).map_or(s, |m| &s[m.end()..])
}

/// Moyen de paiement déduit du type que donne l'export, s'il y en a un, et du libellé normalisé (`moyen`).
pub fn moyen(type_operation: Option<&str>, label: &str) -> &'static str {
    if CARD_RX.is_match(label) {
        return "carte";
    }
    let label = apres(&TETE_RX, label);
    if SUMMARY_RX.is_match(label) {
        return "releve_carte";
    }
    match type_operation {
        Some("CARD" | "DEFERRED_CARD") => "carte",
        Some("CARD_SUMMARY") => "releve_carte",
        Some("ORDER") => "prelevement",
        Some("TRANSFER" | "INSTANT") => "virement",
        Some("WITHDRAWAL") => "retrait",
        Some("CHECK" | "DEPOSIT") => "cheque",
        Some("CASH_DEPOSIT") => "depot",
        Some("BANK") => "frais",
        Some("LOAN_PAYMENT") => "pret",
        _ => moyen_du_libelle(label),
    }
}

/// Du plus précis au plus vague : des frais de retrait sont des frais, un versement au distributeur n'est pas un
/// retrait, un retrait par carte n'est pas un achat.
fn moyen_du_libelle(label: &str) -> &'static str {
    let ordre = [
        (&FRAIS_RX, "frais"),
        (&PRET_RX, "pret"),
        (&DEPOT_RX, "depot"),
        (&CHEQUE_RX, "cheque"),
        (&PRELEVEMENT_RX, "prelevement"),
        (&VIREMENT_RX, "virement"),
        (&VIREMENT_PROBABLE_RX, "virement"),
        (&RETRAIT_RX, "retrait"),
        (&CARTE_RX, "carte"),
        (&CARTE_PROBABLE_RX, "carte"),
        (&RETRAIT_PROBABLE_RX, "retrait"),
    ];
    ordre.iter().find(|(rx, _)| rx.is_match(label)).map_or("autre", |(_, moyen)| moyen)
}

/// Le libellé à partir du nom, sans ce que la banque écrit avant.
fn sans_debut(label: &str) -> &str {
    let differe = DIFFERE_RX.is_match(label);
    let s = apres(&TETE_RX, apres(&DIFFERE_RX, label));
    let debuts: &[&LazyLock<Regex>] =
        if differe { &[&CARTE_RX] } else { &[&PRELEVEMENT_RX, &VIREMENT_RX, &RETRAIT_RX, &CARTE_RX] };
    match debuts.iter().find_map(|debut| debut.find(s)) {
        Some(m) => &s[m.end()..],
        None => s.strip_prefix("CB ").filter(|nom| PREUVE_CARTE_RX.is_match(nom)).unwrap_or(s),
    }
}

/// Nom court du commerçant ou du créateur : sans ce que la banque écrit autour ni passerelle de paiement, sans
/// chiffres, 3 mots au plus (`merchant`), 5 quand la ville passe devant. « ? » si le libellé n'en contient pas.
pub fn merchant(label: &str) -> String {
    let label = categorie_carte_differee(label).map_or(label, |(debut, _)| &label[..debut]);
    let mots_max = if VILLE_SEULE_RX.is_match(label) && FIN_CARTE_RX.is_match(label) { 5 } else { 3 };
    let balise = BALISE_RX.find(label).map(|m| &label[m.end()..]);
    let morceaux = balise.into_iter().chain([sans_debut(label)]).flat_map(|s| COUPURE_RX.split(s));
    morceaux.map(str::trim).find_map(|s| nom(s, mots_max)).unwrap_or_else(|| "?".to_string())
}

/// Nom contenu dans un morceau de libellé. La passerelle de paiement n'y reste que si elle est tout ce qu'on sait.
fn nom(s: &str, mots_max: usize) -> Option<String> {
    [apres(&PASSERELLE_RX, s), s].into_iter().find_map(|s| {
        let s = REECRITURES.iter().fold(s.to_string(), |s, (rx, par)| rx.replace_all(&s, *par).into_owned());
        let mut mots: Vec<&str> = Vec::new();
        for mot in SEPARATEURS_RX.split(&s).filter(|m| est_un_mot(m) || MOTS_GARDES.contains(m)) {
            if mots.len() >= mots_max && !mots.last().is_some_and(|m| PETITS_MOTS.contains(m)) {
                break;
            }
            mots.push(mot);
        }
        (!mots.is_empty()).then(|| mots.join(" "))
    })
}

fn est_un_mot(s: &str) -> bool {
    s.chars().count() > 1 && !s.contains(|c: char| c.is_ascii_digit())
}

/// Tous les mots du libellé, sans chiffres ni ponctuation. Ils contiennent les noms affichés par les versions
/// précédentes, que des règles déjà écrites peuvent citer.
pub(crate) fn mots(label: &str) -> String {
    SEPARATEURS_RX.split(label).filter(|m| est_un_mot(m)).collect::<Vec<_>>().join(" ")
}

/// Date de l'achat pour une carte, sinon date de débit (`purchase_date`).
pub fn purchase_date(label: &str, debit: NaiveDate) -> NaiveDate {
    let Some(c) = CARD_RX.captures(label) else {
        if moyen(None, label) != "carte" {
            return debit;
        }
        let nom = sans_debut(label);
        let debut = &label[..label.len() - nom.len()];
        return date_lue(debut, true, debit).or_else(|| date_lue(nom, false, debit)).unwrap_or(debit);
    };
    let (Ok(jour), Ok(mois)) = (c[1].parse::<u32>(), c[2].parse::<u32>()) else {
        return debit; // chiffres non ASCII : impossible sur un libellé normalisé
    };
    for annee in [debit.year(), debit.year() - 1] {
        if annee < 1 {
            continue; // datetime.MINYEAR
        }
        if let Some(d) = NaiveDate::from_ymd_opt(annee, mois, jour)
            && d <= debit
        {
            return d;
        }
    }
    debit
}

/// Date d'achat possible lue dans une partie du libellé : la dernière qui porte une année, sinon la dernière.
/// Sans séparateur (« 041226 »), elle ne compte que devant le nom ou en dernier mot : ailleurs, c'est un numéro.
fn date_lue(s: &str, devant_le_nom: bool, debit: NaiveDate) -> Option<NaiveDate> {
    let possibles = DATE_RX.captures_iter(s).filter_map(|c| {
        let nombre = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<i32>().ok());
        let annee = nombre(4).map(|a| if a < 100 { 2000 + a } else { a });
        let dernier_mot = c.get(0).is_some_and(|m| m.end() == s.len());
        if c[2].is_empty() && (annee.is_none() || !(devant_le_nom || dernier_mot)) {
            return None;
        }
        let (jour, mois) = (nombre(1)? as u32, nombre(3)? as u32);
        let annees = annee.map_or([debit.year(), debit.year() - 1], |a| [a, a]);
        let date = annees.into_iter().filter_map(|a| NaiveDate::from_ymd_opt(a, mois, jour));
        let date = date.into_iter().find(|&d| (0..=JOURS_ACHAT_DEBIT_MAX).contains(&(debit - d).num_days()))?;
        Some((annee.is_some(), date))
    });
    possibles.max_by_key(|&(avec_annee, _)| avec_annee).map(|(_, date)| date)
}

fn jours_du_mois(annee: i32, mois: u32) -> u32 {
    let (a, m) = if mois == 12 { (annee + 1, 1) } else { (annee, mois + 1) };
    NaiveDate::from_ymd_opt(a, m, 1).and_then(|d| d.pred_opt()).map_or(31, |d| d.day())
}

/// Même jour le mois suivant, ramené au dernier jour du mois si besoin (`add_month`).
pub fn add_month(d: NaiveDate) -> NaiveDate {
    let (a, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
    NaiveDate::from_ymd_opt(a, m, d.day().min(jours_du_mois(a, m))).expect("date valide")
}

/// `AAAA-MM`.
pub fn month_key(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

/// `AAAA-MM-JJ`.
pub(crate) fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// `date.fromisoformat` (Python 3.9) : exactement `AAAA-MM-JJ`.
pub(crate) fn date_iso(s: &str) -> Option<NaiveDate> {
    let b = s.as_bytes();
    let forme = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    if !forme {
        return None;
    }
    let annee: i32 = s[0..4].parse().ok()?;
    if annee < 1 {
        return None;
    }
    NaiveDate::from_ymd_opt(annee, s[5..7].parse().ok()?, s[8..10].parse().ok()?)
}

/// Texte d'un montant en centimes, sans passer par un flottant (`cents`).
///
/// Comme `Decimal(...)` : espaces (et U+202F) retirés, virgule → point, blancs aux bords ignorés,
/// tirets bas ignorés, puis × 100 arrondi au pair. `None` si le texte n'est pas un nombre.
/// Écart volontaire : là où Python plante (NaN, infini, dépassement, chiffres non ASCII), on renvoie `None`.
pub fn cents(text: &str) -> Option<i64> {
    let s = text.replace([' ', '\u{202f}'], "").replace(',', ".");
    let s: String = py_strip(&s).chars().filter(|&c| c != '_').collect();
    let (negatif, corps) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, &s[..]),
    };
    let (mantisse, exposant) = match corps.find(['e', 'E']) {
        Some(i) => (&corps[..i], Some(&corps[i + 1..])),
        None => (corps, None),
    };
    let (entier, fraction) = match mantisse.find('.') {
        Some(i) => (&mantisse[..i], &mantisse[i + 1..]),
        None => (mantisse, ""),
    };
    let chiffres = |t: &str| t.bytes().all(|c| c.is_ascii_digit());
    if (entier.is_empty() && fraction.is_empty()) || !chiffres(entier) || !chiffres(fraction) {
        return None;
    }
    let mut exp: i64 = match exposant {
        None => 0,
        Some(e) => {
            let sans_signe = e.strip_prefix(['+', '-']).unwrap_or(e);
            if sans_signe.is_empty() || !chiffres(sans_signe) {
                return None;
            }
            e.parse().ok()?
        }
    };
    let coef = format!("{entier}{fraction}");
    let coef = coef.trim_start_matches('0');
    if coef.is_empty() {
        return Some(0);
    }
    exp = exp.checked_sub(fraction.len() as i64)?.checked_add(2)?; // × 100
    let valeur: i128 = if exp >= 0 {
        if coef.len() as i64 + exp > 30 {
            return None;
        }
        coef.parse::<i128>().ok()? * 10i128.pow(exp as u32)
    } else {
        let decale = usize::try_from(-exp).ok()?;
        if decale > coef.len() {
            return Some(0); // moins d'un demi-centime
        }
        if coef.len() > 30 + decale {
            return None;
        }
        let complet = format!("{}{coef}", "0".repeat((decale + 1).saturating_sub(coef.len())));
        let (tete, reste) = complet.split_at(complet.len() - decale);
        let tete: i128 = tete.parse().ok()?;
        let premier = reste.as_bytes()[0];
        let suite_nulle = reste[1..].bytes().all(|c| c == b'0');
        let monte = premier > b'5' || (premier == b'5' && (!suite_nulle || tete % 2 == 1));
        tete + i128::from(monte)
    };
    i64::try_from(if negatif { -valeur } else { valeur }).ok()
}

/// `round(cts / 100, 2)`. Pour |cts| < 2^43 (≈ 88 milliards d'euros), la division IEEE donne déjà
/// le flottant le plus proche de cts/100, que `round(…, 2)` rend inchangé.
pub fn euros(cts: i64) -> f64 {
    cts as f64 / 100.0
}

/// `round(x)` de Python sur un flottant : arrondi au pair.
pub(crate) fn py_round(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// `str.title()` de Python : majuscule après un caractère non « casé », minuscule sinon.
pub fn title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut precedent_case = false;
    for c in s.chars() {
        if precedent_case {
            out.extend(c.to_lowercase());
        } else {
            out.extend(c.to_uppercase());
        }
        precedent_case = c.is_uppercase() || c.is_lowercase();
    }
    out
}
