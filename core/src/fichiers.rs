//! Import d'un relevé téléchargé sur le site de la banque (CSV, OFX, QIF), pour qui ne veut rien connecter.
//!
//! Le format se reconnaît au contenu, jamais au nom du fichier. Les opérations rejoignent l'export du jour, comme celles
//! des banques connectées : un fichier ré-importé, ou qui chevauche ce que Maille a déjà, n'ajoute aucun doublon.

mod ofx;
mod tableau;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Result, anyhow, bail};
use chrono::{Datelike, Days, NaiveDate};
use encoding_rs::{Encoding, ISO_8859_15, WINDOWS_1252};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::banque::exports::{Exports, LigneCompte, LigneOp, espaces_reduits, montant_fr};
use crate::banque::{arrete_carte, debit_carte, empreinte};
use crate::base::creer_dossier;
use crate::comptes::{self, nom_affiche};
use crate::conseiller::fil::ecrire_prive;
use crate::libelle::{cents, date_iso, est_espace, euros, iso, norm, py_round};

const TAILLE_MAX: usize = 20 * 1024 * 1024;
const LIGNES_MAX: usize = 200_000;
/// 10 milliards d'euros, en centimes : au-delà ce n'est plus un montant, mais un numéro.
const MONTANT_MAX: i64 = 1_000_000_000_000;
/// Lignes montrées dans l'aperçu.
const APERCU: usize = 8;
const QUOI_PRENDRE: &str = "Sur le site de ta banque, télécharge tes opérations en OFX ou en CSV.";
/// Colonnes choisies à la main, par en-tête de fichier.
const FORMATS: &str = "formats.json";

// ---------- contrat avec l'interface ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Csv,
    Ofx,
    Qif,
}

/// À quoi servent les colonnes d'un CSV, numérotées à partir de 0.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Correspondance {
    /// Jour où l'opération passe sur le compte.
    pub date: usize,
    /// Réunies dans cet ordre.
    pub libelle: Vec<usize>,
    /// Montant signé.
    pub montant: Option<usize>,
    /// Toujours une sortie, écrite en positif ou en négatif.
    pub debit: Option<usize>,
    /// Toujours une entrée.
    pub credit: Option<usize>,
    /// Jour de l'achat.
    pub date_operation: Option<usize>,
}

/// Une opération telle que Maille l'a comprise.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OperationLue {
    /// AAAA-MM-JJ
    pub date: String,
    pub libelle: String,
    pub montant: f64,
}

/// Ce que Maille comprend d'un fichier, avant de l'importer.
#[derive(Debug, Clone, Serialize)]
pub struct Apercu {
    pub format: Format,
    pub banque: Option<String>,
    /// En-tête du CSV, vide s'il n'en a pas.
    pub colonnes: Vec<String>,
    /// Premières lignes du CSV, telles quelles.
    pub lignes: Vec<Vec<String>>,
    /// `None` : CSV inconnu, à la personne de dire à quoi sert chaque colonne.
    pub correspondance: Option<Correspondance>,
    /// Les premières opérations.
    pub operations: Vec<OperationLue>,
    pub nb: usize,
    pub illisibles: usize,
    pub du: Option<String>,
    pub au: Option<String>,
    /// Quatre derniers caractères du numéro de compte.
    pub compte: Option<String>,
    pub type_compte: Option<String>,
    pub solde: Option<f64>,
    pub solde_au: Option<String>,
}

/// Où ranger le relevé.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Cible {
    /// Compte existant ; `None` : un nouveau.
    pub compte_id: Option<String>,
    pub nom: String,
    /// CHECKING, SAVINGS ou CARD.
    pub type_compte: String,
    pub banque: String,
    pub solde: Option<f64>,
    /// AAAA-MM-JJ ; `None` : aujourd'hui.
    pub solde_au: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BilanFichier {
    pub ajoutees: usize,
    pub deja_la: usize,
    pub illisibles: usize,
    /// Compte où les opérations ont été rangées.
    pub compte_id: String,
}

