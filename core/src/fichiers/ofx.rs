//! Relevés OFX (SGML 1.x sans balises fermantes, XML 2.x, et donc QFX) et QIF.

use std::collections::{HashMap, HashSet};
use std::mem;

use anyhow::Result;
use chrono::NaiveDate;

use super::{
    MONTANT_MAX, Operation, Releve, alnum, dater_solde, en_euros, est_solde, jour, mois_devant, montant, plusieurs_comptes,
    reunir,
};
use crate::libelle::cents;

/// Champs d'une opération OFX.
type Champs = HashMap<String, String>;

pub(super) fn lire_ofx(texte: &str) -> Result<Releve> {
    let mut comptes: Vec<Releve> = Vec::new();
    let mut r = Releve::default();
    let mut op: Option<Champs> = None;
    let (mut banque, mut comptable) = (None, false);
    // une balise, puis sa valeur jusqu'à la suivante : fermée ou non, elle se lit pareil
    for morceau in texte.split('<').skip(1) {
        let Some((balise, valeur)) = morceau.split_once('>') else { continue };
        let balise = balise.trim().to_ascii_uppercase();
        let valeur = entites(valeur.trim());
        match balise.as_str() {
            "STMTRS" | "CCSTMTRS" => {
                r = Releve { type_compte: (balise == "CCSTMTRS").then_some("CARD"), ..Default::default() };
            }
            "/STMTRS" | "/CCSTMTRS" => comptes.push(mem::take(&mut r)),
            "STMTTRN" | "/STMTTRN" | "/BANKTRANLIST" => {
                if let Some(champs) = op.take() {
                    ajouter(&mut r, &champs);
                }
                op = (balise == "STMTTRN").then(HashMap::new);
            }
            _ if op.is_some() => {
                op.get_or_insert_default().entry(balise).or_insert(valeur);
            }
            "ORG" if valeur.chars().filter(|c| c.is_alphabetic()).count() > 2 => banque = Some(valeur),
            "CURDEF" if !en_euros(&valeur) => r.devise = Some(valeur),
            "ACCTID" if !valeur.is_empty() => r.numero = Some(alnum(&valeur)),
            "ACCTTYPE" => {
                r.type_compte = match valeur.to_ascii_uppercase().as_str() {
                    "CHECKING" => Some("CHECKING"),
                    "SAVINGS" | "MONEYMRKT" | "CD" => Some("SAVINGS"),
                    _ => r.type_compte,
                }
            }
            "LEDGERBAL" => comptable = true,
            "/LEDGERBAL" | "AVAILBAL" => comptable = false,
            "BALAMT" if comptable => r.solde = somme(&valeur),
            "DTASOF" if comptable => r.solde_au = date(&valeur),
            _ => {}
        }
    }
    comptes.push(r); // d'un fichier sans balise fermante
    for c in comptes.iter_mut().filter(|c| c.devise.is_some()) {
        c.illisibles += mem::take(&mut c.operations).len();
        c.solde = None;
    }
    let pleins = |c: &Releve| c.operations.len() + c.illisibles > 0;
    if comptes.iter().filter(|c| pleins(c)).map(|c| &c.numero).collect::<HashSet<_>>().len() > 1 {
        return Err(plusieurs_comptes());
    }
    // un même compte peut revenir, une période après l'autre
    let mut pleins = comptes.into_iter().filter(pleins);
    let mut r = pleins.next().unwrap_or_default();
    for suite in pleins {
        r.operations.extend(suite.operations);
        r.illisibles += suite.illisibles;
        if suite.solde.is_some() && suite.solde_au >= r.solde_au {
            (r.solde, r.solde_au) = (suite.solde, suite.solde_au);
        }
    }
    r.banque = banque;
    dater_solde(&mut r);
    Ok(r)
}

fn ajouter(r: &mut Releve, champs: &Champs) {
    let c = |cle: &str| champs.get(cle).map_or("", String::as_str);
    let achat = date(c("DTUSER"));
    // <CURRENCY> : montant dans la devise de l'achat ; <ORIGCURRENCY> : déjà converti dans celle du compte
    let euros = !champs.contains_key("CURRENCY") || en_euros(c("CURSYM"));
    let mut libelle = reunir([c("NAME"), c("MEMO")].into_iter());
    if libelle.is_empty() && !c("CHECKNUM").is_empty() {
        libelle = format!("CHEQUE {}", c("CHECKNUM"));
    }
    match (date(c("DTPOSTED")).or(achat), somme(c("TRNAMT"))) {
        (Some(date), Some(cts)) if euros => r.operations.push(Operation { date, achat, valeur: None, cts, libelle }),
        _ => r.illisibles += 1,
    }
}

