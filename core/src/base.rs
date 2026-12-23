//! Base locale et fichiers : schéma SQLite, lecture des CSV, import des exports et chargement des opérations.

use crate::calcul::Op;
use crate::libelle::{cents, date_iso, norm};
use anyhow::{Context, Result, anyhow, bail};
use regex::Regex;
use rusqlite::{Connection, TransactionBehavior, params};
use std::collections::HashMap;
use std::fs::{DirBuilder, OpenOptions};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

/// Schéma de `finances.db` : une base existante est reprise telle quelle.
pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS operations (
    compte_id TEXT NOT NULL, type_compte TEXT, date TEXT NOT NULL, montant_cts INTEGER NOT NULL,
    libelle_brut TEXT NOT NULL, type TEXT, n INTEGER NOT NULL, premier_export TEXT,
    PRIMARY KEY (compte_id, date, montant_cts, libelle_brut, n)
);
CREATE TABLE IF NOT EXISTS a_venir (
    compte_id TEXT, type_compte TEXT, date TEXT, montant_cts INTEGER, libelle_brut TEXT, type TEXT
);
CREATE TABLE IF NOT EXISTS comptes (compte_id TEXT PRIMARY KEY, type_compte TEXT, solde_cts INTEGER, export TEXT);
";

/// Colonnes ajoutées après coup à `comptes` : absentes d'une base plus ancienne.
const COLONNES_COMPTES: [&str; 3] = ["nom", "banque", "solde_au"];

static DATE_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}$").unwrap());

// ---------- fichiers (dossiers en 700, fichiers en 600 : lisibles par cette session seulement ; sous Windows, le
// dossier de l'app est déjà réservé à la session) ----------

/// Crée le dossier (et ses parents) en 700 s'il manque.
pub(crate) fn creer_dossier(chemin: &Path) -> Result<()> {
    let mut options = DirBuilder::new();
    options.recursive(true);
    #[cfg(unix)]
    options.mode(0o700);
    options.create(chemin).with_context(|| format!("création du dossier {}", chemin.display()))
}

/// Écrit un fichier créé en 600. `ecraser` : comme `write_text` ; sinon ne fait rien s'il existe déjà.
pub(crate) fn creer_fichier(chemin: &Path, contenu: &[u8], ecraser: bool) -> Result<()> {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    options.mode(0o600);
    if ecraser {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    match options.open(chemin) {
        Ok(mut f) => f.write_all(contenu).with_context(|| format!("écriture de {}", chemin.display())),
        Err(e) if !ecraser && e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e).with_context(|| format!("création de {}", chemin.display())),
    }
}

// ---------- CSV (csv.DictReader, UTF-8 avec BOM, séparateur ;) ----------

/// Une ligne lue comme par `csv.DictReader` : une colonne absente de la ligne (ligne trop courte) vaut `None`.
#[derive(Debug, Clone)]
pub(crate) struct Ligne(HashMap<String, Option<String>>);

impl Ligne {
    /// `r.get(cle)`
    pub(crate) fn get(&self, cle: &str) -> Option<&str> {
        self.0.get(cle).and_then(|v| v.as_deref())
    }

    /// `r.get(cle, defaut)`
    pub(crate) fn get_or<'a>(&'a self, cle: &str, defaut: &'a str) -> Option<&'a str> {
        match self.0.get(cle) {
            None => Some(defaut),
            Some(v) => v.as_deref(),
        }
    }

    /// `r[cle]`
    pub(crate) fn exige(&self, cle: &str) -> Result<Option<&str>> {
        self.0.get(cle).map(|v| v.as_deref()).ok_or_else(|| anyhow!("colonne « {cle} » absente"))
    }
}

pub(crate) fn lire_csv_texte(texte: &str) -> Result<Vec<Ligne>> {
    let texte = texte.strip_prefix('\u{feff}').unwrap_or(texte);
    let mut lecteur = csv::ReaderBuilder::new()
        .delimiter(b';')
        .has_headers(false)
        .flexible(true)
        .from_reader(texte.as_bytes());
    let mut enregistrements = lecteur.records();
    let entete: Vec<String> = match enregistrements.next() {
        Some(r) => r?.iter().map(String::from).collect(),
        None => return Ok(Vec::new()),
    };
    let mut lignes = Vec::new();
    for r in enregistrements {
        let r = r?;
        let mut champs = HashMap::new();
        for (i, nom) in entete.iter().enumerate() {
            champs.insert(nom.clone(), r.get(i).map(String::from));
        }
        lignes.push(Ligne(champs));
    }
    Ok(lignes)
}

pub(crate) fn lire_csv(chemin: &Path) -> Result<Vec<Ligne>> {
    let octets = std::fs::read(chemin).with_context(|| format!("lecture de {}", chemin.display()))?;
    let texte = String::from_utf8(octets).with_context(|| format!("{} n'est pas en UTF-8", chemin.display()))?;
    lire_csv_texte(&texte).with_context(|| format!("lecture CSV de {}", chemin.display()))
}