/// Lit un fichier sans rien écrire. `correspondance` : colonnes choisies par la personne pour un CSV ; sans elle, celles
/// qu'elle a déjà choisies pour un fichier au même en-tête, sinon celles que Maille devine.
pub fn apercu(
    racine: &Path,
    octets: &[u8],
    _nom: &str,
    correspondance: Option<&Correspondance>,
) -> Result<Apercu> {
    let (format, r) = lire(racine, octets, correspondance)?;
    let vue = |o: &Operation| OperationLue { date: iso(o.date), libelle: o.libelle.clone(), montant: euros(o.cts) };
    let dates = || r.operations.iter().map(|o| o.date);
    Ok(Apercu {
        format,
        operations: r.operations.iter().take(APERCU).map(vue).collect(),
        nb: r.operations.len(),
        illisibles: r.illisibles,
        du: dates().min().map(iso),
        au: dates().max().map(iso),
        compte: r.numero.as_deref().map(|n| derniers(n).to_string()),
        type_compte: r.type_compte.map(String::from),
        solde: r.solde.map(euros),
        solde_au: r.solde_au.map(iso),
        banque: r.banque,
        colonnes: r.colonnes,
        lignes: r.lignes,
        correspondance: r.correspondance,
    })
}

/// Ajoute à l'export du jour les opérations du fichier que Maille n'a pas encore. Rejouable. Les colonnes choisies à la
/// main sont retenues pour le prochain fichier au même en-tête.
pub fn importer(
    racine: &Path,
    octets: &[u8],
    _nom: &str,
    correspondance: Option<&Correspondance>,
    cible: &Cible,
    aujourd_hui: NaiveDate,
) -> Result<BilanFichier> {
    let (format, releve) = lire(racine, octets, correspondance)?;
    if releve.operations.is_empty() {
        bail!("Aucune opération n'a pu être lue. Choisis à quoi servent les colonnes, ou télécharge ce relevé en OFX.");
    }
    let bilan = ranger(racine, format, &releve, cible, aujourd_hui)?;
    if let Some(choisie) = correspondance {
        retenir(racine, &releve, choisie);
    }
    Ok(bilan)
}

// ---------- rangement ----------

fn ranger(
    racine: &Path,
    format: Format,
    releve: &Releve,
    cible: &Cible,
    aujourd_hui: NaiveDate,
) -> Result<BilanFichier> {
    let exports = Exports::lire(racine, aujourd_hui)?;
    let mut compte = destination(racine, &exports, format, releve, cible)?;
    if let Some(solde) = cible.solde {
        if !solde.is_finite() || solde.abs() > euros(MONTANT_MAX) {
            bail!("Ce solde n'est pas un montant.");
        }
        let au = cible.solde_au.as_deref().and_then(date_iso).unwrap_or(aujourd_hui).min(aujourd_hui);
        // un relevé plus ancien que le solde connu ne le remplace pas
        if compte.solde.is_empty() || date_iso(&compte.solde_au).is_none_or(|connu| au >= connu) {
            compte.solde = montant_fr(py_round(solde * 100.0));
            compte.solde_au = iso(au);
        }
    }

    let arrete = if compte.type_compte == "CARD" { Some(arrete_carte(racine)?) } else { None };
    let lignes = lignes(&releve.operations, &compte, aujourd_hui, arrete);
    let (a_venir, passees): (Vec<LigneOp>, Vec<LigneOp>) = lignes.into_iter().partition(|l| l.a_venir);
    let jours = || passees.iter().filter_map(LigneOp::jour);
    let couverture = jours().min().unwrap_or(NaiveDate::MAX)..=jours().max().unwrap_or(NaiveDate::MIN);
    let (mut nouvelles, exportees) = exports.retirer_deja_exportees(&compte.compte_id, couverture, passees);
    let annoncees = a_venir.iter().filter(|l| exports.deja_annoncee(l)).count();
    let bilan = BilanFichier {
        ajoutees: nouvelles.len() + a_venir.len() - annoncees,
        deja_la: exportees + annoncees,
        illisibles: releve.illisibles,
        compte_id: compte.compte_id.clone(),
    };
    if bilan.ajoutees == 0 && exports.connus().any(|c| *c == compte) {
        return Ok(bilan); // rien de neuf : l'export du jour reste ce qu'il est
    }
    nouvelles.extend(a_venir);

    let mut comptes = exports.comptes.clone();
    match comptes.iter_mut().find(|c| c.compte_id == compte.compte_id) {
        Some(c) => *c = compte,
        None => comptes.push(compte),
    }
    let mut diagnostic = exports.diagnostic.clone();
    if diagnostic.is_empty() {
        diagnostic.push(String::new());
    }
    diagnostic.push(format!(
        "Relevé importé ({}) : {} opérations lues, {} ajoutées, {} déjà là, {} illisibles",
        ["CSV", "OFX", "QIF"][format as usize],
        releve.operations.len(),
        bilan.ajoutees,
        bilan.deja_la,
        bilan.illisibles
    ));
    exports.ecrire(&comptes, &nouvelles, &HashSet::new(), &diagnostic)?;
    Ok(bilan)
}

