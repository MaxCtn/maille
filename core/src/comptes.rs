//! Comptes tenus par la personne : ceux saisis à la main (livret, placements : l'open banking ne donne que les
//! comptes de paiement) et les noms choisis pour les comptes de la banque. Rangés dans `racine/comptes.json`.

use crate::base::creer_dossier;
use crate::conseiller::fil::ecrire_prive;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

const TYPES: [&str; 5] = ["CHECKING", "SAVINGS", "CARD", "MARKET", "LOAN"];
const NOM_MAX: usize = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompteManuel {
    /// Vide pour un nouveau compte.
    #[serde(default)]
    pub id: String,
    pub nom: String,
    #[serde(default)]
    pub banque: String,
    pub type_compte: String,
    pub solde: f64,
    /// AAAA-MM-JJ.
    pub solde_au: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Reglages {
    #[serde(default)]
    pub manuels: Vec<CompteManuel>,
    /// Identifiant du compte -> nom choisi.
    #[serde(default)]
    pub noms: BTreeMap<String, String>,
}

pub fn lire(racine: &Path) -> Result<Reglages> {
    let chemin = racine.join("comptes.json");
    match std::fs::read(&chemin) {
        Ok(octets) => serde_json::from_slice(&octets).with_context(|| format!("{} est illisible", chemin.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Reglages::default()),
        Err(e) => Err(e).with_context(|| format!("lecture de {}", chemin.display())),
    }
}

fn ecrire(racine: &Path, reglages: &Reglages) -> Result<()> {
    creer_dossier(racine)?;
    ecrire_prive(&racine.join("comptes.json"), &serde_json::to_vec_pretty(reglages)?)
}

/// Ajoute un compte (identifiant vide) ou remplace celui qui porte cet identifiant.
pub fn enregistrer(racine: &Path, mut compte: CompteManuel) -> Result<()> {
    compte.nom = nom_propre(&compte.nom);
    compte.banque = nom_propre(&compte.banque);
    if compte.nom.is_empty() {
        bail!("Donne un nom à ce compte.");
    }
    if !TYPES.contains(&compte.type_compte.as_str()) {
        bail!("Type de compte inconnu : {}.", compte.type_compte);
    }
    if !compte.solde.is_finite() || compte.solde.abs() > 1e12 {
        bail!("Ce solde n'est pas un montant.");
    }
    if crate::libelle::date_iso(&compte.solde_au).is_none() {
        bail!("La date du solde est invalide.");
    }
    let mut r = lire(racine)?;
    if compte.id.is_empty() {
        let suivant = r.manuels.iter().filter_map(|c| c.id.strip_prefix("M-")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
        compte.id = format!("M-{suivant}");
        r.manuels.push(compte);
    } else if let Some(c) = r.manuels.iter_mut().find(|c| c.id == compte.id) {
        *c = compte;
    } else {
        bail!("Ce compte n'existe plus.");
    }
    ecrire(racine, &r)
}

pub fn supprimer(racine: &Path, id: &str) -> Result<()> {
    let mut r = lire(racine)?;
    let avant = r.manuels.len();
    r.manuels.retain(|c| c.id != id);
    if r.manuels.len() == avant {
        bail!("Ce compte n'existe plus.");
    }
    ecrire(racine, &r)
}

/// Nom affiché d'un compte de la banque ; vide : retour au nom de la banque.
pub fn renommer(racine: &Path, id: &str, nom: &str) -> Result<()> {
    let mut r = lire(racine)?;
    let nom = nom_propre(nom);
    if nom.is_empty() {
        r.noms.remove(id);
    } else {
        r.noms.insert(id.to_string(), nom);
    }
    ecrire(racine, &r)
}

fn nom_propre(nom: &str) -> String {
    nom.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NOM_MAX).collect()
}

/// Sigles de comptes gardés en capitales.
const SIGLES: [&str; 10] = ["LEP", "LDD", "LDDS", "PEL", "CEL", "PEA", "CTO", "PER", "PEE", "BP"];

/// Nom donné par la banque, rendu lisible (« COMPTE CHEQUES » -> « Compte cheques », « LIVRET A » -> « Livret A ») ;
/// sinon celui du type.
pub(crate) fn nom_affiche(banque: Option<&str>, type_compte: &str) -> String {
    let nom = nom_propre(banque.unwrap_or_default());
    let sigle = SIGLES.contains(&nom.as_str());
    // une abréviation (« C/C ») ou un numéro n'aide personne
    let muet = nom.chars().filter(|c| c.is_alphabetic()).count() < 4 && !sigle;
    if muet || nom.chars().filter(char::is_ascii_digit).count() > 6 {
        return nom_du_type(type_compte).to_string();
    }
    if nom.chars().any(char::is_lowercase) {
        return nom;
    }
    let mots = nom.split(' ').enumerate().map(|(i, mot)| {
        if SIGLES.contains(&mot) || mot.chars().count() == 1 {
            return mot.to_string();
        }
        let mut lettres = mot.chars();
        let premiere = if i == 0 { lettres.next() } else { None };
        premiere.into_iter().chain(lettres.flat_map(char::to_lowercase)).collect()
    });
    mots.collect::<Vec<_>>().join(" ")
}

fn nom_du_type(type_compte: &str) -> &str {
    match type_compte {
        "CHECKING" => "Compte courant",
        "SAVINGS" => "Livret",
        "CARD" => "Carte",
        "MARKET" => "Placements",
        "LOAN" => "Crédit",
        _ => "Compte",
    }
}

#[cfg(test)]
mod tests {
    use super::nom_affiche;

    #[test]
    fn noms_lisibles() {
        for (banque, genre, attendu) in [
            (Some("COMPTE CHEQUES"), "CHECKING", "Compte cheques"),
            (Some("LIVRET A"), "SAVINGS", "Livret A"),
            (Some("LDDS"), "SAVINGS", "LDDS"),
            (Some("PEL"), "SAVINGS", "PEL"),
            (Some("Compte joint"), "CHECKING", "Compte joint"),
            (Some("C/C"), "CHECKING", "Compte courant"),
            (Some("CPT 12345678901"), "CHECKING", "Compte courant"),
            (None, "MARKET", "Placements"),
        ] {
            assert_eq!(nom_affiche(banque, genre), attendu);
        }
    }
}