/// `sorted(dossier.glob(f"{prefixe}*.csv"))`
fn lister(dossier: &Path, prefixe: &str) -> Vec<PathBuf> {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return Vec::new();
    };
    let mut noms: Vec<String> = entrees
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.len() >= prefixe.len() + 4 && n.starts_with(prefixe) && n.ends_with(".csv"))
        .collect();
    noms.sort();
    noms.into_iter().map(|n| dossier.join(n)).collect()
}

/// `path.stem.split("-", 1)[1]`
fn export_de(chemin: &Path) -> String {
    let stem = chemin.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    stem.split_once('-').map_or("", |(_, d)| d).to_string()
}

/// Première ligne du diagnostic d'un export qui ne contient que des opérations nouvelles.
const ENTETE_AJOUTS: &[u8] = "Diagnostic export Enable Banking du ".as_bytes();

/// Vrai si l'export du jour `export` ne contient que des opérations nouvelles ; sinon c'est une photo de tout
/// l'historique.
fn ajouts_seuls(dossier: &Path, export: &str) -> bool {
    std::fs::read(dossier.join(format!("diagnostic-{export}.txt"))).is_ok_and(|texte| texte.starts_with(ENTETE_AJOUTS))
}

// ---------- base ----------

/// Crée (en 600) ou ouvre `finances.db`.
///
/// Le verrou d'écriture est pris dès le début, ici comme dans `importer` : SQLite n'attend pas quand une lecture déjà
/// commencée se met à écrire, et l'app et Claude peuvent ouvrir la base au même moment.
pub(crate) fn ouvrir_base(chemin: &Path) -> Result<Connection> {
    creer_fichier(chemin, b"", false)?; // SQLite crée ses fichiers de journal avec les droits de la base
    let mut base = Connection::open(chemin).with_context(|| format!("ouverture de {}", chemin.display()))?;
    base.busy_timeout(Duration::from_secs(5))?;
    let tx = base.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(SCHEMA)?;
    let presentes: Vec<String> = tx
        .prepare("SELECT name FROM pragma_table_info('comptes')")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for colonne in COLONNES_COMPTES.iter().filter(|c| !presentes.iter().any(|p| p == *c)) {
        tx.execute_batch(&format!("ALTER TABLE comptes ADD COLUMN {colonne} TEXT"))?;
    }
    tx.commit()?;
    Ok(base)
}

type LigneBase<'a> = (Option<&'a str>, Option<&'a str>, &'a str, i64, String, Option<&'a str>);

