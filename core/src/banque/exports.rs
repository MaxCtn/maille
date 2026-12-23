//! Les exports CSV vus comme un historique : ce qui est déjà exporté, ce qui est nouveau, et le fichier du jour.
//! Partagé par la connexion aux banques et par l'import d'un relevé (`fichiers`).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use chrono::NaiveDate;

use super::session::banque_d_origine;
use crate::base::{Ligne, creer_dossier, lire_csv};
use crate::conseiller::fil::ecrire_prive;
use crate::libelle::{cents, date_iso, est_espace, iso};

/// Début du diagnostic d'un export qui n'apporte que des opérations nouvelles : `base.rs` le reconnaît et les cumule.
const ENTETE_AJOUTS: &str = "Diagnostic export Enable Banking du ";
/// Le fichier du jour était une photo de tout l'historique (ancien export) : complété, il en reste une.
const ENTETE_PHOTO: &str = "Diagnostic export Enable Banking ajouté à la photo du ";
const SANS_DONNEE: &str = "(aucun montant, libellé ni numéro de compte)";

const COLONNES_OPS: [&str; 11] = [
    "compte_id",
    "compte",
    "type_compte",
    "date",
    "date_operation",
    "montant",
    "libelle",
    "libelle_brut",
    "type",
    "categorie",
    "a_venir",
];
const COLONNES_COMPTES: [&str; 7] = ["compte_id", "compte", "type_compte", "solde", "devise", "banque", "solde_au"];

// ---------- lignes ----------

/// Une ligne d'`operations-*.csv`.
#[derive(Debug, Clone, Default)]
pub(crate) struct LigneOp {
    pub compte_id: String,
    pub compte: String,
    pub type_compte: String,
    /// AAAA-MM-JJ : jour de l'écriture, ou du prélèvement pour une carte à débit différé.
    pub date: String,
    /// Jour de l'achat, s'il est différent.
    pub date_operation: String,
    /// « -12,50 »
    pub montant: String,
    pub libelle: String,
    pub libelle_brut: String,
    /// Colonne `type` : `DEFERRED_CARD` pour un achat à débit différé.
    pub nature: String,
    pub categorie: String,
    pub a_venir: bool,
}

/// Ce qui distingue deux opérations d'un même jour et d'un même montant : date d'achat et libellé.
type Empreinte = (String, String);
/// Date et centimes.
type Cle = (NaiveDate, i64);

/// Écart le plus grand, en jours, entre deux dates d'une même opération : la banque l'a redatée, ou un relevé et la
/// banque n'y mettent pas le même jour (achat carte comptabilisé plus tard, week-end).
pub(crate) const REDATEE: u64 = 5;
/// Jours sans aucune opération au-delà desquels il en manque sans doute.
const SILENCE: i64 = 15;

impl LigneOp {
    fn lire(r: &Ligne) -> Self {
        let c = |cle: &str| r.get(cle).unwrap_or_default().to_string();
        LigneOp {
            compte_id: c("compte_id"),
            compte: c("compte"),
            type_compte: c("type_compte"),
            date: c("date"),
            date_operation: c("date_operation"),
            montant: c("montant"),
            libelle: c("libelle"),
            libelle_brut: c("libelle_brut"),
            nature: c("type"),
            categorie: c("categorie"),
            a_venir: !c("a_venir").is_empty(),
        }
    }

    fn cellules(&self) -> [&str; 11] {
        [
            &self.compte_id,
            &self.compte,
            &self.type_compte,
            &self.date,
            &self.date_operation,
            &self.montant,
            &self.libelle,
            &self.libelle_brut,
            &self.nature,
            &self.categorie,
            if self.a_venir { "oui" } else { "" },
        ]
    }

    fn cle(&self) -> Option<Cle> {
        Some((date_iso(&self.date)?, cents(&self.montant)?))
    }

    /// Le jour qui situe l'opération : l'achat pour une carte, dont la date est celle du prélèvement.
    pub fn jour(&self) -> Option<NaiveDate> {
        jour_propre(self.type_compte == "CARD", date_iso(&self.date)?, &self.empreinte())
    }