/// Compte où ranger le relevé : celui choisi, celui qui porte déjà le numéro du fichier, sinon un nouveau.
fn destination(
    racine: &Path,
    exports: &Exports,
    format: Format,
    releve: &Releve,
    cible: &Cible,
) -> Result<LigneCompte> {
    // l'identifiant d'un compte est son numéro, ou son IBAN qui le contient
    let meme_numero = |id: &str| {
        releve.numero.as_deref().is_some_and(|n| {
            let (long, court) = if id.len() > n.len() { (id, n) } else { (n, id) };
            court.len() >= 8 && long.contains(court)
        })
    };
    let du_fichier = || exports.connus().find(|c| c.type_compte != "CARD" && meme_numero(&c.compte_id));
    if let Some(id) = &cible.compte_id {
        let Some(choisi) = exports.connus().find(|c| c.compte_id == *id) else {
            bail!("Ce compte n'existe plus. Choisis-en un autre.");
        };
        if choisi.type_compte != "CARD"
            && !meme_numero(id)
            && let Some(autre) = du_fichier()
        {
            let choisi = comptes::lire(racine)?.noms.remove(&autre.compte_id);
            let nom = choisi.unwrap_or_else(|| nom_affiche(Some(&autre.compte), &autre.type_compte));
            bail!("Ce fichier porte le numéro d'un autre compte, « {nom} ». Choisis celui-là, ou un autre fichier.");
        }
        return Ok(choisi.clone());
    }

    if !matches!(cible.type_compte.as_str(), "CHECKING" | "SAVINGS" | "CARD") {
        bail!("Type de compte inconnu : {}.", cible.type_compte);
    }
    let carte = cible.type_compte == "CARD";
    if !carte && let Some(connu) = du_fichier() {
        return Ok(connu.clone());
    }
    let propre = |t: &str| espaces_reduits(t).chars().take(60).collect::<String>();
    let (nom, banque) = (propre(&cible.nom), propre(&cible.banque));
    let id = match &releve.numero {
        Some(n) if format == Format::Ofx && !carte && n.len() >= 6 => n.clone(),
        // un numéro de carte ne s'écrit nulle part : ses quatre derniers chiffres suffisent à la distinguer
        Some(n) if carte => format!("F-{}", empreinte(&format!("{}|{}", derniers(n), norm(&banque)))),
        _ => format!("F-{}", empreinte(&format!("{}|{}", norm(&nom), norm(&banque)))),
    };
    if let Some(connu) = exports.connus().find(|c| c.compte_id == id) {
        return Ok(connu.clone());
    }
    let type_compte = cible.type_compte.clone();
    Ok(LigneCompte { compte_id: id, compte: nom, type_compte, devise: "EUR".into(), banque, ..Default::default() })
}

fn derniers(numero: &str) -> &str {
    numero.get(numero.len().saturating_sub(4)..).unwrap_or(numero)
}