/// Importe tous les exports. Rejouable : une opération déjà vue n'est jamais doublée.
/// Renvoie (opérations ajoutées, date du dernier export ; vide s'il n'y en a encore aucun).
pub(crate) fn importer(base: &mut Connection, dossier: &Path) -> Result<(usize, String)> {
    let fichiers = lister(dossier, "operations-");
    let Some(dernier) = fichiers.last().cloned() else {
        return Ok((0, String::new()));
    };
    let tx = base.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let avant: i64 = tx.query_row("SELECT COUNT(*) FROM operations", [], |r| r.get(0))?;
    // opérations identiques (compte, jour, montant, libellé) déjà numérotées par les fichiers précédents
    let mut numeros: HashMap<(Option<String>, String, i64, String), i64> = HashMap::new();
    for chemin in &fichiers {
        let export = export_de(chemin);
        let ajouts = ajouts_seuls(dossier, &export);
        let lignes = lire_csv(chemin)?;
        let mut vues: HashMap<(Option<&str>, &str, i64, String), i64> = HashMap::new();
        let mut a_venir: Vec<LigneBase> = Vec::new();
        let mut inserer = tx.prepare_cached("INSERT OR IGNORE INTO operations VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?;
        for (i, r) in lignes.iter().enumerate() {
            let contexte = || format!("{} ligne {}", chemin.display(), i + 2);
            let Some(cts) = r.get_or("montant", "").and_then(cents) else {
                continue;
            };
            let Some(date) = r.get("date").filter(|d| !d.is_empty()) else {
                continue;
            };
            let mut label = norm(r.get("libelle_brut").filter(|l| !l.is_empty()).or(r.get("libelle")).unwrap_or(""));
            if r.get("type") == Some("DEFERRED_CARD")
                && let Some(achat) = r.get_or("date_operation", "")
                && DATE_RX.is_match(achat)
            {
                // date = jour du débit (fin de mois) ; la date d'achat va dans le libellé, comme pour la carte
                // à débit immédiat (« PAIEMENT CB jjmm »), et distingue deux achats identiques du même mois
                let c: Vec<char> = achat.chars().collect();
                let jjmm: String = c[8..10].iter().chain(&c[5..7]).collect();
                label = format!("CB DIFFERE {jjmm} {label}");
            }
            let compte = r.exige("compte_id").with_context(contexte)?;
            let ligne: LigneBase = (compte, r.get_or("type_compte", ""), date, cts, label, r.get_or("type", ""));
            if r.get("a_venir").is_some_and(|v| !v.is_empty()) {
                a_venir.push(ligne);
                continue;
            }
            let total = numeros.entry((compte.map(String::from), date.to_string(), cts, ligne.4.clone())).or_insert(0);
            let n = if ajouts {
                // que des opérations nouvelles : une opération identique à une déjà vue en est une de plus
                *total += 1;
                *total
            } else {
                // une photo répète tout l'historique : numérotée à partir de 1, elle retrouve les opérations déjà en base
                let vu = vues.entry((compte, date, cts, ligne.4.clone())).or_insert(0);
                *vu += 1; // deux opérations identiques le même jour restent deux opérations
                *total = (*total).max(*vu);
                *vu
            };
            inserer.execute(params![ligne.0, ligne.1, ligne.2, ligne.3, ligne.4, ligne.5, n, export])?;
        }
        drop(inserer);
        if *chemin == dernier {
            tx.execute("DELETE FROM a_venir", [])?;
            let mut ins = tx.prepare("INSERT INTO a_venir VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
            for l in &a_venir {
                ins.execute(params![l.0, l.1, l.2, l.3, l.4, l.5])?;
            }
        }
    }
    if let Some(comptes) = lister(dossier, "comptes-").last() {
        let export = export_de(comptes);
        tx.execute("DELETE FROM comptes", [])?;
        let mut ins = tx.prepare(
            "INSERT OR REPLACE INTO comptes (compte_id, type_compte, solde_cts, export, nom, banque, solde_au) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for (i, r) in lire_csv(comptes)?.iter().enumerate() {
            let compte = r.exige("compte_id").with_context(|| format!("{} ligne {}", comptes.display(), i + 2))?;
            let solde = r.get_or("solde", "").and_then(cents);
            let texte = |cle: &str| r.get(cle).map(str::trim).filter(|v| !v.is_empty());
            let solde_au = texte("solde_au").unwrap_or(&export);
            ins.execute(params![compte, r.get_or("type_compte", ""), solde, export, texte("compte"), texte("banque"), solde_au])?;
        }
    }
    tx.commit()?;
    let apres: i64 = base.query_row("SELECT COUNT(*) FROM operations", [], |r| r.get(0))?;
    Ok(((apres - avant) as usize, export_de(&dernier)))
}

/// Opérations d'une table (`operations` ou `a_venir`), dans l'ordre des rowid comme la lecture sans
/// ORDER BY.
pub(crate) fn charger_ops(base: &Connection, table: &str) -> Result<Vec<Op>> {
    let avec_n = table == "operations";
    let sql = format!(
        "SELECT compte_id, type_compte, date, montant_cts, libelle_brut, type{} FROM {table} ORDER BY rowid",
        if avec_n { ", n" } else { "" }
    );
    let mut requete = base.prepare(&sql)?;
    let mut lignes = requete.query([])?;
    let mut ops = Vec::new();
    while let Some(r) = lignes.next()? {
        let date: Option<String> = r.get(2)?;
        let date = date.as_deref().unwrap_or("");
        let Some(jour) = date_iso(date) else {
            bail!("{table} : date invalide en base « {date} »");
        };
        let mut op = Op::new(
            r.get::<_, Option<String>>(0)?.unwrap_or_default(),
            r.get(1)?,
            jour,
            r.get::<_, Option<i64>>(3)?.unwrap_or(0),
            r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            r.get(5)?,
        );
        if avec_n {
            op.n = r.get(6)?;
        }
        ops.push(op);
    }
    Ok(ops)
}

/// Une ligne de la table `comptes`.
pub struct LigneCompte {
    pub id: Option<String>,
    pub type_compte: Option<String>,
    pub solde_cts: Option<i64>,
    pub export: Option<String>,
    pub nom: Option<String>,
    pub banque: Option<String>,
    pub solde_au: Option<String>,
}

pub(crate) fn charger_comptes(base: &Connection) -> Result<Vec<LigneCompte>> {
    let mut requete =
        base.prepare("SELECT compte_id, type_compte, solde_cts, export, nom, banque, solde_au FROM comptes ORDER BY rowid")?;
    let lignes = requete.query_map([], |r| {
        Ok(LigneCompte {
            id: r.get(0)?,
            type_compte: r.get(1)?,
            solde_cts: r.get(2)?,
            export: r.get(3)?,
            nom: r.get(4)?,
            banque: r.get(5)?,
            solde_au: r.get(6)?,
        })
    })?;
    Ok(lignes.collect::<rusqlite::Result<_>>()?)
}
