//! maille-core : le cœur de Maille en ligne de commande.
//!
//!   maille-core controle [racine]   compteurs et pourcentages seulement (sûr sur les vraies données)
//!   maille-core resume   [racine]   écrit resume.json (synthèse sans libellés) et affiche les compteurs
//!   maille-core payload  <racine>   imprime le Payload JSON : données FACTICES uniquement
//!   maille-core envoi    <racine>   imprime ce que Claude reçoit du budget : données FACTICES uniquement
//!   maille-core a-classer [racine]  commerçants « À classer » des 12 derniers mois : nom et nombre
//!                                   d'achats, du plus gros total au plus petit, sans montant ni date
//!   maille-core couverture [racine] part des sorties de chaque mois qui a une vraie catégorie (en %)
//!   maille-core classer-lot [--essai] [racine] < lignes
//!                                   range des commerçants d'un coup : une ligne « motif;catégorie » par
//!                                   commerçant, comme le bouton Ranger. Avec --essai, rien n'est écrit :
//!                                   chaque ligne dit combien d'opérations elle toucherait.
//!
//! Racine par défaut : celle de l'app (voir `racine_par_defaut`).

use anyhow::{Result, bail};
use chrono::TimeDelta;
use maille_core::calcul::{A_CLASSER, CARTE_SANS_DETAIL, VIREMENTS_ENVOYES, debut_categories, ligne_de_sortie, month_stats};
use maille_core::libelle::norm;
use maille_core::regles::{CATEGORIES_ENTETE, ajouter_regle, motif_vise};
use maille_core::{aujourd_hui, maintenant, racine_par_defaut, resume, vraie_racine};
use regex::RegexBuilder;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Un motif plus court accrocherait des libellés sans rapport (« BP » est dans « SUBPRIME »…).
const MOTIF_MIN: usize = 4;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let commande = args.first().map(String::as_str).unwrap_or("");
    let essai = args.iter().any(|a| a == "--essai");
    let racine = args.iter().skip(1).find(|a| !a.starts_with("--")).map(PathBuf::from).unwrap_or_else(racine_par_defaut);
    match commande {
        "controle" => {
            let a = resume::analyser(&racine)?;
            let r = resume::construire_resume(&a, aujourd_hui(), maintenant());
            for l in resume::lignes_controle(&a, &r, aujourd_hui()) {
                println!("{}", l.replace(" resume.json mis a jour.", ""));
            }
        }
        "resume" => {
            for l in resume::ecrire_resume(&racine, aujourd_hui(), maintenant())? {
                println!("{l}");
            }
        }
        "payload" => {
            refuser_les_vraies(&racine)?;
            let p = maille_core::charger(&racine, aujourd_hui(), maintenant())?;
            println!("{}", serde_json::to_string(&p)?);
        }
        "envoi" => {
            refuser_les_vraies(&racine)?;
            println!("{}", serde_json::to_string(&maille_core::conseiller::donnees::budget(&racine, aujourd_hui())?)?);
        }
        "a-classer" => a_classer(&racine)?,
        "classer-lot" => classer_lot(&racine, essai)?,
        "couverture" => couverture(&racine)?,
        _ => bail!("usage : maille-core controle|resume|payload|envoi|a-classer|couverture|classer-lot [--essai] [racine]"),
    }
    Ok(())
}

/// Garde-fou : libellés et montants ne sortent jamais à l'écran pour les données de la personne.
fn refuser_les_vraies(racine: &Path) -> Result<()> {
    let vraies = [racine_par_defaut(), vraie_racine()];
    let demandee = racine.canonicalize().ok();
    if demandee.is_some() && vraies.iter().any(|v| v.canonicalize().ok() == demandee) {
        bail!("refusé : ce dossier est celui de tes vraies données. Utilise controle.");
    }
    Ok(())
}

/// Commerçants encore « À classer » (sorties des 12 derniers mois, comptes courants). Le total sert
/// seulement à trier : il n'est pas imprimé. Les virements envoyés (des personnes) ne sont pas listés.
fn a_classer(racine: &Path) -> Result<()> {
    let a = resume::analyser(racine)?;
    let depuis = aujourd_hui() - TimeDelta::days(365);
    let mut agg: BTreeMap<&str, (usize, i64, BTreeSet<&str>)> = BTreeMap::new();
    let mut sans_nom = 0;
    for o in &a.ops {
        if o.cat != A_CLASSER || o.cts >= 0 || o.depense < depuis || o.interne || !o.courant() {
            continue;
        }
        if o.cle == "?" {
            sans_nom += 1;
            continue;
        }
        let e = agg.entry(o.cle.as_str()).or_default();
        e.0 += 1;
        e.1 -= o.cts;
        e.2.insert(o.moyen);
    }
    let mut lignes: Vec<_> = agg.into_iter().collect();
    lignes.sort_by_key(|l| Reverse(l.1.1));
    let nb_ops: usize = lignes.iter().map(|l| l.1.0).sum();
    println!("{} commerçants, {} opérations à classer sur 12 mois ({} sans nom de commerçant).", lignes.len(), nb_ops + sans_nom, sans_nom);
    for (i, (cle, (nb, _, moyens))) in lignes.iter().enumerate() {
        let moyens: Vec<_> = moyens.iter().copied().collect();
        println!("{:>3}. {:>3}×  {:<12} {cle}", i + 1, nb, moyens.join(","));
    }
    Ok(())
}