    fn empreinte(&self) -> Empreinte {
        let premier = |a: &str, b: &str| if a.is_empty() { b.to_string() } else { a.to_string() };
        let libelle = premier(&self.libelle_brut, &self.libelle);
        (premier(&self.date_operation, &self.date), espaces_reduits(&libelle).to_uppercase())
    }
}

fn jour_propre(carte: bool, date: NaiveDate, empreinte: &Empreinte) -> Option<NaiveDate> {
    if carte { date_iso(&empreinte.0) } else { Some(date) }
}

/// Une ligne de `comptes-*.csv`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct LigneCompte {
    pub compte_id: String,
    pub compte: String,
    pub type_compte: String,
    /// « 1234,50 », vide s'il est inconnu.
    pub solde: String,
    pub devise: String,
    pub banque: String,
    /// Jour où ce solde a été lu (AAAA-MM-JJ), vide sans solde.
    pub solde_au: String,
}

impl LigneCompte {
    /// `export` et `origine` : date du fichier et banque des exports qui n'ont pas encore ces deux colonnes.
    fn lire(r: &Ligne, export: &str, origine: &str) -> Self {
        let c = |cle: &str| r.get(cle).unwrap_or_default().to_string();
        let ou = |v: String, defaut: &str| if v.is_empty() { defaut.to_string() } else { v };
        let solde = c("solde");
        LigneCompte {
            compte_id: c("compte_id"),
            compte: c("compte"),
            type_compte: c("type_compte"),
            devise: c("devise"),
            banque: ou(c("banque"), origine),
            solde_au: if solde.is_empty() { String::new() } else { ou(c("solde_au"), export) },
            solde,
        }
    }

    fn cellules(&self) -> [&str; 7] {
        [&self.compte_id, &self.compte, &self.type_compte, &self.solde, &self.devise, &self.banque, &self.solde_au]
    }
}

/// « -12,50 » : virgule décimale, sans séparateur de milliers.
pub(crate) fn montant_fr(cts: i64) -> String {
    let c = cts.unsigned_abs();
    format!("{}{},{:02}", if cts < 0 { "-" } else { "" }, c / 100, c % 100)
}

/// Texte sur une ligne, espaces réduits.
pub(crate) fn espaces_reduits(texte: &str) -> String {
    texte.split(est_espace).filter(|m| !m.is_empty()).collect::<Vec<_>>().join(" ")
}

// ---------- historique ----------

pub(crate) struct Exports {
    dossier: PathBuf,
    jour: String,
    /// Comptes du dernier export.
    pub comptes: Vec<LigneCompte>,
    /// Cartes vues seulement dans les opérations : un ancien export ne les met pas dans les comptes.
    cartes: Vec<LigneCompte>,
    jours: HashMap<String, BTreeSet<NaiveDate>>,
    exportees: HashMap<String, HashMap<Cle, Vec<Empreinte>>>,
    /// Opérations déjà dans le fichier du jour, à venir exclues : il est complété, jamais écrasé.
    pub garde: Vec<LigneOp>,
    a_venir: Vec<LigneOp>,
    /// Lignes du diagnostic du jour, sans la première.
    pub diagnostic: Vec<String>,
    photo: bool,
}

