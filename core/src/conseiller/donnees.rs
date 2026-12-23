//! Ce que les outils montrent à Claude : des agrégats (mois, catégories, enseignes, types de placement) et les prélèvements
//! à venir, jamais la liste des opérations, ni numéro de compte, ni nom ou ISIN d'un titre. Aucun libellé de banque ne sort :
//! il peut porter le nom d'une personne, une ville, ou un texte choisi par un autre. Seuls sortent les mots de l'app, ses
//! catégories et les enseignes de ses règles ; et aucune pour les virements, la santé, le logement, les placements et les
//! revenus.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use chrono::{Datelike, Months, NaiveDate};
use regex::Regex;
use rusqlite::ErrorCode::{DatabaseBusy, DatabaseLocked};
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

use super::APP;
use crate::calcul::{A_CLASSER, CARTE_SANS_DETAIL, EPARGNE, Op};
use crate::contrat::MoisStats;
use crate::libelle::{date_iso, euros, iso, month_key, norm, title};
use crate::regles::{Regle, categorie_de_l_app};
use crate::resume::{self, Analyse};

/// Au-delà, on renonce à attendre la fin d'un import.
const ATTENTE: Duration = Duration::from_secs(10);

/// Erreur écrite pour Claude : aucun chemin de fichier, aucun nom. Les autres ne lui arrivent pas (voir `pour_claude`).
#[derive(Debug)]
pub struct PourClaude(String);

impl std::fmt::Display for PourClaude {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PourClaude {}

fn dire(message: impl Into<String>) -> anyhow::Error {
    PourClaude(message.into()).into()
}

/// Les données de l'app, ou un message clair s'il n'y en a pas encore. L'app et un Claude branché par MCP peuvent lire
/// en même temps : l'un attend que l'autre ait fini d'importer.
fn analyser(racine: &Path) -> Result<Analyse> {
    let aucune = || dire(format!("Aucune donnée pour l'instant. Ouvre {APP} et relie une banque ou importe un relevé."));
    if !racine.is_dir() {
        return Err(aucune()); // rien à lire, et rien à créer pour une simple question
    }
    let fin = Instant::now() + ATTENTE;
    loop {
        match resume::analyser(racine) {
            Ok(a) if a.ops.is_empty() && a.comptes.is_empty() && a.reglages.manuels.is_empty() => return Err(aucune()),
            Err(e) if occupee(&e) && Instant::now() < fin => std::thread::sleep(Duration::from_millis(100)),
            Err(e) if occupee(&e) => return Err(dire(format!("{APP} est en train d'importer des opérations. Réessaie dans une minute."))),
            r => return r,
        }
    }
}

/// La base est tenue par un autre programme (SQLite n'attend pas toujours de lui-même), ou il vient d'y ajouter la
/// colonne qu'on ajoutait aussi.
fn occupee(e: &anyhow::Error) -> bool {
    e.chain().filter_map(|c| c.downcast_ref::<rusqlite::Error>()).any(|c| {
        matches!(c.sqlite_error_code(), Some(DatabaseBusy | DatabaseLocked)) || c.to_string().contains("duplicate column name")
    })
}

fn commercants_masques(categorie: &str) -> bool {
    categorie.starts_with("Virements")
        || matches!(categorie, "Santé" | "Logement et énergie" | "Salaire" | "Aides" | EPARGNE | A_CLASSER | CARTE_SANS_DETAIL)
}

const AUTRE_CATEGORIE: &str = "Autre catégorie";

/// Le nom d'une catégorie que Claude peut lire. Écrite à la main dans regles.csv ou abonnements.csv, elle peut porter celui
/// de quelqu'un (« Pension Julie ») : elle est comptée, sous un nom neutre.
fn categorie_visible<'a>(nom: &'a str, regles: &[Regle]) -> &'a str {
    if nom.is_empty() || categorie_de_l_app(nom, regles) { nom } else { AUTRE_CATEGORIE }
}

