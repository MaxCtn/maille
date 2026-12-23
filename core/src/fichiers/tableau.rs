//! Relevés CSV. Chaque banque a le sien : les noms des colonnes disent à quoi elles servent, sinon leur contenu ; à
//! défaut, la personne le dit elle-même (`Correspondance`).

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use anyhow::{Result, bail};
use chrono::NaiveDate;
use regex::Regex;

use super::{
    APERCU, Correspondance, Operation, QUOI_PRENDRE, Releve, alnum, dater_solde, en_euros, est_solde, jour, mois_devant,
    montant, plusieurs_comptes, reunir,
};
use crate::banque::exports::espaces_reduits;
use crate::libelle::norm;

/// Lignes où chercher l'en-tête : des banques écrivent avant lui le compte, le solde, la période.
const PREAMBULE: usize = 100;
/// Lignes lues pour reconnaître le séparateur, ou des colonnes sans nom.
const ECHANTILLON: usize = 300;

const REVOLUT: &str = "Revolut";
const TRADE_REPUBLIC: &str = "Trade Republic";

// ---------- noms des colonnes ----------
// Réduits par `nom`, du meilleur au moins bon pour chaque rôle.

const DATES: &[&str] = &[
    "DATE COMPTABILISATION",
    "DATE COMPTABLE",
    "DATE ECRITURE",
    "BOOKING DATE",
    "POSTING DATE",
    "COMPLETED DATE",
    "DATE FIN",
    "DATE",
    "DATE OPERATION",
    "DATEOP",
    "DATE TRANSACTION",
    "TRANSACTION DATE",
    "DATETIME",
    "DATE VALEUR",
    "VALUE DATE",
    "DATE DEBUT",
    "STARTED DATE",
];
const ACHATS: &[&str] =
    &["DATE OPERATION", "DATE ACHAT", "DATE TRANSACTION", "TRANSACTION DATE", "DATE DEBUT", "STARTED DATE"];
const VALEURS: &[&str] = &["DATE VALEUR", "DATEVAL", "VALUE DATE"];
/// PayPal donne le brut, les frais et le net.
const MONTANTS: &[&str] =
    &["NET", "MONTANT", "AMOUNT", "MONTANT OPERATION", "MONTANT TRANSACTION", "TRANSACTION AMOUNT"];
const DEBITS: &[&str] = &["DEBIT", "MONTANT DEBIT", "DEBIT AMOUNT", "MONEY OUT", "PAID OUT"];
const CREDITS: &[&str] = &["CREDIT", "MONTANT CREDIT", "CREDIT AMOUNT", "MONEY IN", "PAID IN"];
const SOLDES: &[&str] = &["SOLDE", "BALANCE", "RUNNING BALANCE", "ACCOUNTBALANCE"];
const LIBELLES: &[&str] = &[
    "LIBELLE OPERATION",
    "LIBELLE",
    "LIBELLE SIMPLIFIE",
    "LABEL",
    "DESCRIPTION",
    "NATURE OPERATION",
    "NATURE",
    "INTITULE",
    "OPERATION",
    "COMMUNICATION",
    "DETAILS",
    "DETAIL",
    "MOTIF",
    "PARTNER NAME",
    "PAYEE",
    "BENEFICIAIRE",
    "NAME",
    "NOM",
];
/// Ajoutés au libellé quand ils en disent plus.
const COMPLEMENTS: &[&str] = &[
    "NAME",
    "DETAIL ECRITURE",
    "INFORMATIONS COMPLEMENTAIRES",
    "COUNTERPARTY NAME",
    "PAYMENT REFERENCE",
    "REFERENCE PAIEMENT",
];
const NATURES: &[&str] = &["TYPE OPERATION", "TYPE TRANSACTION", "TRANSACTION TYPE", "TYPE"];
const NUMEROS: &[&str] = &["NUMERO COMPTE", "N COMPTE", "ACCOUNTNUM", "ACCOUNT NUMBER"];
/// Le numéro de compte est alors celui de l'autre partie.
const TIERS: &[&str] = &["PARTNER NAME", "PAYEE", "BENEFICIAIRE", "COUNTERPARTY NAME"];

