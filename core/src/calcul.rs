//! Calculs sur les opérations : virements internes, doublons de carte, séries récurrentes,
//! prochaines échéances, statistiques par mois et couverture du classement.
//!
//! L'ordre des opérations compte (ordre des rowid, puis lignes calculées ajoutées à la fin) :
//! les groupes, compteurs et tris reproduisent l'ordre d'insertion des dictionnaires Python.

use crate::contrat::{Marchand, Qualite};
use crate::libelle::{add_month, euros, iso, merchant, month_key, moyen, purchase_date, py_round};
use chrono::{NaiveDate, TimeDelta};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

pub const A_CLASSER: &str = "À classer";
pub const CARTE_SANS_DETAIL: &str = "Carte (détail indisponible)";
pub const VIREMENTS_ENVOYES: &str = "Virements envoyés";
pub const EPARGNE: &str = "Épargne et placements";
/// Jours d'échéances à venir.
pub const HORIZON: i64 = 45;

#[derive(Debug, Clone)]
pub struct Op {
    pub compte: String,
    pub type_compte: Option<String>,
    /// Date de débit.
    pub date: NaiveDate,
    pub cts: i64,
    /// Libellé normalisé.
    pub label: String,
    pub type_operation: Option<String>,
    /// Compteur `n` de la base (`None` pour les opérations à venir et les lignes calculées).
    pub n: Option<i64>,
    pub moyen: &'static str,
    /// Date de l'achat pour une carte, sinon date de débit.
    pub depense: NaiveDate,
    pub cle: String,
    pub cat: String,
    pub interne: bool,
    pub epargne_cts: i64,
    pub doublon: bool,
}

impl Op {
    pub fn new(
        compte: String,
        type_compte: Option<String>,
        date: NaiveDate,
        cts: i64,
        label: String,
        type_operation: Option<String>,
    ) -> Op {
        let moyen = moyen(type_operation.as_deref(), &label);
        let depense = purchase_date(&label, date);
        let cle = if moyen != "releve_carte" { merchant(&label) } else { "RELEVE CARTE".to_string() };
        Op {
            compte,
            type_compte,
            date,
            cts,
            label,
            type_operation,
            n: None,
            moyen,
            depense,
            cle,
            cat: String::new(),
            interne: false,
            epargne_cts: 0,
            doublon: false,
        }
    }

    /// `type_compte in COURANT` : comptes dont on suit les entrées et sorties.
    pub fn courant(&self) -> bool {
        matches!(self.type_compte.as_deref(), Some("CHECKING" | "CARD"))
    }

    fn type_est(&self, t: &str) -> bool {
        self.type_compte.as_deref() == Some(t)
    }
}

fn jours(a: NaiveDate, b: NaiveDate) -> i64 {
    (a - b).num_days()
}

/// Virements entre ses comptes : même montant opposé, comptes différents, à 3 jours près.
pub fn pair_internal(ops: &mut [Op]) -> usize {
    let mut credits: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, o) in ops.iter().enumerate() {
        if o.cts > 0 {
            credits.entry(o.cts).or_default().push(i);
        }
    }
    let mut ordre: Vec<usize> = (0..ops.len()).collect();
    ordre.sort_by_key(|&i| ops[i].date); // tri stable, comme sorted()
    let mut paires = 0;
    for i in ordre {
        if ops[i].cts >= 0 || ops[i].interne {
            continue;
        }
        let Some(candidats) = credits.get(&-ops[i].cts) else {
            continue;
        };
        for &j in candidats {
            let (o, c) = (&ops[i], &ops[j]);
            if !c.interne && c.compte != o.compte && jours(c.date, o.date).abs() <= 3 {
                let (o_courant, c_courant) = (o.courant(), c.courant());
                ops[i].interne = true;
                ops[j].interne = true;
                paires += 1;
                if o_courant && !c_courant {
                    ops[i].epargne_cts = -ops[i].cts; // du courant vers l'épargne
                } else if !o_courant && c_courant {
                    ops[i].epargne_cts = ops[i].cts; // retrait d'épargne
                }
                break;
            }
        }
    }
    paires
}

