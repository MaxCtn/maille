//! Assemblage : import, classement, `resume.json`, puis le `Payload` envoyé à l'interface.

use crate::banque::{ARRETE_CARTE, arrete_carte};
use crate::base::{LigneCompte, charger_comptes, charger_ops, creer_dossier, creer_fichier, importer, ouvrir_base};
use crate::calcul::{
    A_CLASSER, CARTE_SANS_DETAIL, HORIZON, Op, a_classer, backtest, coverage, debut_categories, mark_card_doubles, month_stats,
    EPARGNE, most_common, next_dates, pair_internal, recurrents, series,
};
use crate::carte;
use crate::comptes::{Reglages, nom_affiche};
use crate::contrat::{
    CategorieMontant, Compte, Echeance, Historique, Libre, MoisCourant, MoisStats, OperationVue, Paie, Payload, PointBas, Recurrent, Resume,
};
use crate::libelle::{euros, iso, month_key, norm, title};
use crate::regles::{CATEGORIES_ENTETE, Regle, ajouter_regle, categorize, charger_regles};
use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate, TimeDelta};
use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::path::Path;

/// Tout ce qu'un import produit : opérations classées, opérations annoncées, comptes.
pub struct Analyse {
    pub ops: Vec<Op>,
    pub a_venir: Vec<Op>,
    pub regles: Vec<Regle>,
    pub comptes: Vec<LigneCompte>,
    /// Comptes saisis à la main et noms choisis.
    pub reglages: Reglages,
    /// Dernier jour du mois où un achat part avec le relevé de carte du mois.
    pub arrete: u32,
    pub ajoutees: usize,
    /// Date du dernier export ; vide s'il n'y en a encore aucun.
    pub export: String,
    pub paires: usize,
}

/// Importe les exports de `dossier_exports(racine)` dans `racine/finances.db`, puis classe tout (même ordre que `main`).
pub fn analyser(racine: &Path) -> Result<Analyse> {
    creer_dossier(racine)?;
    let mut base = ouvrir_base(&racine.join("finances.db"))?;
    let (ajoutees, export) = importer(&mut base, &crate::dossier_exports(racine))?;
    let mut ops = charger_ops(&base, "operations")?;
    let regles = charger_regles(racine)?;
    let paires = pair_internal(&mut ops);
    mark_card_doubles(&mut ops);
    for o in ops.iter_mut() {
        o.cat = categorize(o, &regles);
    }
    let mut a_venir = charger_ops(&base, "a_venir")?;
    for o in a_venir.iter_mut() {
        o.cat = categorize(o, &regles);
    }
    let comptes = charger_comptes(&base)?;
    let reglages = crate::comptes::lire(racine)?;
    // un réglage illisible n'empêche pas d'ouvrir l'app : la mise à jour le signale
    let arrete = arrete_carte(racine).unwrap_or(ARRETE_CARTE);
    Ok(Analyse { ops, a_venir, regles, comptes, reglages, arrete, ajoutees, export, paires })
}

fn categories_montants(c: &[(String, i64)]) -> Vec<CategorieMontant> {
    c.iter().map(|(nom, v)| CategorieMontant { nom: nom.clone(), montant: euros(*v) }).collect()
}