/// Colonnes qu'on ne trouve ensemble que dans les relevés d'une banque.
const BANQUES: &[(&str, &[&str])] = &[
    ("BoursoBank", &["LIBELLE SUGGERE", "LIBELLE COMPTE"]),
    ("BoursoBank", &["DATEOP", "ACCOUNTNUM"]),
    ("Crédit Agricole", &["DATE", "LIBELLE", "DEBIT EUROS", "CREDIT EUROS"]),
    ("Société Générale", &["DETAIL ECRITURE", "MONTANT OPERATION"]),
    ("Société Générale", &["NATURE OPERATION", "LIBELLE INTERBANCAIRE"]),
    ("Caisse d'Épargne", &["DATE COMPTABILISATION", "LIBELLE SIMPLIFIE"]),
    ("Banque Populaire", &["DATE COMPTABLE", "LIBELLE SIMPLIFIE"]),
    ("La Banque Postale", &["DATE", "LIBELLE", "MONTANT EUROS"]),
    (REVOLUT, &["PRODUCT", "STARTED DATE", "COMPLETED DATE"]),
    (REVOLUT, &["PRODUIT", "DATE DEBUT", "DATE FIN"]),
    ("N26", &["PARTNER NAME", "PARTNER IBAN"]),
    ("N26", &["MONTANT DEVISE ETRANGERE", "TAUX CONVERSION"]),
    ("N26", &["AMOUNT FOREIGN CURRENCY", "EXCHANGE RATE"]),
    (TRADE_REPUBLIC, &["ASSET CLASS", "COUNTERPARTY IBAN"]),
    ("PayPal", &["TIMEZONE", "GROSS", "NET"]),
    ("PayPal", &["FUSEAU HORAIRE", "NET"]),
];
/// En-tête de Fortuneo, à la casse près : les mêmes colonnes existent ailleurs.
const FORTUNEO: [&str; 6] = ["Date opération", "Date valeur", "libellé", "Débit", "Crédit", ""];

/// Débuts d'états qui disent qu'une opération n'a pas eu lieu, ou pas encore.
const SANS_EFFET: [&str; 14] = [
    "PENDING", "EN ATTENTE", "EN COURS", "REVERTED", "ANNUL", "CANCEL", "DECLINED", "DENIED", "REFUS", "REJET", "FAILED",
    "ECHOU", "ECHEC", "EXPIR",
];

/// « Montant de l'opération » -> « MONTANT OPERATION ».
fn nom(colonne: &str) -> String {
    const OUTILS: [&str; 9] = ["DE", "DU", "DES", "D", "LA", "LE", "LES", "L", "EN"];
    let n = norm(colonne);
    let mots = n.split(|c: char| !c.is_ascii_alphanumeric()).filter(|m| !m.is_empty() && !OUTILS.contains(m));
    mots.collect::<Vec<_>>().join(" ")
}

/// Ce à quoi servent les colonnes d'un fichier.
#[derive(Debug, Default)]
struct Roles {
    colonnes: Correspondance,
    valeur: Option<usize>,
    /// Frais et taxes écrits à part, et leur sens : à ajouter (1) ou à retirer (-1).
    annexes: Vec<(usize, i64)>,
    devise: Option<usize>,
    etat: Option<usize>,
    solde: Option<usize>,
    numero: Option<usize>,
    /// Nom du compte.
    intitule: Option<usize>,
    /// Type d'opération : sert de libellé quand il manque.
    nature: Option<usize>,
    /// Revolut : compte courant, épargne… chacun a son solde.
    produit: Option<usize>,
    banque: Option<&'static str>,
}