/// Le détail d'une carte différée remplace son relevé mensuel dans les dépenses (pas dans les échéances).
/// Si le détail ne couvre pas tout le relevé, le reste compte « sans détail » (ligne ajoutée à la fin).
pub fn mark_card_doubles(ops: &mut Vec<Op>) {
    let mut detail: HashMap<String, i64> = HashMap::new();
    for o in ops.iter() {
        if o.type_est("CARD") {
            *detail.entry(month_key(o.date)).or_insert(0) += o.cts;
        }
    }
    let mut releves: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, o) in ops.iter_mut().enumerate() {
        if o.moyen != "releve_carte" || o.type_est("CARD") {
            continue;
        }
        let mois = month_key(o.date);
        if !detail.contains_key(&mois) {
            continue;
        }
        o.doublon = true;
        match releves.iter_mut().find(|(m, _)| *m == mois) {
            Some((_, groupe)) => groupe.push(i),
            None => releves.push((mois, vec![i])),
        }
    }
    for (mois, groupe) in releves {
        let reste = groupe.iter().map(|&i| ops[i].cts).sum::<i64>() - detail[&mois];
        if reste <= -100 {
            // plus d'un euro débité sans détail
            let dernier = &ops[*groupe.last().expect("groupe non vide")];
            let ligne = Op::new(
                dernier.compte.clone(),
                Some("CARD".into()),
                dernier.date,
                reste,
                "RELEVE CARTE SANS DETAIL".into(),
                Some("CARD_SUMMARY".into()),
            );
            ops.push(ligne);
        }
    }
}

/// Prélèvement ou abonnement mensuel reconnu.
#[derive(Debug, Clone)]
pub struct Serie {
    pub compte: String,
    pub cle: String,
    pub cat: String,
    pub dernier: NaiveDate,
    pub cts: i64,
    pub estime: bool,
    /// Dates de la chaîne mensuelle, la plus récente d'abord.
    pub membres: Vec<NaiveDate>,
}

/// Prélèvements et abonnements mensuels du compte courant, connus à la date `until` (exclue).
pub fn series(ops: &[Op], until: NaiveDate) -> Vec<Serie> {
    chaines(ops.iter().filter(|o| o.type_est("CHECKING")).map(|o| (o, o.date)), until)
}

/// Ce qu'on paie chaque mois à quelqu'un : débits du compte courant et achats de la carte à débit différé (à leur date
/// d'achat), sans les relevés de carte.
pub fn recurrents(ops: &[Op], until: NaiveDate) -> Vec<Serie> {
    let debits = ops.iter().filter(|o| o.cts < 0 && o.moyen != "releve_carte" && o.courant());
    chaines(debits.map(|o| (o, if o.type_est("CARD") { o.depense } else { o.date })), until)
}

/// Même compte, même nom, même sens, même montant à 10 % près, un mois d'écart, trois fois de suite au moins.
fn chaines<'a>(ops: impl Iterator<Item = (&'a Op, NaiveDate)>, until: NaiveDate) -> Vec<Serie> {
    type Cle<'a> = (&'a str, bool, &'a str);
    let mut index: HashMap<Cle, usize> = HashMap::new();
    let mut groupes: Vec<(Cle, Vec<(&Op, NaiveDate)>)> = Vec::new();
    for (o, date) in ops {
        if date >= until || o.interne || o.moyen == "retrait" || o.cle == "?" {
            continue;
        }
        let cle = (o.compte.as_str(), o.cts > 0, o.cle.as_str());
        let i = *index.entry(cle).or_insert_with(|| {
            groupes.push((cle, Vec::new()));
            groupes.len() - 1
        });
        groupes[i].1.push((o, date));
    }
    let mut trouvees = Vec::new();
    for ((compte, _credit, cle), mut groupe) in groupes {
        groupe.sort_by_key(|(_, date)| *date);
        let mut ici: Vec<Serie> = Vec::new();
        let mut restants = groupe.clone();
        // un même nom peut porter plusieurs abonnements (deux contrats, deux applis) : une chaîne par montant
        while let Some((dernier, date)) = restants.pop() {
            if jours(until, date) > 40 {
                break;
            }
            let variable = dernier.moyen == "releve_carte";
            let seuil = dernier.cts.abs() as f64 * 0.10;
            let mut membres = vec![(dernier, date)];
            let mut pris = Vec::new();
            for (i, &(o, d)) in restants.iter().enumerate().rev() {
                if !variable && ((o.cts - dernier.cts).abs() as f64) > seuil {
                    continue;
                }
                let ecart = jours(membres.last().expect("chaîne non vide").1, d);
                if ecart < 26 {
                    continue;
                }
                if ecart > 35 {
                    break;
                }
                membres.push((o, d));
                pris.push(i);
            }
            if membres.len() < 3 {
                continue;
            }
            for i in pris {
                restants.remove(i); // indices décroissants : les suivants restent justes
            }
            let cts = if variable {
                py_round(membres[..3].iter().map(|(o, _)| o.cts).sum::<i64>() as f64 / 3.0)
            } else {
                dernier.cts
            };
            ici.push(Serie {
                compte: compte.to_string(),
                cle: cle.to_string(),
                cat: dernier.cat.clone(),
                dernier: date,
                cts,
                estime: variable,
                membres: membres.iter().map(|(_, d)| *d).collect(),
            });
        }
        if groupe.last().is_some_and(|(o, _)| o.moyen == "carte") {
            // une boutique où l'on va souvent finit toujours par aligner trois tickets proches à un mois d'écart :
            // par carte, l'essentiel des achats doit venir des chaînes trouvées…
            let debut = ici.iter().flat_map(|s| s.membres.last()).min().copied();
            let achats = groupe.iter().filter(|(_, d)| debut.is_some_and(|x| *d >= x)).count();
            if 10 * ici.iter().map(|s| s.membres.len()).sum::<usize>() < 6 * achats {
                continue;
            }
            // … et le même prix payé plus de deux fois par mois est une habitude (le café du matin), pas un abonnement
            let voisins = |s: &Serie| ici.iter().filter(|t| (t.cts - s.cts).abs() * 10 <= s.cts.abs()).count();
            let habitudes: Vec<bool> = ici.iter().map(|s| voisins(s) > 2).collect();
            let mut habitude = habitudes.into_iter();
            ici.retain(|_| !habitude.next().unwrap_or(false));
        }
        trouvees.append(&mut ici);
    }
    trouvees
}