/// Achat de titre débité du compte : le libellé dit lequel, par son nom ou son ISIN.
static TITRE_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:TITRES?|BOURSE|OPCVM|SICAV|FCPE?|ETF|PEA|[A-Z]{2}[A-Z0-9]{9}[0-9])\b").unwrap());

/// Le terminal d'un artisan ou d'un vendeur : il encaisse souvent à son nom, qui peut être aussi celui d'une enseigne.
static ARTISAN_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:SUM ?UP|I?ZETTLE)\b").unwrap());

/// Les règles livrées avec l'app : les enseignes et les organismes qu'elle connaît.
fn connues(regles: &[Regle]) -> impl Iterator<Item = &Regle> {
    regles.iter().filter(|r| !r.utilisateur && r.sens != "entree")
}

/// Ce texte parle de santé, de logement, de revenus, d'un titre… : rien de lui ne sort.
fn sensible(texte: &str, regles: &[Regle]) -> bool {
    TITRE_RX.is_match(texte) || connues(regles).any(|r| commercants_masques(&r.categorie) && r.rx.is_match(texte))
}

/// L'enseigne connue que cite ce texte, et rien d'autre de lui : « Boulanger Marie » donne « Boulanger ». Quand elle dit une
/// ville (« TCL »), c'est le nom neutre de sa règle qui sort ; quand c'est aussi un prénom (« Paul »), rien.
fn enseigne<'a>(texte: &'a str, regles: &'a [Regle], moyens: &[&str]) -> Option<&'a str> {
    let (regle, trouve) = connues(regles)
        .filter(|r| r.moyen.is_empty() || r.moyen.split('|').any(|m| moyens.contains(&m)))
        .find_map(|r| r.rx.find(texte).map(|m| (r, m)))?;
    match regle.nom.as_str() {
        "" => Some(trouve.as_str()),
        "-" => None,
        nom => Some(nom),
    }
}

/// Le nom d'une dépense que Claude peut lire, quelle que soit la catégorie où la personne l'a rangée : l'enseigne que l'app
/// connaît, et rien d'autre du libellé. Un artisan qui encaisse à son nom (« SUMUP *MARIE DUPONT ») est compté, pas nommé.
/// Aucun nom pour un virement (il peut aller à une personne), ni pour ce que l'app sait sensible (santé, placements…).
fn nom_visible<'a>(o: &'a Op, regles: &'a [Regle]) -> Option<&'a str> {
    if sensible(&o.label, regles) || ARTISAN_RX.is_match(&o.label) || !matches!(o.moyen, "carte" | "prelevement" | "frais" | "pret" | "autre") {
        return None;
    }
    let moyens = [o.moyen];
    enseigne(&o.cle, regles, &moyens).or_else(|| enseigne(&o.label, regles, &moyens))
}

const MASQUE: &str = "masqué (confidentialité)";

/// Ce que Claude lit à la place de chaque nom de dépense affiché par l'app.
fn noms_visibles(a: &Analyse) -> HashMap<String, String> {
    let mut noms = HashMap::new();
    for o in a.ops.iter().filter(|o| o.cts < 0) {
        let affiche = norm(&title(&o.cle));
        // un seul paiement à taire suffit à masquer le nom
        if let Some(nom) = nom_visible(o, &a.regles).filter(|_| !commercants_masques(&o.cat)) {
            noms.entry(affiche).or_insert_with(|| title(nom));
        } else {
            noms.insert(affiche, MASQUE.to_string());
        }
    }
    noms
}

fn arrondi(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Une date lue dans un export ou dans son nom : rien d'autre qu'une date ne sort.
fn date_sure(texte: Option<&str>) -> Option<String> {
    texte.and_then(date_iso).map(iso)
}

/// Le type d'un compte, parmi ceux que l'app connaît : un export fait à la main peut y mettre autre chose.
fn nom_compte(type_compte: &str) -> &'static str {
    match type_compte {
        "CHECKING" => "Compte courant",
        "SAVINGS" => "Épargne bancaire (livret ou compte d'épargne)",
        "CARD" => "Carte à débit différé (encours)",
        "MARKET" => "Placements (PEA, compte-titres, assurance-vie…)",
        "LOAN" => "Crédit",
        _ => "Autre compte",
    }
}