impl Roles {
    /// D'après les noms des colonnes. `None` : ils ne disent pas où sont la date et le montant.
    fn des_noms(entete: &[String]) -> Option<Self> {
        let noms: Vec<String> = entete.iter().map(|c| nom(c)).collect();
        let sans_devise = |n: &str| n.strip_suffix(" EUROS").or(n.strip_suffix(" EUR")).unwrap_or(n).to_string();
        let courts: Vec<String> = noms.iter().map(|n| sans_devise(n)).collect();
        let trouver = |voulus: &[&str]| voulus.iter().find_map(|v| courts.iter().position(|n| n == v));

        let date = trouver(DATES)?;
        let (mut montant, mut debit, mut credit) = (trouver(MONTANTS), trouver(DEBITS), trouver(CREDITS));
        let mut solde = trouver(SOLDES);
        if debit.is_some() && credit.is_some() {
            montant = None;
        } else if montant.is_some() {
            (debit, credit) = (None, None);
        } else if debit.is_none() && credit.is_none() {
            // BoursoBank nomme « Solde » deux colonnes : le montant de l'opération, puis le solde du compte
            let second = courts.iter().rposition(|n| n == "SOLDE").filter(|i| Some(*i) != solde)?;
            montant = solde.replace(second);
        }
        let mut libelle: Vec<usize> = Vec::new();
        for i in trouver(LIBELLES).into_iter().chain(COMPLEMENTS.iter().filter_map(|c| trouver(&[c]))) {
            if !libelle.contains(&i) {
                libelle.push(i);
            }
        }
        let banque = if entete.iter().eq(FORTUNEO) {
            Some("Fortuneo")
        } else {
            let a = |voulus: &[&str]| voulus.iter().all(|v| noms.iter().any(|n| n == v));
            BANQUES.iter().find(|(_, colonnes)| a(colonnes)).map(|(banque, _)| *banque)
        };
        let annexes = match banque {
            Some(REVOLUT) => trouver(&["FEE", "FRAIS"]).map(|i| (i, -1)).into_iter().collect(),
            Some(TRADE_REPUBLIC) => [trouver(&["FEE"]), trouver(&["TAX"])].into_iter().flatten().map(|i| (i, 1)).collect(),
            _ => Vec::new(),
        };
        let date_operation = trouver(ACHATS).filter(|i| *i != date);
        Some(Roles {
            colonnes: Correspondance { date, libelle, montant, debit, credit, date_operation },
            valeur: trouver(VALEURS),
            annexes,
            devise: trouver(&["DEVISE", "CURRENCY", "MONNAIE"]),
            etat: trouver(&["ETAT", "STATE", "STATUT", "STATUS"]),
            solde,
            numero: trouver(NUMEROS).filter(|_| trouver(TIERS).is_none()),
            intitule: trouver(&["LIBELLE COMPTE", "ACCOUNTLABEL"]),
            nature: trouver(NATURES),
            produit: trouver(&["PRODUCT", "PRODUIT"]).filter(|_| banque == Some(REVOLUT)),
            banque,
        })
    }

    /// D'après le contenu, quand aucun nom n'aide : une seule colonne peut être le montant, et elle a des sorties
    /// (sinon, rien ne dit si ce sont des dépenses). `None` : à la personne de choisir.
    fn du_contenu(lignes: &[Vec<String>], largeur: usize) -> Option<Self> {
        let lignes = &lignes[..lignes.len().min(ECHANTILLON)];
        let dates = |c: usize| lignes.iter().filter(|l| est_date(cellule(l, c))).count();
        let date = (0..largeur).rev().max_by_key(|c| dates(*c)).filter(|c| dates(*c) > 0)?;
        let ops: Vec<&Vec<String>> = lignes.iter().filter(|l| est_date(cellule(l, date))).collect();

        let lus = |c: usize| ops.iter().filter_map(move |l| montant(cellule(l, c), None));
        let est_montant = |c: &usize| {
            let precis = ops.iter().any(|l| cellule(l, *c).contains(['.', ',', '-', '+']));
            *c != date && precis && lus(*c).count() * 10 >= ops.len() * 9
        };
        let montants: Vec<usize> = (0..largeur).filter(est_montant).collect();
        let [m] = montants[..] else { return None };
        let lcl = date == 0 && m == 1 && ops.iter().any(|l| est_solde_lcl(l));
        if !lcl && lus(m).all(|cts| cts >= 0) {
            return None;
        }
        let libelle = if lcl { vec![4, 5] } else { textes(&ops, largeur, &[date, m]) };
        Some(Roles {
            colonnes: Correspondance { date, libelle, montant: Some(m), ..Default::default() },
            nature: lcl.then_some(2),
            banque: lcl.then_some("LCL"),
            ..Default::default()
        })
    }
}

/// LCL n'écrit pas d'en-tête : ses lignes de solde n'ont que la date, le montant et le numéro du compte.
fn est_solde_lcl(l: &[String]) -> bool {
    let vide = |c: usize| cellule(l, c).is_empty();
    vide(2) && vide(4) && vide(5) && cellule(l, 3).bytes().filter(u8::is_ascii_digit).count() >= 6
}