/// Opérations au format des exports. `arrete` : jour d'arrêté si le compte est une carte, dont chaque achat est daté de
/// son prélèvement (le calcul remplace ainsi le total prélevé sur le compte courant par le détail).
fn lignes(ops: &[Operation], compte: &LigneCompte, aujourd_hui: NaiveDate, arrete: Option<u32>) -> Vec<LigneOp> {
    let dates = |o: &Operation| [Some(o.date), o.achat, o.valeur].into_iter().flatten();
    let achat = |o: &Operation| dates(o).min().unwrap_or(o.date);
    let fin = |o: &Operation| dates(o).max().unwrap_or(o.date);
    // le relevé donne déjà le prélèvement : une date bien après l'achat, ou toujours une fin de mois ; sinon il se calcule
    let donne = ops.iter().any(|o| fin(o) > achat(o) + Days::new(7)) || ops.iter().all(|o| (fin(o) + Days::new(1)).day() == 1);
    let ligne = |o: &Operation| {
        let (date, jour_achat) = match arrete {
            None => (o.date, o.achat.unwrap_or(o.date)),
            Some(_) if donne => (fin(o), achat(o)),
            Some(arrete) => (debit_carte(achat(o), arrete), achat(o)),
        };
        LigneOp {
            compte_id: compte.compte_id.clone(),
            compte: compte.compte.clone(),
            type_compte: compte.type_compte.clone(),
            date: iso(date),
            date_operation: if jour_achat == date { String::new() } else { iso(jour_achat) },
            montant: montant_fr(o.cts),
            libelle: o.libelle.clone(),
            libelle_brut: o.libelle.clone(),
            nature: if arrete.is_some() { "DEFERRED_CARD".into() } else { String::new() },
            categorie: String::new(),
            a_venir: arrete.is_none() && date > aujourd_hui,
        }
    };
    ops.iter().map(ligne).collect()
}

// ---------- colonnes retenues ----------

/// `formats.json` : un fichier absent ou illisible vaut « rien de retenu ».
fn formats(racine: &Path) -> BTreeMap<String, Correspondance> {
    fs::read(racine.join(FORMATS)).ok().and_then(|o| serde_json::from_slice(&o).ok()).unwrap_or_default()
}

/// Retient les colonnes que la personne a choisies. Celles que Maille trouve seule ne sont pas écrites : elles suivront
/// ses progrès. L'import est déjà fait : un échec ici ne doit pas passer pour le sien.
fn retenir(racine: &Path, releve: &Releve, choisie: &Correspondance) {
    let Some(cle) = &releve.cle else { return };
    let mut formats = formats(racine);
    let change = if releve.devinee.as_ref() == Some(choisie) {
        formats.remove(cle).is_some()
    } else {
        formats.insert(cle.clone(), choisie.clone()).as_ref() != Some(choisie)
    };
    if change && let Ok(json) = serde_json::to_vec_pretty(&formats) {
        let _ = creer_dossier(racine).and_then(|()| ecrire_prive(&racine.join(FORMATS), &json));
    }
}

// ---------- lecture ----------

/// Une opération comprise.
#[derive(Debug, Clone)]
struct Operation {
    /// Jour où elle passe sur le compte.
    date: NaiveDate,
    /// Jour de l'achat, si le fichier le donne.
    achat: Option<NaiveDate>,
    /// Date de valeur : pour une carte à débit différé, celle du prélèvement.
    valeur: Option<NaiveDate>,
    cts: i64,
    libelle: String,
}

/// Ce qu'un fichier dit d'un compte.
#[derive(Debug, Default)]
struct Releve {
    banque: Option<String>,
    colonnes: Vec<String>,
    lignes: Vec<Vec<String>>,
    correspondance: Option<Correspondance>,
    /// Colonnes que Maille a trouvées seule, même si la personne en a choisi d'autres.
    devinee: Option<Correspondance>,
    /// En-tête du CSV, sous la forme où ses colonnes se retiennent.
    cle: Option<String>,
    operations: Vec<Operation>,
    illisibles: usize,
    /// Devise d'opérations laissées de côté : elles comptent parmi les illisibles.
    devise: Option<String>,
    /// Numéro du compte : lettres et chiffres seulement.
    numero: Option<String>,
    type_compte: Option<&'static str>,
    solde: Option<i64>,
    solde_au: Option<NaiveDate>,
}