/// « 20261112120000.000[+1:CET] » : seul le jour compte.
fn date(valeur: &str) -> Option<NaiveDate> {
    jour(valeur.get(..8)?, false)
}

/// Pas de séparateur de milliers en OFX : « 100.000 » fait cent.
fn somme(valeur: &str) -> Option<i64> {
    cents(valeur).filter(|c| c.abs() <= MONTANT_MAX).or_else(|| montant(valeur, None))
}

/// « &amp; », « &#233; »… Un « & » seul, fréquent dans les libellés, reste tel quel.
fn entites(texte: &str) -> String {
    let (mut sortie, mut reste) = (String::new(), texte);
    while let Some(i) = reste.find('&') {
        sortie += &reste[..i];
        reste = &reste[i + 1..];
        let lue = reste.split_once(';').and_then(|(code, suite)| {
            let c = match code {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                _ => {
                    let n = code.strip_prefix('#')?;
                    let hexa = n.strip_prefix(['x', 'X']).map(|h| u32::from_str_radix(h, 16));
                    char::from_u32(hexa.unwrap_or_else(|| n.parse()).ok()?)?
                }
            };
            Some((c, suite))
        });
        match lue {
            Some((c, suite)) => {
                sortie.push(c);
                reste = suite;
            }
            None => sortie.push('&'),
        }
    }
    sortie + reste
}

pub(super) fn lire_qif(texte: &str) -> Result<Releve> {
    let mut r = Releve::default();
    let mut brutes: Vec<HashMap<char, &str>> = Vec::new();
    let mut champs: HashMap<char, &str> = HashMap::new();
    let (mut section, mut compte, mut comptes) = ("BANK".to_string(), "", HashSet::new());
    for ligne in texte.lines().map(str::trim).filter(|l| !l.is_empty()).chain(["^"]) {
        if let Some(titre) = ligne.strip_prefix('!') {
            let titre = titre.to_ascii_uppercase();
            section = titre.strip_prefix("TYPE:").unwrap_or(&titre).trim().to_string();
            champs.clear();
        } else if ligne == "^" {
            let champs = mem::take(&mut champs);
            match section.as_str() {
                "ACCOUNT" => compte = champs.get(&'N').copied().unwrap_or_default(),
                "BANK" | "CCARD" | "CASH" | "OTH A" | "OTH L" if !champs.is_empty() => {
                    comptes.insert(compte);
                    r.type_compte = match section.as_str() {
                        "BANK" => Some("CHECKING"),
                        "CCARD" => Some("CARD"),
                        _ => None,
                    };
                    brutes.push(champs);
                }
                _ => {} // catégories, titres : pas des opérations de compte
            }
        } else if let Some(cle) = ligne.chars().next() {
            champs.entry(cle).or_insert(ligne[cle.len_utf8()..].trim());
        }
    }
    if comptes.len() > 1 {
        return Err(plusieurs_comptes());
    }
    let champ = |o: &HashMap<char, &str>, cle: char| o.get(&cle).copied().unwrap_or_default().to_string();
    let dates: Vec<String> = brutes.iter().map(|o| champ(o, 'D').replace(' ', "")).collect(); // « 1/ 2'26 »
    let mois_devant = mois_devant(dates.iter().map(String::as_str));
    for (o, date) in brutes.iter().zip(&dates) {
        let mut libelle = reunir([champ(o, 'P'), champ(o, 'M')].iter().map(String::as_str));
        if libelle.is_empty() && !champ(o, 'N').is_empty() {
            libelle = format!("CHEQUE {}", champ(o, 'N'));
        }
        if est_solde(&libelle) {
            continue; // solde de départ
        }
        match (jour(date, mois_devant), montant(&champ(o, 'T'), None).or_else(|| montant(&champ(o, 'U'), None))) {
            (Some(date), Some(cts)) => r.operations.push(Operation { date, achat: None, valeur: None, cts, libelle }),
            _ => r.illisibles += 1,
        }
    }
    Ok(r)
}