/// Premier jour du mois, 11 mois avant celui d'`aujourd_hui` : la fenêtre fait 12 mois avec le mois en cours.
fn debut_fenetre(aujourd_hui: NaiveDate) -> NaiveDate {
    aujourd_hui.with_day(1).and_then(|d| d.checked_sub_months(Months::new(11))).unwrap_or(aujourd_hui)
}

/// Résumé du budget : soldes, 12 derniers mois complets, moyennes, mois en cours, prélèvements prévus, abonnements.
pub fn budget(racine: &Path, aujourd_hui: NaiveDate) -> Result<Value> {
    let a = analyser(racine)?;
    let p = resume::construire_payload(&a, aujourd_hui, String::new());
    let courant = month_key(aujourd_hui);
    let passes: Vec<&MoisStats> = p.mois.iter().filter(|m| m.mois < courant).collect();
    let complets = &passes[passes.len().saturating_sub(12)..];
    let fiable = |mois: &str| p.categories_depuis.as_deref().is_none_or(|d| mois >= d);
    let visible = |nom: &'_ str| categorie_visible(nom, &a.regles).to_string();
    let categories = |m: &MoisStats| -> Value {
        if !fiable(&m.mois) {
            return Value::Null;
        }
        let mut totaux: BTreeMap<String, f64> = BTreeMap::new();
        for c in &m.categories {
            *totaux.entry(visible(&c.nom)).or_default() += c.montant;
        }
        totaux.into_iter().map(|(nom, v)| (nom, json!(arrondi(v)))).collect()
    };
    let ligne = |m: &MoisStats| {
        json!({"mois": m.mois, "entrees": m.entrees, "sorties": m.sorties, "epargne": m.epargne, "categories": categories(m)})
    };

    let n = complets.len().max(1) as f64;
    let moyenne = |f: fn(&MoisStats) -> f64| arrondi(complets.iter().map(|m| f(m)).sum::<f64>() / n);
    let lisibles: Vec<&&MoisStats> = complets.iter().filter(|m| fiable(&m.mois)).collect();
    let mut par_categorie: BTreeMap<String, f64> = BTreeMap::new();
    for m in &lisibles {
        for c in &m.categories {
            *par_categorie.entry(visible(&c.nom)).or_default() += c.montant;
        }
    }
    let mut moyennes_categories: Vec<(String, f64)> =
        par_categorie.into_iter().map(|(nom, total)| (nom, total / lisibles.len().max(1) as f64)).collect();
    moyennes_categories.sort_by(|x, y| y.1.total_cmp(&x.1));

    let mut en_cours = p.mois.iter().find(|m| m.mois == courant).map(ligne);
    if let Some(e) = en_cours.as_mut() {
        e["jusqu_au"] = json!(iso(aujourd_hui));
    }
    Ok(json!({
        "aujourd_hui": iso(aujourd_hui),
        "dernier_export": date_sure(p.export_du.as_deref()),
        "comptes": p.comptes.iter()
            .map(|c| json!({"type": nom_compte(&c.type_compte), "solde": c.solde, "solde_au": date_sure(c.solde_au.as_deref())}))
            .collect::<Vec<_>>(),
        "solde_compte_courant": p.resume.solde_courant,
        "a_depenser_avant_la_paie": p.libre,
        "point_bas_prevu": p.resume.point_bas,
        "mois": complets.iter().map(|m| ligne(m)).collect::<Vec<_>>(),
        "moyennes_par_mois": {
            "sur_mois": complets.len(),
            "entrees": moyenne(|m| m.entrees),
            "sorties": moyenne(|m| m.sorties),
            "epargne": moyenne(|m| m.epargne),
            "categories_sur_mois": lisibles.len(),
            "categories": moyennes_categories.iter()
                .map(|(nom, v)| json!({"nom": nom, "par_mois": arrondi(*v)}))
                .collect::<Vec<_>>(),
        },
        "mois_en_cours": en_cours,
        "prelevements_prevus": p.resume.echeances.iter()
            .map(|e| json!({"date": e.date, "categorie": visible(&e.categorie), "montant": e.montant, "estime": e.estime}))
            .collect::<Vec<_>>(),
        "abonnements": abonnements(racine, &a),
        "pct_des_sorties_mal_classees": {
            "a_classer": p.flou.a_classer,
            "carte_sans_detail": p.flou.carte_sans_detail,
            "virements_envoyes": p.flou.virements_envoyes,
        },
        "lexique": "entrees = revenus reçus ; sorties = dépenses du compte courant et de la carte (hors épargne et \
virements entre ses comptes) ; epargne = argent mis de côté, net des retraits ; catégories en positif ; categories \
null = mois où la banque ne donnait pas le détail des paiements par carte ; prelevements_prevus : 45 prochains jours, \
montants négatifs = débits ; a_depenser_avant_la_paie = ce que l'app affiche : montant = solde le plus bas d'ici la paie, \
prélèvements prévus (promis) déduits.",
    }))
}