/// Lit « motif;catégorie » sur l'entrée standard (lignes vides et « # » ignorées). En essai, dit pour
/// chaque ligne combien d'opérations elle accrocherait et ce qu'elle changerait ; sinon l'ajoute à
/// regles.csv par `ajouter_regle`, le même chemin que le bouton Ranger.
fn classer_lot(racine: &Path, essai: bool) -> Result<()> {
    let mut entree = String::new();
    std::io::stdin().read_to_string(&mut entree)?;
    let a = resume::analyser(racine)?;
    let mut deja: BTreeSet<String> = a.regles.iter().filter(|r| r.utilisateur).map(|r| r.rx.as_str().to_string()).collect();

    let mut lot = Vec::new();
    for (i, brut) in entree.lines().enumerate() {
        let l = brut.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let Some((motif, categorie)) = l.split_once(';') else {
            bail!("ligne {} : il faut « motif;catégorie ».", i + 1);
        };
        let (motif, categorie) = (motif.trim(), categorie.trim());
        if !CATEGORIES_ENTETE.contains(&categorie) {
            bail!("ligne {} : catégorie inconnue « {categorie} ». Catégories : {}.", i + 1, CATEGORIES_ENTETE.join(", "));
        }
        if norm(motif).chars().filter(char::is_ascii_alphanumeric).count() < MOTIF_MIN {
            bail!("ligne {} : motif « {motif} » trop court, il accrocherait d'autres commerçants.", i + 1);
        }
        lot.push((motif.to_string(), categorie.to_string()));
    }

    let (mut ajoutees, mut doublons) = (0, 0);
    for (motif, categorie) in &lot {
        let rx_txt = regex::escape(&norm(motif));
        if !deja.insert(rx_txt.clone()) {
            doublons += 1;
            if essai {
                println!("déjà rangé     {motif}");
            }
            continue;
        }
        if essai {
            let rx = RegexBuilder::new(&rx_txt).case_insensitive(true).build()?;
            let (mut total, mut a_classer, mut pareil) = (0, 0, 0);
            let mut autres: BTreeMap<&str, usize> = BTreeMap::new();
            for o in a.ops.iter().filter(|o| o.moyen != "releve_carte") {
                if !motif_vise(&rx, o) {
                    continue;
                }
                total += 1;
                match o.cat.as_str() {
                    c if c == A_CLASSER => a_classer += 1,
                    c if c == categorie => pareil += 1,
                    c => *autres.entry(c).or_default() += 1,
                }
            }
            let autres: Vec<_> = autres.iter().map(|(c, n)| format!("{c} ×{n}")).collect();
            let alerte = if autres.is_empty() { "" } else { "  ← CHANGERAIT " };
            println!(
                "{:>4} ops ({a_classer} à classer, {pareil} déjà {categorie}){alerte}{}  {motif} → {categorie}",
                total,
                autres.join(", ")
            );
        } else {
            ajouter_regle(racine, motif, categorie)?;
        }
        ajoutees += 1;
    }
    if essai {
        println!("Essai : {ajoutees} règles seraient ajoutées, {doublons} existent déjà. Rien n'a été écrit.");
    } else {
        println!("{ajoutees} règles ajoutées à regles.csv, {doublons} existaient déjà.");
    }
    Ok(())
}

/// Pour chacun des 15 derniers mois : part des sorties classée dans une vraie catégorie, puis carte sans
/// détail, virements envoyés, à classer. Pourcentages seulement.
fn couverture(racine: &Path) -> Result<()> {
    let a = resume::analyser(racine)?;
    let mut mois: BTreeMap<String, [i64; 5]> = BTreeMap::new();
    for o in a.ops.iter().filter(|o| ligne_de_sortie(o)) {
        let m = mois.entry(o.depense.format("%Y-%m").to_string()).or_default();
        let i = match o.cat.as_str() {
            c if c == CARTE_SANS_DETAIL => 1,
            c if c == VIREMENTS_ENVOYES => 2,
            c if c == A_CLASSER => 3,
            _ => 0,
        };
        m[i] -= o.cts;
        m[4] -= o.cts;
    }
    println!("mois     classé  carte-sans-détail  virements-envoyés  à-classer");
    for (m, v) in mois.iter().rev().take(15).rev() {
        let pct = |x: i64| if v[4] == 0 { 0 } else { (100 * x + v[4] / 2) / v[4] };
        println!("{m}  {:>5} %  {:>15} %  {:>15} %  {:>7} %", pct(v[0]), pct(v[1]), pct(v[2]), pct(v[3]));
    }
    let depuis = debut_categories(&month_stats(&a.ops));
    println!("Catégories affichées depuis : {}.", depuis.as_deref().unwrap_or("le premier mois (rien à couper)"));
    Ok(())
}