/// La colonne qui a le plus de texte, et celles qui la remplacent quand elle est vide (un libellé pour les débits, un
/// autre pour les crédits).
fn textes(lignes: &[&Vec<String>], largeur: usize, prises: &[usize]) -> Vec<usize> {
    let libres = || (0..largeur).filter(|c| !prises.contains(c));
    let taille = |c: usize| -> usize {
        lignes.iter().map(|l| cellule(l, c)).filter(|t| t.contains(char::is_alphabetic)).map(|t| t.chars().count()).sum()
    };
    let Some(premiere) = libres().rev().max_by_key(|c| taille(*c)).filter(|c| taille(*c) > 0) else {
        return Vec::new();
    };
    let releve = |c: &usize| {
        let deux = |l: &&Vec<String>| (!cellule(l, premiere).is_empty(), !cellule(l, *c).is_empty());
        taille(*c) > 0 && lignes.iter().all(|l| deux(l) != (true, true))
    };
    let autres: Vec<usize> = libres().filter(|c| *c != premiere).filter(releve).collect();
    [vec![premiere], autres].concat()
}

// ---------- lecture ----------

/// `choisie` : colonnes données par la personne ; `retenues` : celles qu'elle a déjà données, par en-tête (`cle`).
pub(super) fn lire(
    texte: &str,
    choisie: Option<&Correspondance>,
    retenues: &BTreeMap<String, Correspondance>,
) -> Result<Releve> {
    let (lignes, separateur) = decouper(texte);
    let largeur = lignes.iter().map(Vec::len).max().unwrap_or(0);
    if largeur < 3 {
        bail!("Aucune opération trouvée dans ce fichier. {QUOI_PRENDRE}");
    }
    let nommee = lignes.iter().take(PREAMBULE).enumerate().find_map(|(i, l)| Some((i, Roles::des_noms(l)?)));
    let (entete, roles) = match nommee {
        Some((i, mut roles)) => {
            let ops: Vec<&Vec<String>> = lignes[i + 1..].iter().take(ECHANTILLON).collect();
            let c = &mut roles.colonnes;
            if c.libelle.is_empty() {
                let montants = [c.montant, c.debit, c.credit, roles.solde].into_iter().flatten();
                c.libelle = textes(&ops, largeur, &montants.chain([c.date]).collect::<Vec<_>>());
            }
            (Some(i), Some(roles))
        }
        None => {
            let entete = entete_muet(&lignes);
            (entete, Roles::du_contenu(&lignes[entete.map_or(0, |i| i + 1)..], largeur))
        }
    };
    let cle = entete.and_then(|i| cle(&lignes[i], separateur));
    let devinee = roles.as_ref().map(|r| r.colonnes.clone());
    if choisie.is_some_and(|c| !c.valable(largeur)) {
        bail!("Ces colonnes ne sont pas dans ce fichier. Choisis-les à nouveau.");
    }
    let retenue = cle.as_ref().and_then(|c| retenues.get(c)).filter(|c| c.valable(largeur));
    let colonnes = choisie.or(retenue).or(devinee.as_ref()).cloned();

    let debut = match (entete, &colonnes) {
        (Some(i), _) => i + 1,
        (None, Some(c)) => lignes.iter().position(|l| est_date(cellule(l, c.date))).unwrap_or(0),
        (None, None) => 0,
    };
    let (avant, suite) = lignes.split_at(debut);
    let mut r = Releve {
        colonnes: entete.map(|i| lignes[i].clone()).unwrap_or_default(),
        lignes: suite.iter().take(APERCU).cloned().collect(),
        correspondance: colonnes.clone(),
        cle,
        devinee,
        ..Default::default()
    };
    if let Some(colonnes) = colonnes {
        let roles = roles.unwrap_or_default();
        r.banque = roles.banque.map(String::from);
        preambule(&mut r, avant);
        operations(&mut r, suite, &colonnes, &roles)?;
        dater_solde(&mut r);
    }
    Ok(r)
}

impl Correspondance {
    fn valable(&self, largeur: usize) -> bool {
        let montants = [self.montant, self.debit, self.credit];
        let toutes = montants.iter().flatten().chain(&self.libelle).chain(&self.date_operation).chain([&self.date]);
        montants.iter().any(Option::is_some) && toutes.into_iter().all(|c| *c < largeur)
    }
}

/// Clé d'un en-tête dans `formats.json` : les noms de ses colonnes, réunis par le séparateur du fichier. Sans chiffres :
/// une date ou un numéro dans un nom changerait d'un relevé à l'autre.
fn cle(entete: &[String], separateur: char) -> Option<String> {
    let noms = entete.iter().map(|c| norm(&c.replace(|c: char| c.is_ascii_digit(), "")));
    Some(noms.collect::<Vec<_>>().join(&separateur.to_string())).filter(|c| c.contains(char::is_alphabetic))
}