/// Le nom d'un abonnement que Claude peut lire. La personne l'a peut-être tapé ou changé (« Loyer Mme Martin ») : il n'en
/// sort que l'enseigne connue de ses opérations, ou celle qu'il cite.
fn nom_abonnement(ecrit: &str, categorie: &str, visibles: &HashMap<String, String>, regles: &[Regle]) -> String {
    let cle = norm(ecrit);
    if commercants_masques(categorie) || sensible(&cle, regles) {
        return MASQUE.into();
    }
    visibles.get(&cle).cloned().or_else(|| enseigne(&cle, regles, &["carte", "prelevement"]).map(title)).unwrap_or_else(|| MASQUE.into())
}

/// Abonnements de `abonnements.csv` (sans les notes). L'app y ajoute aussi ce qu'elle reconnaît dans les opérations.
fn abonnements(racine: &Path, a: &Analyse) -> Value {
    let Ok(texte) = fs::read_to_string(racine.join("abonnements.csv")) else {
        return Value::Null;
    };
    let visibles = noms_visibles(a);
    let mut liste = Vec::new();
    for brute in texte.trim_start_matches('\u{feff}').lines() {
        let t = brute.trim();
        if t.is_empty() || t.starts_with('#') || t.to_lowercase().starts_with("nom;") {
            continue;
        }
        let c: Vec<&str> = t.split(';').map(str::trim).collect();
        let champ = |i: usize| c.get(i).copied().unwrap_or("");
        // une case qui contient autre chose que ce qu'elle annonce ne sort pas ; l'écran Abonnements ne la lit pas non plus
        let Some(montant) = nombre(champ(1)) else { continue };
        let rythme = match champ(2).to_lowercase().as_str() {
            "" | "mois" | "mensuel" => "mois",
            "an" | "annuel" | "année" | "annee" => "an",
            _ => continue,
        };
        let mut ligne = json!({
            "nom": nom_abonnement(champ(0), champ(5), &visibles, &a.regles),
            "montant": montant,
            "rythme": rythme,
            "categorie": categorie_visible(champ(5), &a.regles),
        });
        for (cle, i) in [("debut", 6), ("fin", 7)] {
            if let Some(d) = date_iso(champ(i)) {
                ligne[cle] = json!(iso(d));
            }
        }
        liste.push(ligne);
    }
    Value::Array(liste)
}