/// Prochaines dates d'une série entre `start` - 5 jours et `end`.
pub fn next_dates(serie: &Serie, start: NaiveDate, end: NaiveDate) -> Vec<NaiveDate> {
    let borne = start - TimeDelta::days(5);
    let mut d = add_month(serie.dernier);
    while d < borne {
        d = add_month(d); // rattrape un mois sauté
    }
    let mut out = Vec::new();
    while d <= end {
        if d >= borne {
            out.push(d);
        }
        d = add_month(d);
    }
    out
}

/// Prédit les échéances du mois avec les seules données d'avant, puis compare à ce qui est arrivé.
/// Renvoie (échéances récurrentes réelles, prévues, fausses alertes).
pub fn backtest(ops: &[Op], month_start: NaiveDate) -> (usize, usize, usize) {
    let month_end = add_month(month_start) - TimeDelta::days(1);
    let predites: Vec<(String, String, NaiveDate)> = series(ops, month_start)
        .into_iter()
        .flat_map(|s| {
            next_dates(&s, month_start, month_end).into_iter().map(move |d| (s.compte.clone(), s.cle.clone(), d))
        })
        .collect();
    // fin des données du compte courant (les achats de la carte différée sont datés du prélèvement, à venir)
    let plus_tard =
        ops.iter().filter(|o| o.type_est("CHECKING")).map(|o| o.date).max().unwrap_or(month_end) + TimeDelta::days(1);
    let mut verite = Vec::new();
    for s in series(ops, plus_tard) {
        let avant = s.membres.iter().filter(|&&d| d < month_start).count();
        for &d in &s.membres {
            if month_start <= d && d <= month_end && avant >= 3 {
                verite.push((s.compte.clone(), s.cle.clone(), d));
            }
        }
    }
    let proche = |a: &(String, String, NaiveDate), b: (&str, &str, NaiveDate)| {
        a.0 == b.0 && a.1 == b.1 && jours(a.2, b.2).abs() <= 5
    };
    let vues = verite.iter().filter(|t| predites.iter().any(|p| proche(t, (&p.0, &p.1, p.2)))).count();
    let reelles: Vec<&Op> = ops.iter().filter(|o| month_start <= o.date && o.date <= month_end).collect();
    let fausses = predites.iter().filter(|p| !reelles.iter().any(|a| proche(p, (&a.compte, &a.cle, a.date)))).count();
    (verite.len(), vues, fausses)
}

/// Compteur à ordre d'insertion (`collections.Counter`).
pub type Compteur = Vec<(String, i64)>;

pub(crate) fn compter(c: &mut Compteur, cle: &str, v: i64) {
    match c.iter_mut().find(|(k, _)| k == cle) {
        Some((_, total)) => *total += v,
        None => c.push((cle.to_string(), v)),
    }
}

/// `Counter.most_common(n)` : tri stable par valeur décroissante, à égalité dans l'ordre d'insertion.
pub fn most_common(c: &Compteur, n: Option<usize>) -> Compteur {
    let mut v = c.clone();
    v.sort_by_key(|x| Reverse(x.1));
    if let Some(n) = n {
        v.truncate(n);
    }
    v
}