/// `build_resume` : mois courant, 6 mois d'historique, échéances à 45 jours, solde et point bas prévus.
pub fn construire_resume(a: &Analyse, aujourd_hui: NaiveDate, genere_le: String) -> Resume {
    let fin = aujourd_hui + TimeDelta::days(HORIZON);
    let mut echeances: Vec<Echeance> = Vec::new();
    let (releves, prelevements): (Vec<_>, Vec<_>) =
        series(&a.ops, aujourd_hui + TimeDelta::days(1)).into_iter().partition(|s| s.estime);
    for s in prelevements {
        for d in next_dates(&s, aujourd_hui, fin) {
            // déjà annoncée par la banque (à venir) : on ne la compte pas deux fois
            let annoncee = a
                .a_venir
                .iter()
                .any(|o| o.cle == s.cle && (o.cts > 0) == (s.cts > 0) && (o.date - d).num_days().abs() <= 5);
            if d >= aujourd_hui && !annoncee {
                echeances.push(Echeance {
                    date: iso(d),
                    libelle: title(&s.cle),
                    categorie: s.cat.clone(),
                    montant: euros(s.cts),
                    estime: false,
                    source: "recurrent".into(),
                    jours: 0,
                });
            }
        }
    }
    for d in carte::debits(&a.ops, &a.a_venir, &releves, aujourd_hui, fin, a.arrete) {
        echeances.push(Echeance {
            date: iso(d.date),
            libelle: title("RELEVE CARTE"),
            categorie: CARTE_SANS_DETAIL.into(),
            montant: euros(d.cts),
            estime: d.estime,
            source: if d.estime { "recurrent" } else { "a_venir" }.into(),
            jours: 0,
        });
    }
    for o in a.a_venir.iter().filter(|o| !carte::differe(o)) {
        if aujourd_hui <= o.date && o.date <= fin {
            echeances.push(Echeance {
                date: iso(o.date),
                libelle: title(&o.cle),
                categorie: o.cat.clone(),
                montant: euros(o.cts),
                estime: false,
                source: "a_venir".into(),
                jours: 0,
            });
        }
    }
    echeances.sort_by(|x, y| x.date.cmp(&y.date)); // tri stable, comme list.sort
    for e in echeances.iter_mut() {
        let d = NaiveDate::parse_from_str(&e.date, "%Y-%m-%d").expect("date écrite plus haut");
        e.jours = (d - aujourd_hui).num_days();
    }

    let soldes: Vec<i64> =
        a.comptes.iter().filter(|c| c.type_compte.as_deref() == Some("CHECKING")).filter_map(|c| c.solde_cts).collect();
    let solde = (!soldes.is_empty()).then(|| soldes.iter().sum::<i64>());
    let point_bas = solde.map(|depart| {
        let (mut courant, mut bas, mut date) = (depart, depart, iso(aujourd_hui));
        for e in &echeances {
            courant += (e.montant * 100.0).round_ties_even() as i64;
            if courant < bas {
                bas = courant;
                date = e.date.clone();
            }
        }
        PointBas { date, solde: euros(bas) }
    });

    let stats = month_stats(&a.ops);
    let courant = month_key(aujourd_hui);
    let mut mois = Vec::new();
    let mut d = NaiveDate::from_ymd_opt(aujourd_hui.year(), aujourd_hui.month(), 1).expect("1er du mois");
    for _ in 0..7 {
        mois.push(month_key(d));
        d = (d - TimeDelta::days(1)).with_day(1).expect("1er du mois");
    }
    let vide = Default::default();
    let cur = stats.get(&courant).unwrap_or(&vide);
    Resume {
        version: 1,
        genere_le,
        export_du: a.export.clone(),
        mois: courant,
        mois_courant: MoisCourant {
            entrees: euros(cur.entrees),
            sorties: euros(cur.sorties),
            epargne: euros(cur.epargne),
            categories: categories_montants(&most_common(&cur.cats, Some(8))),
        },
        historique: mois
            .iter()
            .rev()
            .filter_map(|m| {
                stats.get(m).map(|s| Historique {
                    mois: m.clone(),
                    entrees: euros(s.entrees),
                    sorties: euros(s.sorties),
                    epargne: euros(s.epargne),
                })
            })
            .collect(),
        echeances,
        solde_courant: solde.map(euros),
        point_bas,
        qualite: coverage(&a.ops, aujourd_hui - TimeDelta::days(365)),
    }
}

/// Plus petit revenu récurrent pris pour une paie quand aucun n'est classé « Salaire ».
const PAIE_MIN: f64 = 200.0;

/// Ce qui reste à dépenser avant la prochaine paie (`None` : solde inconnu).
fn libre(resume: &Resume) -> Option<Libre> {
    let mut solde = resume.solde_courant?;
    let entrees = || resume.echeances.iter().filter(|e| e.montant > 0.0);
    let paie = entrees()
        .find(|e| e.categorie == "Salaire")
        .or_else(|| entrees().filter(|e| e.montant >= PAIE_MIN).max_by(|x, y| x.montant.total_cmp(&y.montant)));
    let avant = resume.echeances.iter().filter(|e| paie.is_none_or(|p| e.date < p.date));
    let (mut montant, mut promis) = (solde, 0.0);
    for e in avant {
        solde += e.montant;
        promis -= e.montant.min(0.0);
        montant = montant.min(solde);
    }
    let centimes = |x: f64| (x * 100.0).round() / 100.0;
    Some(Libre {
        montant: centimes(montant),
        promis: centimes(promis),
        jours: paie.map_or(HORIZON, |p| p.jours).max(1),
        paie: paie.map(|p| Paie { date: p.date.clone(), montant: p.montant }),
    })
}