/// Détail d'une catégorie sur 12 mois (mois en cours compris) : montants par mois et principales enseignes. Celles vues
/// une seule fois sont regroupées : une ligne « nom, mois, montant » serait l'opération elle-même. Un commerce que l'app ne
/// connaît pas est compté, jamais nommé.
pub fn categorie(racine: &Path, aujourd_hui: NaiveDate, nom: &str) -> Result<Value> {
    let a = analyser(racine)?;
    let debut = debut_fenetre(aujourd_hui);
    let compte = |o: &Op| o.courant() && !o.doublon && !o.interne && o.depense >= debut && o.depense <= aujourd_hui;
    let ops: Vec<&Op> = a.ops.iter().filter(|o| compte(o) && categorie_visible(&o.cat, &a.regles) == nom).collect();
    if ops.is_empty() {
        let mut connues: Vec<&str> =
            a.ops.iter().filter(|o| compte(o) && o.cts < 0).map(|o| categorie_visible(&o.cat, &a.regles)).collect();
        connues.sort_unstable();
        connues.dedup();
        return Err(dire(format!(
            "Aucune opération « {nom} » sur les 12 derniers mois. Catégories de dépenses présentes : {}.",
            connues.join(", ")
        )));
    }

    let mut par_mois: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let mut m = debut;
    while m <= aujourd_hui {
        par_mois.insert(month_key(m), (0, 0));
        m = m.checked_add_months(Months::new(1)).unwrap_or(NaiveDate::MAX);
    }
    let mut commercants: BTreeMap<&str, (usize, i64, NaiveDate)> = BTreeMap::new();
    let mut sans_nom = (0, 0);
    for o in &ops {
        let e = par_mois.entry(month_key(o.depense)).or_default();
        if o.cts < 0 {
            e.0 -= o.cts;
            if let Some(nom) = nom_visible(o, &a.regles) {
                let c = commercants.entry(nom).or_insert((0, 0, o.depense));
                c.0 += 1;
                c.1 -= o.cts;
                c.2 = c.2.max(o.depense);
            } else {
                sans_nom.0 += 1;
                sans_nom.1 -= o.cts;
            }
        } else {
            e.1 += o.cts;
        }
    }
    let sorties: i64 = par_mois.values().map(|v| v.0).sum();
    let entrees: i64 = par_mois.values().map(|v| v.1).sum();
    let mut r = json!({
        "categorie": nom,
        "du": iso(debut),
        "au": iso(aujourd_hui),
        "par_mois": par_mois.iter()
            .map(|(mois, (s, e))| json!({"mois": mois, "sorties": euros(*s), "entrees": euros(*e)}))
            .collect::<Vec<_>>(),
        "total_sorties": euros(sorties),
        "total_entrees": euros(entrees),
        "moyenne_sorties_par_mois": arrondi(euros(sorties) / par_mois.len().max(1) as f64),
    });
    if commercants_masques(nom) {
        r["commercants"] = json!("non détaillés pour cette catégorie (confidentialité)");
        return Ok(r);
    }
    if sans_nom.0 > 0 {
        r["paiements_sans_nom"] = json!({
            "nombre": sans_nom.0,
            "total": euros(sans_nom.1),
            "raison": "commerce que l'app ne connaît pas, virement ou sujet sensible (confidentialité)",
        });
    }
    if !commercants.is_empty() {
        let (mut liste, uniques): (Vec<_>, Vec<_>) = commercants.into_iter().partition(|(_, (nb, ..))| *nb > 1);
        if !uniques.is_empty() {
            let total: i64 = uniques.iter().map(|(_, (_, cts, _))| cts).sum();
            r["commercants_vus_une_fois"] = json!({"nombre": uniques.len(), "total": euros(total)});
        }
        liste.sort_by(|x, y| y.1.1.cmp(&x.1.1).then(x.0.cmp(y.0)));
        r["commercants"] = json!(
            liste
                .iter()
                .take(12)
                .map(|(nom, (nb, cts, dernier))| {
                    json!({"nom": nom, "paiements": nb, "total": euros(*cts), "dernier_mois": month_key(*dernier)})
                })
                .collect::<Vec<_>>()
        );
    }
    Ok(r)
}