fn lire(racine: &Path, octets: &[u8], correspondance: Option<&Correspondance>) -> Result<(Format, Releve)> {
    refuser_les_autres(octets)?;
    let texte = decoder(octets);
    let debut: String = texte.trim_start().chars().take(4096).collect::<String>().to_ascii_uppercase();
    let commence = |balises: &[&str]| balises.iter().any(|b| debut.starts_with(b));
    if debut.contains("OFFICE:SPREADSHEET") {
        return Err(tableur("Excel (.xml)"));
    }
    if commence(&["<!DOCTYPE HTML", "<HTML", "<TABLE", "<HEAD", "<META"]) {
        return Err(tableur("Excel ou une page web"));
    }
    if texte.bytes().filter(|o| *o == b'\n').count() > LIGNES_MAX {
        bail!("Ce fichier dépasse 200 000 lignes. Télécharge une période plus courte.");
    }
    let (format, r) = if debut.contains("<OFX>") || debut.contains("<OFX ") {
        (Format::Ofx, ofx::lire_ofx(&texte)?)
    } else if commence(&["!"]) || texte.lines().any(|l| l.trim() == "^") {
        (Format::Qif, ofx::lire_qif(&texte)?)
    } else {
        (Format::Csv, tableau::lire(&texte, correspondance, &formats(racine))?)
    };
    if r.operations.is_empty() {
        if let Some(devise) = &r.devise {
            bail!("Ce compte est en {devise} : Maille ne compte que les euros.");
        }
        // un CSV dont les colonnes restent à choisir n'a pas encore d'opérations, sans être vide
        if r.illisibles == 0 && correspondance.is_none() && (format != Format::Csv || r.correspondance.is_some()) {
            bail!("Ce fichier ne contient aucune opération. Télécharge une période où il y en a.");
        }
    }
    Ok((format, r))
}

/// Refuse ce qui n'est pas du texte, en disant quoi prendre à la place.
fn refuser_les_autres(octets: &[u8]) -> Result<()> {
    let commence = |signatures: &[&[u8]]| signatures.iter().any(|s| octets.starts_with(s));
    let contient = |nom: &str| octets.windows(nom.len()).any(|w| w == nom.as_bytes());
    if octets.is_empty() {
        bail!("Ce fichier est vide. Télécharge-le à nouveau.");
    }
    if octets.len() > TAILLE_MAX {
        bail!("Ce fichier dépasse 20 Mo. Télécharge une période plus courte.");
    }
    if commence(&[b"\xD0\xCF\x11\xE0"]) {
        return Err(tableur("Excel (.xls)"));
    }
    if commence(&[b"PK\x03\x04"]) {
        if contient("xl/") || contient("[Content_Types].xml") {
            return Err(tableur("Excel (.xlsx)"));
        }
        if contient("opendocument") {
            return Err(tableur("LibreOffice (.ods)"));
        }
        bail!("C'est une archive .zip. Ouvre-la, puis importe le fichier OFX ou CSV qu'elle contient.");
    }
    if commence(&[b"%PDF"]) {
        bail!("C'est un PDF : ses opérations ne peuvent pas être lues. {QUOI_PRENDRE}");
    }
    let image = commence(&[b"\x89PNG", b"\xFF\xD8\xFF", b"GIF8", b"RIFF", b"II*\0", b"MM\0*"]);
    if image || octets.get(4..8) == Some(&b"ftyp"[..]) {
        bail!("C'est une image : ses opérations ne peuvent pas être lues. {QUOI_PRENDRE}");
    }
    if Encoding::for_bom(octets).is_none() && octets.contains(&0) {
        bail!("Ce fichier n'est pas un relevé. {QUOI_PRENDRE}");
    }
    Ok(())
}

fn tableur(nature: &str) -> anyhow::Error {
    anyhow!("C'est un fichier {nature}. {QUOI_PRENDRE} S'il n'y a que ça, ouvre-le dans ton tableur et enregistre-le en CSV.")
}