/// Du plus cher au moins cher ; l'épargne programmée n'est pas une dépense.
fn vues_recurrents(a: &Analyse, aujourd_hui: NaiveDate) -> Vec<Recurrent> {
    let mut trouves: Vec<Recurrent> = recurrents(&a.ops, aujourd_hui + TimeDelta::days(1))
        .into_iter()
        .filter(|s| s.cat != EPARGNE)
        .map(|s| Recurrent { nom: title(&s.cle), categorie: s.cat, montant: euros(-s.cts), dernier: iso(s.dernier) })
        .collect();
    trouves.sort_by(|x, y| y.montant.total_cmp(&x.montant).then_with(|| x.nom.cmp(&y.nom)));
    trouves
}

/// Comptes de la banque (avec le nom choisi s'il y en a un), puis ceux saisis à la main.
fn comptes(a: &Analyse) -> Vec<Compte> {
    let banque = a.comptes.iter().map(|c| {
        let (id, type_compte) = (c.id.clone().unwrap_or_default(), c.type_compte.clone().unwrap_or_default());
        Compte {
            nom: a.reglages.noms.get(&id).cloned().unwrap_or_else(|| nom_affiche(c.nom.as_deref(), &type_compte)),
            banque: c.banque.clone(),
            solde: c.solde_cts.map(euros),
            solde_au: c.solde_au.clone().or_else(|| c.export.clone()),
            manuel: false,
            export: c.export.clone().unwrap_or_default(),
            id,
            type_compte,
        }
    });
    let manuels = a.reglages.manuels.iter().map(|c| Compte {
        id: c.id.clone(),
        type_compte: c.type_compte.clone(),
        nom: c.nom.clone(),
        banque: (!c.banque.is_empty()).then(|| c.banque.clone()),
        solde: Some(c.solde),
        solde_au: Some(c.solde_au.clone()),
        manuel: true,
        export: String::new(),
    });
    banque.chain(manuels).collect()
}