// ---------- placements ----------

#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    pub nom: String,
    pub isin: String,
    /// Type de placement : le seul détail d'une ligne que Claude reçoit.
    pub genre: &'static str,
    pub quantite: Option<f64>,
    pub cours: Option<f64>,
    pub prix_revient: Option<f64>,
    pub valeur: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Portefeuille {
    pub positions: Vec<Position>,
    /// Espèces du compte. `None` quand l'export n'en dit rien (pytr ne les écrit pas) : inconnues, pas zéro.
    pub liquidites: Option<f64>,
    /// Le fichier a une colonne « Type » ; sinon les types sont déduits des noms et des ISIN.
    pub types_declares: bool,
}

/// Dossier des exports de portefeuille : Trade Republic (par pytr), ou un tableau fait à la main.
pub fn dossier_portefeuille(racine: &Path) -> PathBuf {
    racine.join("trade-republic")
}

/// Répartition des placements par type, d'après le CSV le plus récent. Jamais le nom ni l'ISIN d'un titre : Claude n'a
/// pas d'avis à donner dessus, donc pas besoin de les connaître.
pub fn portefeuille(racine: &Path) -> Result<Value> {
    let Some((f, date)) = dernier_export_portefeuille(racine) else {
        return Ok(json!({
            "disponible": false,
            "explication": format!("Pas encore d'export de ses placements. Il se range en CSV dans le dossier \
trade-republic des données de {APP} (depuis l'onglet Assistant) : celui de pytr (`pytr portfolio -o …`) ou un tableau \
Nom;ISIN;Type;Quantité;Cours;Prix de revient;Valeur."),
        }));
    };
    let nom_fichier = f.file_name().and_then(|n| n.to_str()).unwrap_or("export").to_string();
    let texte = fs::read_to_string(&f).with_context(|| format!("lecture de {nom_fichier}"))?;
    let p = lire_portefeuille(&texte).with_context(|| format!("{nom_fichier} illisible"))?;
    let titres: f64 = p.positions.iter().map(|x| x.valeur).sum();
    let total = titres + p.liquidites.unwrap_or(0.0);
    let pct = |v: f64| if total > 0.0 { arrondi(v / total * 100.0) } else { 0.0 };

    // par type : nombre de lignes, valeur, prix d'achat (inconnu dès qu'il manque à une ligne)
    let mut par_type: BTreeMap<&str, (usize, f64, Option<f64>)> = BTreeMap::new();
    for x in &p.positions {
        let t = par_type.entry(x.genre).or_insert((0, 0.0, Some(0.0)));
        t.0 += 1;
        t.1 += x.valeur;
        t.2 = t.2.and_then(|achat| Some(achat + x.quantite? * x.prix_revient?));
    }
    let investi: Option<f64> = par_type.values().map(|t| t.2).sum();
    let mut par_type: Vec<_> = par_type.into_iter().collect();
    par_type.sort_by(|x, y| y.1.1.total_cmp(&x.1.1));
    let mut v = json!({
        "disponible": true,
        "date_export": iso(date),
        "par_type": par_type.iter()
            .map(|(genre, (lignes, valeur, achat))| json!({
                "type": genre,
                "lignes": lignes,
                "valeur": arrondi(*valeur),
                "part_pct": pct(*valeur),
                "plus_value_latente": achat.map(|a| arrondi(valeur - a)),
                "plus_value_latente_pct": achat.filter(|a| *a > 0.0).map(|a| arrondi((valeur / a - 1.0) * 100.0)),
            }))
            .collect::<Vec<_>>(),
        "types": if p.types_declares { "écrits dans son fichier" } else { "déduits des noms et des ISIN : approximatifs" },
        "valeur_titres": arrondi(titres),
        "liquidites": p.liquidites.map(arrondi),
        "total": arrondi(total),
        "investi": investi.map(arrondi),
        "plus_value_latente": investi.map(|i| arrondi(titres - i)),
        "plus_grosse_ligne_pct": p.positions.iter().map(|x| x.valeur).max_by(f64::total_cmp).map(pct),
    });
    if p.liquidites.is_none() {
        v["liquidites_note"] = json!(
            "Espèces inconnues : son export n'en contient pas (pytr ne les écrit pas). Le total et les parts ne \
comptent que les titres. Si ses espèces comptent pour ta réponse, demande-lui son solde ; il peut aussi l'ajouter en \
dernière ligne du fichier : Espèces;;;;;montant."
        );
    }
    Ok(v)
}