/// En-tête dont les noms ne disent rien : la ligne qui précède la première opération, si elle n'a que des noms, un par
/// colonne.
fn entete_muet(lignes: &[Vec<String>]) -> Option<usize> {
    let premiere = lignes.iter().position(|l| est_operation(l))?;
    let entete = lignes[..premiere].last()?;
    let noms = entete.iter().filter(|c| !c.is_empty());
    let que_des_noms = noms.clone().all(|c| c.contains(char::is_alphabetic) && !est_date(c));
    (entete.len() == lignes[premiere].len() && noms.count() >= 3 && que_des_noms).then_some(premiere - 1)
}

/// Lit les lignes qui suivent l'en-tête.
fn operations(r: &mut Releve, lignes: &[Vec<String>], c: &Correspondance, roles: &Roles) -> Result<()> {
    let dates = [Some(c.date), c.date_operation, roles.valeur];
    let mois_devant = mois_devant(valeurs(lignes, &dates));
    let annexes: &[(usize, i64)] = if c.montant == roles.colonnes.montant { &roles.annexes } else { &[] };
    let montants: Vec<Option<usize>> =
        [c.montant, c.debit, c.credit].into_iter().chain(annexes.iter().map(|(i, _)| Some(*i))).collect();
    let decimale = decimale(valeurs(lignes, &montants));
    let decimale_solde = self::decimale(valeurs(lignes, &[roles.solde]));

    let lire_date = |l: &[String], colonne: Option<usize>| colonne.and_then(|i| jour(cellule(l, i), mois_devant));
    let lire_montant = |l: &[String], colonne: Option<usize>| colonne.and_then(|i| montant(cellule(l, i), decimale));
    let somme = |l: &[String]| -> Option<i64> {
        let (debit, credit) = (lire_montant(l, c.debit), lire_montant(l, c.credit));
        if debit.is_some() || credit.is_some() {
            return Some(credit.unwrap_or(0).abs() - debit.unwrap_or(0).abs());
        }
        // une annexe seule compte (Trade Republic : un prélèvement d'impôt sans montant)
        let annexe = |(i, sens): &(usize, i64)| Some(lire_montant(l, Some(*i))? * sens);
        let parties = [lire_montant(l, c.montant)].into_iter().chain(annexes.iter().map(annexe));
        let illisible = |i: &Option<usize>| !texte_de(l, *i).is_empty() && lire_montant(l, *i).is_none();
        if montants.iter().any(illisible) {
            return None;
        }
        parties.flatten().reduce(|a, b| a + b)
    };

    let mut soldes: Vec<(NaiveDate, &str, i64)> = Vec::new();
    let (mut numeros, mut produits) = (HashSet::new(), HashSet::new());
    for l in lignes {
        let achat = lire_date(l, c.date_operation);
        let valeur = lire_date(l, roles.valeur);
        let date = lire_date(l, Some(c.date)).or(achat).or(valeur);
        let cts = somme(l);
        if date.is_none() && cts.is_none() {
            continue; // en-tête répété, ligne de texte
        }
        if !faite(&norm(texte_de(l, roles.etat)), roles.banque) {
            continue;
        }
        let mut libelle = reunir(c.libelle.iter().map(|i| cellule(l, *i)));
        if let (Some(date), Some(cts), true) = (date, cts, est_solde(&libelle) || (roles.banque == Some("LCL") && est_solde_lcl(l))) {
            if !est_solde_de_depart(&libelle) {
                soldes.push((date, "", cts));
            }
            if libelle.is_empty() {
                numeros.insert(alnum(cellule(l, 3)));
            }
            continue;
        }
        if libelle.is_empty() {
            libelle = espaces_reduits(texte_de(l, roles.nature));
        }
        numeros.insert(alnum(texte_de(l, roles.numero)));
        produits.insert(texte_de(l, roles.produit));
        r.type_compte = r.type_compte.or_else(|| type_du(texte_de(l, roles.intitule)));

        let devise = texte_de(l, roles.devise);
        match (date, cts) {
            _ if !en_euros(devise) => {
                r.illisibles += 1;
                r.devise.get_or_insert_with(|| devise.to_uppercase());
            }
            (Some(date), Some(cts)) => {
                if let Some(solde) = roles.solde.and_then(|i| montant(cellule(l, i), decimale_solde)) {
                    soldes.push((date, cellule(l, c.date), solde));
                }
                r.operations.push(Operation { date, achat, valeur, cts, libelle });
            }
            (None, _) if pied(l) => {}
            // une ligne sans argent : un transfert de titres chez Trade Republic
            (Some(_), None) if !annexes.is_empty() && valeurs(std::slice::from_ref(l), &montants).all(str::is_empty) => {}
            _ => r.illisibles += 1,
        }
    }

    numeros.remove("");
    if numeros.len() > 1 {
        return Err(plusieurs_comptes());
    }
    r.numero = numeros.into_iter().next().or(r.numero.take());
    if produits.len() > 1 {
        (r.solde, r.solde_au) = (None, None);
        return Ok(());
    }
    // le plus récent ; le même jour, l'heure si elle est donnée, sinon le sens du fichier
    let recent = |s: &&(NaiveDate, &str, i64)| (s.0, s.1.to_string());
    let du_plus_recent = soldes.first().map(|s| s.0) >= soldes.last().map(|s| s.0);
    let dernier = if du_plus_recent { soldes.iter().rev().max_by_key(recent) } else { soldes.iter().max_by_key(recent) };
    if let Some((au, _, cts)) = dernier.filter(|s| r.solde_au.is_none_or(|connu| s.0 >= connu)) {
        (r.solde, r.solde_au) = (Some(*cts), Some(*au));
    }
    Ok(())
}