/// Le `Payload` complet pour l'interface (voir `contrat.rs`).
pub fn construire_payload(a: &Analyse, aujourd_hui: NaiveDate, genere_le: String) -> Payload {
    let resume = construire_resume(a, aujourd_hui, genere_le);
    let stats = month_stats(&a.ops);
    let categories_depuis = debut_categories(&stats);
    let un_an = aujourd_hui - TimeDelta::days(365);
    let debut_flou = categories_depuis
        .as_deref()
        .and_then(|m| NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").ok())
        .map_or(un_an, |d| d.max(un_an));
    let mois = stats
        .into_iter()
        .map(|(m, s)| MoisStats {
            mois: m,
            entrees: euros(s.entrees),
            sorties: euros(s.sorties),
            epargne: euros(s.epargne),
            categories: categories_montants(&most_common(&s.cats, None)),
        })
        .collect();

    let mut ordre: Vec<&Op> = a.ops.iter().collect();
    ordre.sort_by_key(|o| Reverse((o.depense, o.date, o.cts)));
    let operations = ordre
        .into_iter()
        .map(|o| OperationVue {
            id: format!("{}|{}|{}|{}|{}", o.compte, iso(o.date), o.cts, o.label, o.n.unwrap_or(0)),
            compte: o.compte.clone(),
            type_compte: o.type_compte.clone().unwrap_or_default(),
            date: iso(o.date),
            depense: iso(o.depense),
            montant: euros(o.cts),
            libelle: o.label.clone(),
            marchand: o.cle.clone(),
            categorie: o.cat.clone(),
            moyen: o.moyen.to_string(),
            interne: o.interne,
            doublon: o.doublon,
        })
        .collect();

    // catégories proposées : celles de l'en-tête de regles.csv et de toutes les règles, triées sans les accents
    let mut noms: BTreeSet<(String, String)> = BTreeSet::new();
    for c in CATEGORIES_ENTETE.iter().copied().chain(a.regles.iter().map(|r| r.categorie.as_str())) {
        if !c.is_empty() && c != A_CLASSER && c != CARTE_SANS_DETAIL {
            noms.insert((norm(c), c.to_string()));
        }
    }

    Payload {
        version: 1,
        aujourd_hui: iso(aujourd_hui),
        export_du: (!a.export.is_empty()).then(|| a.export.clone()),
        nouvelles: a.ajoutees,
        libre: libre(&resume),
        recurrents: vues_recurrents(a, aujourd_hui),
        resume,
        mois,
        operations,
        a_classer: a_classer(&a.ops, un_an),
        categories: noms.into_iter().map(|(_, c)| c).collect(),
        comptes: comptes(a),
        flou: coverage(&a.ops, debut_flou),
        categories_depuis,
    }
}

/// Importe puis renvoie le `Payload`.
pub fn charger(racine: &Path, aujourd_hui: NaiveDate, genere_le: String) -> Result<Payload> {
    Ok(construire_payload(&analyser(racine)?, aujourd_hui, genere_le))
}

/// Range un marchand : ajoute la règle à `regles.csv`, puis renvoie le `Payload` recalculé.
pub fn classer(racine: &Path, motif: &str, categorie: &str, aujourd_hui: NaiveDate, genere_le: String) -> Result<Payload> {
    ajouter_regle(racine, motif, categorie)?;
    charger(racine, aujourd_hui, genere_le)
}

/// Écrit `resume.json` (en 600, jamais à moitié) et renvoie les lignes de contrôle,
/// qui ne contiennent que des compteurs et des pourcentages.
pub fn ecrire_resume(racine: &Path, aujourd_hui: NaiveDate, genere_le: String) -> Result<Vec<String>> {
    let a = analyser(racine)?;
    let resume = construire_resume(&a, aujourd_hui, genere_le);
    let json = serde_json::to_string_pretty(&resume)?;
    let chemin = racine.join("resume.json");
    let tmp = racine.join("resume.tmp");
    creer_fichier(&tmp, json.as_bytes(), true)?;
    std::fs::rename(&tmp, &chemin).with_context(|| format!("remplacement de {}", chemin.display()))?;
    Ok(lignes_controle(&a, &resume, aujourd_hui))
}

/// Les compteurs de contrôle, sans montant ni libellé.
pub fn lignes_controle(a: &Analyse, resume: &Resume, aujourd_hui: NaiveDate) -> Vec<String> {
    let mois: BTreeSet<String> = a.ops.iter().map(|o| month_key(o.date)).collect();
    let q = &resume.qualite;
    let recent = coverage(&a.ops, aujourd_hui - TimeDelta::days(92));
    let mois_dernier = (NaiveDate::from_ymd_opt(aujourd_hui.year(), aujourd_hui.month(), 1).expect("1er")
        - TimeDelta::days(1))
    .with_day(1)
    .expect("1er");
    let (reelles, vues, fausses) = backtest(&a.ops, mois_dernier);
    vec![
        format!("Base : {} operations ({} nouvelles), {} mois, export du {}.", a.ops.len(), a.ajoutees, mois.len(), a.export),
        format!("Virements entre tes comptes apparies : {}.", a.paires),
        format!(
            "Sorties sur 12 mois : a classer {} %, carte sans detail {} %, virements envoyes {} %.",
            q.a_classer, q.carte_sans_detail, q.virements_envoyes
        ),
        format!(
            "Sorties sur 3 mois : a classer {} %, carte sans detail {} %, virements envoyes {} %.",
            recent.a_classer, recent.carte_sans_detail, recent.virements_envoyes
        ),
        format!(
            "Prelevements et abonnements mensuels reconnus : {}.",
            series(&a.ops, aujourd_hui + TimeDelta::days(1)).len()
        ),
        format!(
            "Retro-test {} : {} echeance(s) recurrente(s), {} prevue(s), {} fausse(s) alerte(s).",
            mois_dernier.format("%m/%Y"),
            reelles,
            vues,
            fausses
        ),
        format!("Echeances des {HORIZON} prochains jours : {}. resume.json mis a jour.", resume.echeances.len()),
    ]
}