/// Type d'un placement : celui du fichier s'il le donne, sinon ce que disent le nom et l'ISIN. Dans le doute,
/// « Autres » : un type inconnu vaut mieux qu'un type faux.
fn type_de_placement(declare: &str, nom: &str, isin: &str) -> &'static str {
    const ACTIONS: &str = "Actions";
    const FONDS: &str = "ETF et fonds";
    const OBLIGATIONS: &str = "Obligations";
    const CRYPTO: &str = "Crypto-actifs";
    const AUTRES: &str = "Autres ou type inconnu";
    let declare = cle_colonne(declare);
    if !declare.is_empty() {
        let dit = |mots: &[&str]| mots.iter().any(|m| declare.contains(m));
        return if dit(&["crypto"]) {
            CRYPTO
        } else if dit(&["obligation", "bond"]) {
            OBLIGATIONS
        } else if dit(&["etf", "fonds", "fund", "tracker", "opcvm", "sicav", "fcp"]) {
            FONDS
        } else if dit(&["action", "stock", "share", "equity"]) {
            ACTIONS
        } else {
            AUTRES
        };
    }
    let mots: Vec<String> = nom.split(|c: char| !c.is_alphanumeric()).map(cle_colonne).filter(|m| !m.is_empty()).collect();
    let a = |liste: &[&str]| mots.iter().any(|m| liste.contains(&m.as_str()));
    let pays = |codes: &[&str]| codes.iter().any(|c| isin.starts_with(c));
    if pays(&["XF000", "XT"]) || matches!(mots.as_slice(), [m] if ["bitcoin", "ethereum", "solana", "xrp", "cardano"].contains(&m.as_str())) {
        CRYPTO
    } else if nom.contains('%') || a(&["obligation", "obligations", "bond", "bonds"]) {
        OBLIGATIONS
    } else if a(&["acc", "dist", "etf", "etc", "ucits", "msci", "stoxx", "ftse", "index", "tracker", "fonds", "fund", "sicav", "opcvm"]) {
        FONDS
    } else if isin.len() == 12 && !pays(&["IE", "LU", "X"]) && !a(&["call", "put", "turbo", "warrant", "knock", "long", "short"]) {
        ACTIONS // Irlande et Luxembourg : surtout des fonds, mais aussi des sociétés
    } else {
        AUTRES
    }
}

/// Le CSV le plus récemment modifié du dossier des exports de portefeuille, avec sa date.
pub fn dernier_export_portefeuille(racine: &Path) -> Option<(PathBuf, NaiveDate)> {
    fs::read_dir(dossier_portefeuille(racine))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("csv")))
        .filter_map(|p| {
            let quand = fs::metadata(&p).and_then(|m| m.modified()).ok()?;
            Some((p, chrono::DateTime::<chrono::Local>::from(quand)))
        })
        .max_by_key(|(_, quand)| *quand)
        .map(|(p, quand)| (p, quand.date_naive()))
}