/// Vrai si l'opération a bien eu lieu.
fn faite(etat: &str, banque: Option<&str>) -> bool {
    if banque == Some(REVOLUT) {
        return etat.is_empty() || etat.starts_with("COMPLETED") || etat.starts_with("TERMINE");
    }
    !SANS_EFFET.iter().any(|e| etat.starts_with(e))
}

/// Ligne sans date en bas du tableau : un total ou un solde, pas une opération illisible.
fn pied(l: &[String]) -> bool {
    let premier = l.iter().find(|c| !c.is_empty()).map(|c| norm(c)).unwrap_or_default();
    premier.starts_with("TOTAL") || premier.starts_with("SOLDE") || premier.starts_with("SOUS-TOTAL")
}

fn est_solde_de_depart(texte: &str) -> bool {
    let n = norm(texte);
    ["INITIAL", "PRECEDENT", "ANTERIEUR", "ANCIEN", "OPENING"].iter().any(|m| n.contains(m))
}

// ---------- lignes avant l'en-tête ----------

static DATE_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:\d{4}-\d{2}-\d{2}|\d{1,2}[/.-]\d{1,2}[/.-]\d{2,4})\b").unwrap());
static NOMBRE_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[-+]? ?\d[\d .,]*").unwrap());
static EPARGNE_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:LIVRET|EPARGNE|LDDS?|LEP|PEL|CEL)\b").unwrap());
static COURANT_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:CHEQUES?|COURANT|DEPOT|CCP)\b").unwrap());

/// Ce que ces lignes disent du compte : son numéro, son type, son solde.
fn preambule(r: &mut Releve, lignes: &[Vec<String>]) {
    let mut seule = None;
    for l in lignes {
        let texte = l.join(" ");
        if r.solde.is_none()
            && let Some((cts, au)) = solde_annonce(&texte)
        {
            (r.solde, r.solde_au) = (Some(cts), au);
        }
        if r.numero.is_none() && norm(&texte).contains("COMPTE") {
            let mots = texte.split(|c: char| !c.is_ascii_alphanumeric());
            let numeros = mots.filter(|m| m.bytes().filter(u8::is_ascii_digit).count() >= 6);
            r.numero = numeros.max_by_key(|m| m.len()).map(alnum);
        }
        r.type_compte = r.type_compte.or_else(|| type_du(&texte));
        if nom(cellule(l, 0)) == "DATE" {
            seule = seule.or_else(|| jour(cellule(l, 1), false)); // La Banque Postale : « Date;12/11/2026 »
        }
    }
    if r.solde.is_some() {
        r.solde_au = r.solde_au.or(seule);
    }
}