/// Texte du fichier : l'encodage que son début annonce, sinon UTF-8, sinon celui de Windows. Fins de ligne en « \n ».
fn decoder(octets: &[u8]) -> String {
    let texte = match (Encoding::for_bom(octets), std::str::from_utf8(octets)) {
        (Some((encodage, _)), _) => encodage.decode(octets).0.into_owned(),
        (None, Ok(texte)) => texte.to_string(),
        (None, Err(_)) => {
            // ISO-8859-15 met « € », « Œ » et « œ » là où Windows a des signes qu'aucun libellé ne contient, et rien
            // entre 80 et 9F
            let latin9 = octets.iter().any(|o| matches!(o, 0xA4 | 0xBC | 0xBD));
            let windows = octets.iter().any(|o| (0x80..0xA0).contains(o));
            let encodage = if latin9 && !windows { ISO_8859_15 } else { WINDOWS_1252 };
            encodage.decode_without_bom_handling(octets).0.into_owned()
        }
    };
    texte.replace("\r\n", "\n").replace('\r', "\n")
}

// ---------- ce que les formats partagent ----------

/// Montant en centimes : « 1 234,56 », « 1.234,56 », « -12.5 », « +12,50 € », « 12,50- », « (12,50) ». Un seul signe
/// suivi de trois chiffres sépare des milliers (« 1.234 »), sauf après un zéro ou si les montants voisins prouvent que
/// c'est le signe décimal (`decimale`).
fn montant(texte: &str, decimale: Option<char>) -> Option<i64> {
    let chiffre = |c: char| c.is_ascii_digit();
    let mut t = String::new();
    for mot in texte.split(|c| est_espace(c) || matches!(c, '\'' | '’')).filter(|m| !m.is_empty()) {
        if t.ends_with(chiffre) && mot.starts_with(chiffre) {
            t.push(' ');
        }
        t += mot;
    }
    let t = t.to_uppercase().replace("EUROS", "").replace("EUR", "").replace('€', "").replace(['−', '–'], "-");
    let (negatif, corps) = if let Some(c) = t.strip_prefix('(').and_then(|c| c.strip_suffix(')')) {
        (true, c)
    } else if let Some(c) = t.strip_prefix('-').or_else(|| t.strip_suffix('-')) {
        (true, c)
    } else {
        (false, t.strip_prefix('+').or_else(|| t.strip_suffix('+')).unwrap_or(&t))
    };
    if !corps.chars().all(|c| chiffre(c) || matches!(c, '.' | ',' | ' ')) {
        return None;
    }
    let decimal = |i: &usize| {
        let (avant, apres) = (&corps[..*i], &corps[*i + 1..]);
        let signe = if corps[*i..].starts_with('.') { '.' } else { ',' };
        let milliers = apres.len() == 3 && decimale != Some(signe) && (1..=3).contains(&avant.len()) && avant != "0";
        !avant.contains(signe) && (!milliers || avant.contains(['.', ',', ' ']))
    };
    let (entier, fraction) = match corps.rfind(['.', ',']).filter(decimal) {
        Some(i) => (&corps[..i], &corps[i + 1..]),
        None => (corps, ""),
    };
    let groupes: Vec<&str> = entier.split(['.', ',', ' ']).collect();
    if groupes.len() > 1 && (!(1..=3).contains(&groupes[0].len()) || groupes[1..].iter().any(|g| g.len() != 3)) {
        return None;
    }
    let cts = cents(&format!("{}.{fraction}", groupes.concat())).filter(|c| *c <= MONTANT_MAX)?;
    Some(if negatif { -cts } else { cts })
}

/// Les trois nombres d'une date, et vrai si l'année est devant. Ce qui la suit ne peut être qu'une heure.
fn nombres(texte: &str) -> Option<([u32; 3], bool)> {
    let t = texte.trim();
    let fin = t.find(|c: char| !(c.is_ascii_digit() || matches!(c, '/' | '-' | '.' | '\''))).unwrap_or(t.len());
    let (date, heure) = t.split_at(fin);
    let heure = heure.trim_start_matches([' ', 'T']);
    let horaire = |c: char| c.is_ascii_digit() || matches!(c, ':' | '.' | '+' | '-' | ' ' | 'Z' | 'A' | 'P' | 'M');
    if !heure.is_empty() && !(heure.contains(':') && heure.chars().all(horaire)) {
        return None;
    }
    let parties: Vec<&str> = if date.len() == 8 && date.bytes().all(|o| o.is_ascii_digit()) {
        vec![&date[..4], &date[4..6], &date[6..]]
    } else {
        date.split(['/', '-', '.', '\'']).collect()
    };
    let [a, b, c] = parties[..] else { return None };
    let annee_devant = a.len() == 4;
    let (annee, reste) = if annee_devant { (a, [b, c]) } else { (c, [a, b]) };
    if !matches!(annee.len(), 2 | 4) || reste.iter().any(|n| !(1..=2).contains(&n.len())) {
        return None;
    }
    Some(([a.parse().ok()?, b.parse().ok()?, c.parse().ok()?], annee_devant))
}