/// Lit un export de portefeuille : celui de pytr (`Name;ISIN;quantity;price;avgCost;netValue`, nombres avec ou
/// sans `--decimal-localization`) ou un tableau à la main aux colonnes équivalentes en français, avec une colonne
/// « Type » en plus si on veut. Une ligne « Espèces » (ou sans ISIN ni quantité) compte comme liquidités.
pub fn lire_portefeuille(texte: &str) -> Result<Portefeuille> {
    let illisible = |raison: &str| dire(format!("Le dernier export de ses placements est illisible : {raison}."));
    let texte = texte.trim_start_matches('\u{feff}');
    let entete = texte.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).ok_or_else(|| illisible("le fichier est vide"))?;
    let sep = if entete.contains(';') {
        b';'
    } else if entete.contains('\t') {
        b'\t'
    } else {
        b','
    };
    let mut lecteur = csv::ReaderBuilder::new()
        .delimiter(sep)
        .flexible(true)
        .comment(Some(b'#'))
        .trim(csv::Trim::All)
        .from_reader(texte.as_bytes());
    let cols: Vec<String> = lecteur.headers()?.iter().map(cle_colonne).collect();
    let trouver = |noms: &[&str]| cols.iter().position(|c| noms.contains(&c.as_str()));
    let i_nom = trouver(&["name", "nom", "titre", "libelle", "instrument"]).ok_or_else(|| illisible("il manque la colonne du nom (Name ou Nom)"))?;
    let i_isin = trouver(&["isin"]);
    let i_type = trouver(&["type", "genre", "classe", "classedactif", "assetclass"]);
    let i_quantite = trouver(&["quantity", "quantite", "qte", "parts", "nombre"]);
    let i_cours = trouver(&["price", "prix", "cours", "dernierprix"]);
    let i_revient = trouver(&["avgcost", "averagebuyin", "prixderevient", "pru", "prixmoyen", "coutmoyen"]);
    let i_valeur = trouver(&["netvalue", "value", "valeur", "montant", "valorisation", "valeurtotale", "total"]);

    let mut p = Portefeuille { types_declares: i_type.is_some(), ..Portefeuille::default() };
    for ligne in lecteur.records() {
        let ligne = ligne?;
        let champ = |i: Option<usize>| i.and_then(|i| ligne.get(i)).unwrap_or("");
        let nom = champ(Some(i_nom)).to_string();
        let quantite = nombre(champ(i_quantite));
        let cours = nombre(champ(i_cours));
        let Some(valeur) = nombre(champ(i_valeur)).or_else(|| Some(quantite? * cours?)) else { continue };
        let isin = champ(i_isin).to_uppercase();
        if est_liquidite(&nom) || (isin.is_empty() && quantite.is_none()) {
            *p.liquidites.get_or_insert(0.0) += valeur;
            continue;
        }
        let genre = type_de_placement(champ(i_type), &nom, &isin);
        p.positions.push(Position { nom, isin, genre, quantite, cours, prix_revient: nombre(champ(i_revient)), valeur });
    }
    if p.positions.is_empty() && p.liquidites.is_none() {
        return Err(illisible("aucune ligne n'a un nom et une valeur, ou une quantité et un cours"));
    }
    Ok(p)
}

/// `Prix de revient` -> `prixderevient`.
fn cle_colonne(s: &str) -> String {
    s.nfd().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase()
}

fn est_liquidite(nom: &str) -> bool {
    let n = cle_colonne(nom);
    ["especes", "cash", "liquidite"].iter().any(|x| n.starts_with(x))
}

/// `1234.56`, `1 234,56`, `1.234,56 €`, `1,234.56` -> 1234.56.
fn nombre(s: &str) -> Option<f64> {
    let t: String = s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '€' | '$' | '\u{a0}' | '\u{202f}')).collect();
    if t.is_empty() {
        return None;
    }
    let t = match (t.rfind(','), t.rfind('.')) {
        (Some(v), Some(p)) if v > p => t.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => t.replace(',', ""),
        (Some(_), None) => t.replace(',', "."),
        _ => t,
    };
    t.parse::<f64>().ok().filter(|x| x.is_finite())
}