#[derive(Debug, Clone, Default)]
pub struct StatMois {
    pub entrees: i64,
    pub sorties: i64,
    pub epargne: i64,
    pub cats: Compteur,
}

/// Entrées, sorties, épargne et sorties par catégorie, par mois de dépense.
pub fn month_stats(ops: &[Op]) -> BTreeMap<String, StatMois> {
    let mut stats: BTreeMap<String, StatMois> = BTreeMap::new();
    for o in ops {
        if o.interne {
            // le côté débit porte le sens : courant -> épargne (+) ou épargne -> courant (-)
            if o.epargne_cts != 0 {
                stats.entry(month_key(o.depense)).or_default().epargne += o.epargne_cts;
            }
            continue;
        }
        if !o.courant() || o.doublon {
            continue;
        }
        let s = stats.entry(month_key(o.depense)).or_default();
        if o.cat == EPARGNE {
            s.epargne -= o.cts;
        } else if o.cts > 0 {
            s.entrees += o.cts;
        } else {
            s.sorties -= o.cts;
            compter(&mut s.cats, &o.cat, -o.cts);
        }
    }
    stats
}

/// Premier mois dont les catégories veulent dire quelque chose : à partir de lui, aucun mois n'a la moitié
/// de ses sorties ou plus en « Carte (détail indisponible) » (paiements CB où la banque ne donne que la ville,
/// relevés de carte sans leurs achats). `None` s'il n'y a rien à couper : tous les mois ont le détail, ou
/// même le dernier ne l'a pas (mieux vaut alors tout montrer que rien).
pub fn debut_categories(stats: &BTreeMap<String, StatMois>) -> Option<String> {
    let flou = |s: &StatMois| {
        let sans_detail = s.cats.iter().find(|(c, _)| c == CARTE_SANS_DETAIL).map_or(0, |c| c.1);
        s.sorties > 0 && 2 * sans_detail >= s.sorties
    };
    let mut debut = None;
    for (mois, s) in stats.iter().rev() {
        if flou(s) {
            return debut;
        }
        debut = Some(mois.clone());
    }
    None
}

/// Sortie du compte courant qui compte dans les dépenses (ni doublon, ni virement interne, ni épargne).
pub fn ligne_de_sortie(o: &Op) -> bool {
    o.courant() && !o.doublon && !o.interne && o.cts < 0 && o.cat != EPARGNE
}

/// Part des sorties depuis `since` restée à classer, carte sans détail, virements envoyés (en %).
pub fn coverage(ops: &[Op], since: NaiveDate) -> Qualite {
    let mut total = 0i64;
    let mut par_cat: HashMap<&str, i64> = HashMap::new();
    for o in ops {
        if ligne_de_sortie(o) && o.depense >= since {
            total -= o.cts;
            *par_cat.entry(&o.cat).or_insert(0) -= o.cts;
        }
    }
    let pct = |c: &str| {
        if total == 0 { 0 } else { py_round((100 * par_cat.get(c).copied().unwrap_or(0)) as f64 / total as f64) }
    };
    Qualite {
        a_classer: pct(A_CLASSER),
        carte_sans_detail: pct(CARTE_SANS_DETAIL),
        virements_envoyes: pct(VIREMENTS_ENVOYES),
    }
}

/// Marchands « À classer » puis « Virements envoyés » des 12 derniers mois (filtres de `show_unclassified`),
/// tous, plus gros total d'abord (à égalité : « À classer » d'abord, puis ordre d'apparition).
pub fn a_classer(ops: &[Op], since: NaiveDate) -> Vec<Marchand> {
    let mut tous = Vec::new();
    for cat in [A_CLASSER, VIREMENTS_ENVOYES] {
        let mut agg: Vec<(String, usize, i64, NaiveDate)> = Vec::new();
        for o in ops {
            if o.cat == cat && o.cts < 0 && o.depense >= since && !o.interne && o.courant() {
                match agg.iter_mut().find(|a| a.0 == o.cle) {
                    Some(a) => {
                        a.1 += 1;
                        a.2 -= o.cts;
                        a.3 = a.3.max(o.depense);
                    }
                    None => agg.push((o.cle.clone(), 1, -o.cts, o.depense)),
                }
            }
        }
        tous.extend(agg.into_iter().map(|(cle, nb, cts, derniere)| (cat, cle, nb, cts, derniere)));
    }
    tous.sort_by_key(|m| Reverse(m.3));
    tous.into_iter()
        .map(|(cat, cle, nb, cts, derniere)| Marchand {
            marchand: cle,
            categorie: cat.to_string(),
            nb,
            montant: euros(cts),
            derniere: iso(derniere),
        })
        .collect()
}