/// Jour écrit JJ/MM/AAAA, JJ/MM/AA, JJ-MM-AAAA, AAAA-MM-JJ ou AAAAMMJJ, suivi ou non d'une heure. `mois_devant` :
/// MM/JJ/AAAA.
fn jour(texte: &str, mois_devant: bool) -> Option<NaiveDate> {
    let (n, annee_devant) = nombres(texte)?;
    let (annee, mois, jour) = match n {
        [a, m, j] if annee_devant => (a, m, j),
        [m, j, a] if mois_devant => (a, m, j),
        [j, m, a] => (a, m, j),
    };
    let annee = if annee < 100 { annee + if annee < 80 { 2000 } else { 1900 } } else { annee };
    NaiveDate::from_ymd_opt(i32::try_from(annee).ok()?, mois, jour).filter(|d| (1950..=2100).contains(&d.year()))
}

/// Vrai si ces dates ne peuvent se lire que mois devant : un nombre au-delà de 12 le prouve.
fn mois_devant<'a>(textes: impl Iterator<Item = &'a str>) -> bool {
    let (mut premier, mut second) = (0, 0);
    for ([a, b, _], _) in textes.filter_map(nombres).filter(|(_, annee_devant)| !annee_devant) {
        (premier, second) = (a.max(premier), b.max(second));
    }
    second > 12 && premier <= 12
}

/// Libellé fait de plusieurs parties : celle qui en répète une autre est laissée de côté.
fn reunir<'a>(parties: impl Iterator<Item = &'a str>) -> String {
    let mut gardees: Vec<(String, String)> = Vec::new();
    for p in parties.map(espaces_reduits).filter(|p| p.contains(char::is_alphanumeric)) {
        let n = norm(&p);
        if gardees.iter().any(|(_, g)| g.contains(&n)) {
            continue;
        }
        gardees.retain(|(_, g)| !n.contains(g.as_str()));
        gardees.push((p, n));
    }
    gardees.into_iter().map(|(p, _)| p).collect::<Vec<_>>().join(" ")
}

static SOLDE_RX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:(?:ANCIEN|NOUVEAU) )?SOLDE(?: (?:INITIAL|FINAL|PRECEDENT|ANTERIEUR|CREDITEUR|DEBITEUR|COMPTABLE))*",
        r"(?: (?:AU|DU|LE))?(?: [\d/.-]+)?$|^(?:OPENING|CLOSING) BALANCE$",
    ))
    .unwrap()
});

/// Vrai si ce « libellé » annonce un solde (« SOLDE AU 12/11/2026 »), pas une opération.
fn est_solde(libelle: &str) -> bool {
    SOLDE_RX.is_match(&norm(libelle))
}

fn alnum(texte: &str) -> String {
    texte.to_uppercase().chars().filter(char::is_ascii_alphanumeric).collect()
}

fn en_euros(devise: &str) -> bool {
    matches!(norm(devise).as_str(), "" | "EUR" | "EURO" | "EUROS") // « € » : rien d'ASCII
}

/// Un solde sans date vaut au moins jusqu'à la dernière opération.
fn dater_solde(r: &mut Releve) {
    if r.solde.is_some() && r.solde_au.is_none() {
        r.solde_au = r.operations.iter().map(|o| o.date).max();
    }
}

fn plusieurs_comptes() -> anyhow::Error {
    anyhow!("Ce fichier réunit plusieurs comptes. Sur le site de ta banque, télécharge un fichier par compte.")
}