impl Exports {
    pub fn lire(racine: &Path, jour: NaiveDate) -> Result<Self> {
        let dossier = crate::dossier_exports(racine);
        let origine = banque_d_origine(racine);
        let jour = iso(jour);

        let mut comptes: Vec<LigneCompte> = Vec::new();
        if let Some((export, chemin)) = lister(&dossier, "comptes-").pop() {
            for c in lire_csv(&chemin)?.iter().map(|r| LigneCompte::lire(r, &export, &origine)) {
                if !c.compte_id.is_empty() && !comptes.iter().any(|d| d.compte_id == c.compte_id) {
                    comptes.push(c);
                }
            }
        }

        let mut cartes: Vec<LigneCompte> = Vec::new();
        let mut jours: HashMap<String, BTreeSet<NaiveDate>> = HashMap::new();
        let mut photos: HashMap<String, HashMap<Cle, Vec<Empreinte>>> = HashMap::new();
        let mut ajouts = photos.clone();
        let (mut garde, mut a_venir, mut photo): (Vec<LigneOp>, Vec<LigneOp>, bool) = Default::default();
        for (export, chemin) in lister(&dossier, "operations-") {
            let lignes: Vec<LigneOp> = lire_csv(&chemin)?.iter().map(LigneOp::lire).collect();
            let mut fichier: HashMap<(&str, Cle), Vec<Empreinte>> = HashMap::new();
            for l in lignes.iter().filter(|l| !l.compte_id.is_empty()) {
                let carte = l.type_compte == "CARD";
                if carte && !comptes.iter().chain(&cartes).any(|c| c.compte_id == l.compte_id) {
                    cartes.push(LigneCompte {
                        compte_id: l.compte_id.clone(),
                        compte: l.compte.clone(),
                        type_compte: "CARD".into(),
                        banque: origine.clone(),
                        ..Default::default()
                    });
                }
                let Some(date) = date_iso(&l.date).filter(|_| !l.a_venir) else {
                    continue;
                };
                // la carte reprend à la date de ses prélèvements, dans le futur ; un compte, jamais après son export :
                // une écriture datée d'avance ferait sauter tout ce qui arrive avant elle
                let vue = if carte { date } else { date_iso(&export).map_or(date, |e| date.min(e)) };
                jours.entry(l.compte_id.clone()).or_default().insert(vue);
                if let Some(cts) = cents(&l.montant) {
                    fichier.entry((&l.compte_id, (date, cts))).or_default().push(l.empreinte());
                }
            }
            // une photo contient tout l'historique (une opération revient d'un fichier à l'autre : la photo la plus
            // fournie, la plus récente à égalité) ; un export d'ajouts n'apporte que du nouveau (on cumule)
            let ajouts_seuls = ajouts_seuls(&dossier, &export);
            for ((compte, cle), vues) in fichier {
                let passe = if ajouts_seuls { &mut ajouts } else { &mut photos };
                let connues = passe.entry(compte.to_string()).or_default().entry(cle).or_default();
                if ajouts_seuls {
                    connues.extend(vues);
                } else if vues.len() >= connues.len() {
                    *connues = vues;
                }
            }
            let faites;
            (a_venir, faites) = lignes.into_iter().partition(|l| l.a_venir);
            if export == jour {
                garde = faites;
                photo = !garde.is_empty() && !ajouts_seuls;
            }
        }
        a_venir.retain(|l| l.date >= jour);
        let mut exportees = photos;
        for (compte, cles) in ajouts {
            let connues = exportees.entry(compte).or_default();
            for (cle, vues) in cles {
                connues.entry(cle).or_default().extend(vues);
            }
        }
        let diagnostic = fs::read(dossier.join(format!("diagnostic-{jour}.txt"))).unwrap_or_default();
        let diagnostic = String::from_utf8_lossy(&diagnostic).lines().skip(1).map(String::from).collect();
        Ok(Exports { dossier, jour, comptes, cartes, jours, exportees, garde, a_venir, diagnostic, photo })
    }

    /// Jour de la dernière opération exportée d'un compte.
    pub fn derniere(&self, compte_id: &str) -> Option<NaiveDate> {
        self.jours.get(compte_id)?.last().copied()
    }

    /// Jour de sa première opération exportée après `lu` ; `None` : de la première de toutes.
    pub fn premiere_apres(&self, compte_id: &str, lu: Option<NaiveDate>) -> Option<NaiveDate> {
        self.jours.get(compte_id)?.iter().copied().find(|j| lu.is_none_or(|lu| *j > lu))
    }