/// « Solde au 12/11/2026 1 234,56 € » : le montant, et sa date si elle y est.
fn solde_annonce(texte: &str) -> Option<(i64, Option<NaiveDate>)> {
    let n = norm(texte);
    if !n.contains("SOLDE") || n.contains("FRANCS") || est_solde_de_depart(&n) {
        return None;
    }
    let au = DATE_RX.find_iter(texte).last().and_then(|d| jour(d.as_str(), false));
    let sans_date = DATE_RX.replace_all(texte, "|").replace('−', "-");
    let cts = montant(NOMBRE_RX.find_iter(&sans_date).last()?.as_str(), None)?;
    Some((if n.contains("DEBITEUR") { -cts.abs() } else { cts }, au))
}

fn type_du(intitule: &str) -> Option<&'static str> {
    let n = norm(intitule).replace("CAISSE D'EPARGNE", "");
    if EPARGNE_RX.is_match(&n) {
        Some("SAVINGS")
    } else {
        COURANT_RX.is_match(&n).then_some("CHECKING")
    }
}

// ---------- découpage ----------

/// Lignes du fichier, cellules nettoyées, et son séparateur : celui qui fait apparaître le plus d'opérations.
fn decouper(texte: &str) -> (Vec<Vec<String>>, char) {
    let operations = |lignes: &[Vec<String>]| lignes.iter().filter(|l| est_operation(l)).count();
    let pleines = texte.lines().filter(|l| !l.trim().is_empty()).count();
    let lire = |separateur: char, max: usize| {
        let lues = lignes(texte, separateur, true, max);
        // un guillemet jamais refermé avale la suite du fichier : on retrouve alors plus d'opérations sans les guillemets
        if lues.len() < pleines.min(max) && texte.contains('"') {
            let sans = lignes(texte, separateur, false, max);
            if operations(&sans) > operations(&lues) {
                return sans;
            }
        }
        lues
    };
    let essai = |separateur: &char| {
        let lues = lire(*separateur, ECHANTILLON);
        (operations(&lues), lues.iter().map(Vec::len).sum::<usize>())
    };
    let separateur = [',', '\t', ';'].into_iter().max_by_key(essai).unwrap_or(';');
    (lire(separateur, usize::MAX), separateur)
}

fn lignes(texte: &str, separateur: char, guillemets: bool, max: usize) -> Vec<Vec<String>> {
    let mut lecteur = csv::ReaderBuilder::new()
        .delimiter(separateur as u8)
        .quoting(guillemets)
        .has_headers(false)
        .flexible(true)
        .from_reader(texte.as_bytes());
    let lignes = lecteur.records().flatten().map(|l| l.iter().map(nettoyer).collect::<Vec<_>>());
    lignes.filter(|l| l.iter().any(|c| !c.is_empty())).take(max).collect()
}

/// Cellule sur une ligne, sans les marques d'un tableur (`="0123"`).
fn nettoyer(cellule: &str) -> String {
    let c = espaces_reduits(cellule);
    let c = c.strip_prefix('=').filter(|r| r.starts_with('"')).unwrap_or(&c);
    c.strip_prefix('"').and_then(|r| r.strip_suffix('"')).unwrap_or(c).trim().to_string()
}

fn cellule(l: &[String], colonne: usize) -> &str {
    l.get(colonne).map_or("", String::as_str)
}

fn texte_de(l: &[String], colonne: Option<usize>) -> &str {
    colonne.map_or("", |c| cellule(l, c))
}

fn valeurs<'a>(lignes: &'a [Vec<String>], colonnes: &'a [Option<usize>]) -> impl Iterator<Item = &'a str> {
    lignes.iter().flat_map(move |l| colonnes.iter().flatten().map(move |c| cellule(l, *c)))
}

fn est_date(cellule: &str) -> bool {
    jour(cellule, false).or_else(|| jour(cellule, true)).is_some()
}

/// Vrai si une cellule est une date, et une autre un montant.
fn est_operation(l: &[String]) -> bool {
    l.iter().any(|c| est_date(c)) && l.iter().any(|c| montant(c, None).is_some() && !est_date(c))
}

/// Signe décimal que ces montants prouvent : suivi d'un, de deux ou de plus de trois chiffres.
fn decimale<'a>(mut montants: impl Iterator<Item = &'a str>) -> Option<char> {
    montants.find_map(|m| {
        let i = m.rfind(['.', ','])?;
        let chiffres = m[i + 1..].bytes().take_while(u8::is_ascii_digit).count();
        (!matches!(chiffres, 0 | 3)).then(|| m[i..].chars().next())?
    })
}
