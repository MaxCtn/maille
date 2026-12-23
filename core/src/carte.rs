//! Ce que la carte à débit différé va prélever.
//!
//! Les achats déjà faits sont connus : ce sont eux qu'on annonce. La moyenne des derniers relevés ne sert qu'à ce qu'on
//! ne sait pas encore : les prochains achats d'une carte toujours en différé, ou un détail que la banque ne donne pas.

use crate::banque::debit_carte;
use crate::calcul::{Op, Serie, next_dates};
use crate::libelle::py_round;
use chrono::{NaiveDate, TimeDelta};
use std::collections::{BTreeMap, BTreeSet};

/// Deux dates à 15 jours près parlent du même relevé : il y en a un par mois, prélevé un peu avant ou un peu après le
/// dernier jour du mois selon la banque et les week-ends.
const MEME_RELEVE: TimeDelta = TimeDelta::days(15);
/// Achats débités un par un, après des mois sans aucun, à partir desquels la carte a changé.
const ACHATS_DIRECTS: usize = 5;

/// Prélèvement de carte à venir. `estime` : au moins une partie n'est pas connue.
pub struct Debit {
    pub date: NaiveDate,
    pub cts: i64,
    pub estime: bool,
}

fn meme_releve(a: NaiveDate, b: NaiveDate) -> bool {
    (a - b).abs() <= MEME_RELEVE
}

/// Achat ou remboursement d'une carte à débit différé, daté du jour où la banque le prélèvera.
pub fn differe(o: &Op) -> bool {
    o.type_compte.as_deref() == Some("CARD") && o.moyen != "releve_carte"
}

fn releve(o: &Op) -> bool {
    o.type_compte.as_deref() == Some("CHECKING") && o.moyen == "releve_carte"
}

/// Prélèvements de carte entre `aujourd_hui` et `fin`. `releves` : les séries de relevés mensuels (`series`).
pub fn debits(ops: &[Op], a_venir: &[Op], releves: &[Serie], aujourd_hui: NaiveDate, fin: NaiveDate, arrete: u32) -> Vec<Debit> {
    let achats = || ops.iter().chain(a_venir).filter(|o| differe(o));
    let annonce = |d: NaiveDate| a_venir.iter().any(|o| releve(o) && meme_releve(o.date, d));
    let paye = |d: NaiveDate| ops.iter().any(|o| releve(o) && meme_releve(o.date, d));

    let mut connus: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for o in achats().filter(|o| aujourd_hui <= o.date && o.date <= fin && !paye(o.date) && !annonce(o.date)) {
        *connus.entry(o.date).or_default() += o.cts;
    }

    // cartes dont on voit les achats : au moins un dans les deux derniers relevés
    let detail: BTreeSet<&str> = achats()
        .filter(|o| releves.iter().any(|s| s.membres.iter().take(2).any(|m| meme_releve(o.date, *m))))
        .map(|o| o.compte.as_str())
        .collect();
    let passages: Vec<Option<NaiveDate>> =
        releves.iter().map(|s| retour_immediat(ops, s, !detail.is_empty(), aujourd_hui, arrete)).collect();
    let mut moyennes: Vec<(NaiveDate, i64)> = Vec::new();
    for (serie, passage) in releves.iter().zip(&passages) {
        for d in next_dates(serie, aujourd_hui, fin).into_iter().filter(|d| *d >= aujourd_hui && !annonce(*d)) {
            let part = passage.map_or(1.0, |jour| part_differee(d, jour, arrete));
            moyennes.push((d, py_round(serie.cts as f64 * part)));
        }
    }

    // tout est connu si on a le détail de chaque carte et si aucun achat ne peut plus s'ajouter : la carte est repassée
    // en débit immédiat, ou elle en est déjà au relevé suivant
    let tout_connu = |d: NaiveDate| {
        !detail.is_empty()
            && releves.len() <= detail.len()
            && (passages.iter().all(Option::is_some)
                || detail.iter().all(|c| achats().any(|o| o.compte == *c && o.date > d + MEME_RELEVE)))
    };

    let mut debits = Vec::new();
    for (date, cts) in connus {
        let (memes, autres): (Vec<_>, Vec<_>) = moyennes.into_iter().partition(|(d, _)| meme_releve(*d, date));
        moyennes = autres;
        let moyenne: i64 = memes.iter().map(|(_, m)| m).sum();
        let estime = !memes.is_empty() && !tout_connu(date) && moyenne < cts;
        debits.push(Debit { date, cts: if estime { moyenne } else { cts }, estime });
    }
    let restantes = moyennes.into_iter().filter(|(d, _)| !tout_connu(*d));
    debits.extend(restantes.map(|(date, cts)| Debit { date, cts, estime: true }));
    debits.retain(|d| d.cts != 0);
    debits
}

/// Jour où la carte est repassée en débit immédiat ; `None` si elle est toujours en différé, ou si rien ne le dit.
///
/// En différé, seul le relevé du mois passe sur le compte. Quand les achats s'y mettent un par un, la carte a changé.
/// Qui se sert aussi d'une carte à débit immédiat en a tous les mois : là, il n'y a rien à conclure.
///
/// Sans le `detail` de la carte différée, rien ne dit si elle sert encore à côté d'une nouvelle : les achats directs
/// doivent alors peser à peu près autant que ses relevés, et ces relevés s'arrêter.
fn retour_immediat(ops: &[Op], serie: &Serie, detail: bool, aujourd_hui: NaiveDate, arrete: u32) -> Option<NaiveDate> {
    let achat = |o: &&Op| o.moyen == "carte" && o.cts < 0;
    let directs = || ops.iter().filter(achat).filter(|o| o.compte == serie.compte);
    // le dernier mois sans aucun achat direct, d'un relevé (`m[1]`) au suivant (`m[0]`)
    let calme = serie.membres.windows(2).find(|m| !directs().any(|o| m[1] < o.depense && o.depense <= m[0]))?;
    let premier = directs().map(|o| o.depense).filter(|d| *d > calme[0]).min()?;
    // les deux façons de débiter peuvent se croiser quelques jours : on part du dernier achat encore différé
    let dernier_differe = ops.iter().filter(achat).filter(|o| differe(o)).map(|o| o.depense).max();
    let jour = dernier_differe.map_or(premier, |d| premier.max(d + TimeDelta::days(1)));
    let depuis: Vec<i64> = directs().filter(|o| o.depense >= jour).map(|o| o.cts).collect();
    let par_mois = 30 * depuis.iter().sum::<i64>() / ((aujourd_hui - jour).num_days() + 1).max(1);
    let remplacee = || 4 * par_mois <= 3 * serie.cts && serie.dernier <= debit_carte(jour, arrete) + MEME_RELEVE;
    (depuis.len() >= ACHATS_DIRECTS && (detail || remplacee())).then_some(jour)
}

/// Part d'un relevé qui vient d'achats faits avant ce jour, au prorata des jours.
fn part_differee(date: NaiveDate, jour: NaiveDate, arrete: u32) -> f64 {
    let achats: Vec<NaiveDate> =
        (0..75).map(|n| date - TimeDelta::days(n)).filter(|d| meme_releve(debit_carte(*d, arrete), date)).collect();
    achats.iter().filter(|d| **d < jour).count() as f64 / achats.len().max(1) as f64
}