    /// La plus longue période sans opération connue entre ces deux jours, si elle a l'air d'un trou.
    pub fn trou(&self, compte: &LigneCompte, du: NaiveDate, au: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
        let carte = compte.type_compte == "CARD";
        let connues = self.exportees.get(&compte.compte_id).into_iter().flatten();
        let jours = connues.flat_map(|((date, _), e)| e.iter().filter_map(|e| jour_propre(carte, *date, e)));
        let mut jours: Vec<NaiveDate> = jours.filter(|j| (du..au).contains(j)).chain([du, au]).collect();
        jours.sort_unstable();
        let plus_long = jours.windows(2).map(|j| (j[0], j[1])).max_by_key(|(a, b)| *b - *a);
        plus_long.filter(|(a, b)| (*b - *a).num_days() > SILENCE)
    }

    /// Tous les comptes connus, cartes comprises.
    pub fn connus(&self) -> impl Iterator<Item = &LigneCompte> {
        self.comptes.iter().chain(&self.cartes)
    }

    /// Vrai si le dernier export annonce déjà cette opération à venir.
    pub fn deja_annoncee(&self, ligne: &LigneOp) -> bool {
        self.a_venir.iter().any(|l| l.compte_id == ligne.compte_id && l.cle() == ligne.cle())
    }

    /// Opérations d'un compte moins celles déjà exportées, et le nombre écarté. Par jour et montant, la banque en donne n
    /// et l'historique m : n − m sont nouvelles, donc deux achats identiques restent deux. Les m déjà exportées sont
    /// reconnues à leur date d'achat et leur libellé, puis à la date seule (libellé complété par la banque), puis au
    /// libellé seul (date décalée), puis au hasard : la ligne ajoutée est bien celle qui manque.
    ///
    /// Reste ce qui a changé de jour. `couverture` : la période où `lignes` donne tout ; une opération connue qui n'y est
    /// plus est celle du même montant, à quelques jours près.
    pub fn retirer_deja_exportees(
        &self,
        compte_id: &str,
        couverture: RangeInclusive<NaiveDate>,
        lignes: Vec<LigneOp>,
    ) -> (Vec<LigneOp>, usize) {
        let mut restant = self.exportees.get(compte_id).cloned().unwrap_or_default();
        let mut vues = vec![false; lignes.len()];
        let pareils: [fn(&Empreinte, &Empreinte) -> bool; 4] =
            [|a, b| a == b, |a, b| a.0 == b.0, |a, b| a.1 == b.1, |_, _| true];
        for pareil in pareils {
            for (ligne, vue) in lignes.iter().zip(&mut vues).filter(|(l, vue)| !l.a_venir && !**vue) {
                let Some(candidates) = ligne.cle().and_then(|cle| restant.get_mut(&cle)) else {
                    continue;
                };
                let e = ligne.empreinte();
                if let Some(i) = candidates.iter().position(|c| pareil(c, &e)) {
                    candidates.remove(i);
                    *vue = true;
                }
            }
        }
        retirer_redatees(restant, &couverture, &lignes, &mut vues);
        let ecartees = vues.iter().filter(|v| **v).count();
        (lignes.into_iter().zip(vues).filter(|(_, vue)| !vue).map(|(l, _)| l).collect(), ecartees)
    }

    /// Écrit l'export du jour, les opérations en dernier : c'est ce fichier que l'app surveille. `relus` : comptes dont
    /// `nouvelles` donne aussi tout l'à venir ; celui des autres comptes est repris du dernier export.
    pub fn ecrire(
        &self,
        comptes: &[LigneCompte],
        nouvelles: &[LigneOp],
        relus: &HashSet<String>,
        diagnostic: &[String],
    ) -> Result<()> {
        let arrivees: HashSet<(&str, Cle)> = nouvelles.iter().filter_map(|l| Some((l.compte_id.as_str(), l.cle()?))).collect();
        let repris = self.a_venir.iter().filter(|l| {
            !relus.contains(&l.compte_id) && l.cle().is_none_or(|cle| !arrivees.contains(&(l.compte_id.as_str(), cle)))
        });
        let entete = if self.photo { ENTETE_PHOTO } else { ENTETE_AJOUTS };
        let entete = format!("{entete}{} {SANS_DONNEE}\n", self.jour);
        let diagnostic: String = diagnostic.iter().map(|l| format!("{l}\n")).collect();

        creer_dossier(&self.dossier)?;
        let ecrire = |nom: String, octets: &[u8]| ecrire_prive(&self.dossier.join(nom), octets);
        let lignes = comptes.iter().map(LigneCompte::cellules);
        ecrire(format!("comptes-{}.csv", self.jour), &csv(&COLONNES_COMPTES, lignes)?)?;
        ecrire(format!("diagnostic-{}.txt", self.jour), (entete + &diagnostic).as_bytes())?;
        let lignes = self.garde.iter().chain(repris).chain(nouvelles).map(LigneOp::cellules);
        ecrire(format!("operations-{}.csv", self.jour), &csv(&COLONNES_OPS, lignes)?)
    }
}

/// Marque dans `vues` les lignes qui sont une opération connue, absente de `lignes`, à un autre jour : même libellé
/// d'abord, puis la plus proche.
fn retirer_redatees(
    restant: HashMap<Cle, Vec<Empreinte>>,
    couverture: &RangeInclusive<NaiveDate>,
    lignes: &[LigneOp],
    vues: &mut [bool],
) {
    let carte = lignes.iter().any(|l| l.type_compte == "CARD");
    let mut absentes: HashMap<i64, Vec<(NaiveDate, String)>> = HashMap::new();
    for ((date, cts), empreintes) in restant {
        for e in empreintes {
            if let Some(jour) = jour_propre(carte, date, &e).filter(|j| couverture.contains(j)) {
                absentes.entry(cts).or_default().push((jour, e.1));
            }
        }
    }
    let mut paires = Vec::new();
    for (i, l) in lignes.iter().enumerate().filter(|(i, l)| !l.a_venir && !vues[*i]) {
        let (Some(jour), Some((_, cts))) = (l.jour(), l.cle()) else { continue };
        let libelle = l.empreinte().1;
        for (j, (autre, connu)) in absentes.get(&cts).into_iter().flatten().enumerate() {
            let ecart = jour.signed_duration_since(*autre).num_days().unsigned_abs();
            if ecart <= REDATEE {
                paires.push((libelle != *connu, ecart, i, cts, j));
            }
        }
    }
    paires.sort_unstable();
    let mut prises = HashSet::new();
    for (_, _, i, cts, j) in paires {
        if !vues[i] && prises.insert((cts, j)) {
            vues[i] = true;
        }
    }
}

// ---------- fichiers ----------

/// Exports dont le nom commence par `prefixe`, du plus ancien au plus récent : (date dans le nom, chemin).
fn lister(dossier: &Path, prefixe: &str) -> Vec<(String, PathBuf)> {
    let mut trouves: Vec<(String, PathBuf)> = fs::read_dir(dossier)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let nom = e.file_name().into_string().ok()?;
            Some((nom.strip_prefix(prefixe)?.strip_suffix(".csv")?.to_string(), e.path()))
        })
        .collect();
    trouves.sort_by(|a, b| a.1.cmp(&b.1)); // le même ordre que `base.rs`
    trouves
}

/// Vrai si l'export n'apporte que des opérations nouvelles, faux pour une photo de tout l'historique.
fn ajouts_seuls(dossier: &Path, export: &str) -> bool {
    fs::read(dossier.join(format!("diagnostic-{export}.txt"))).is_ok_and(|t| t.starts_with(ENTETE_AJOUTS.as_bytes()))
}

/// Comme le module csv de Python : UTF-8 avec BOM, « ; », CRLF, guillemets seulement si nécessaire.
fn csv<'a, const N: usize>(entete: &[&str; N], lignes: impl Iterator<Item = [&'a str; N]>) -> Result<Vec<u8>> {
    let mut w = csv::WriterBuilder::new()
        .delimiter(b';')
        .terminator(csv::Terminator::CRLF)
        .from_writer("\u{feff}".as_bytes().to_vec());
    w.write_record(entete)?;
    for l in lignes {
        w.write_record(l)?;
    }
    w.into_inner().map_err(|e| anyhow!("{e}"))
}
