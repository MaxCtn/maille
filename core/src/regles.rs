//! Classement : `regles.csv` (tes règles, texte simple) puis `regles-defaut.csv` (expressions régulières).
//! Chargement des règles, `categorize` et `ajouter_regle`.

use crate::base::{creer_dossier, creer_fichier, lire_csv, lire_csv_texte};
use crate::calcul::{A_CLASSER, CARTE_SANS_DETAIL, Op, VIREMENTS_ENVOYES};
use crate::libelle::{categorie_carte_differee, mots, norm, py_strip, ville_seule};
use anyhow::{Context, Result, anyhow, bail};
use regex::{Regex, RegexBuilder};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

/// Règles par défaut, embarquées dans le binaire.
pub const REGLES_DEFAUT: &str = include_str!("../regles-defaut.csv");

/// En-tête de `regles.csv` quand il est créé.
pub const RULES_HEADER: &str = concat!(
    "motif;categorie;sens;moyen\n",
    "# Une ligne par commercant : un morceau de son nom tel qu'il apparait, puis la categorie. Exemples :\n",
    "# BOULANGERIE DUPONT;Courses\n",
    "# NOM DU PROPRIO;Logement et énergie;sortie;virement\n",
    "# Categories : Courses, Restaurants et sorties, Transports, Carburant, Logement et énergie, Assurances, ",
    "Télécom et internet, Abonnements, Sport, Santé, Shopping, Études, Impôts et administration, ",
    "Épargne et placements, Cadeaux et dons, Voyages, Loisirs, Divers (ou invente la tienne).\n",
);

/// Les catégories citées dans l'en-tête de `regles.csv`.
pub const CATEGORIES_ENTETE: [&str; 18] = [
    "Courses",
    "Restaurants et sorties",
    "Transports",
    "Carburant",
    "Logement et énergie",
    "Assurances",
    "Télécom et internet",
    "Abonnements",
    "Sport",
    "Santé",
    "Shopping",
    "Études",
    "Impôts et administration",
    "Épargne et placements",
    "Cadeaux et dons",
    "Voyages",
    "Loisirs",
    "Divers",
];

/// Les catégories que l'app donne d'elle-même quand aucune règle ne s'applique (voir `categorize`).
const SANS_REGLE: [&str; 9] = [
    A_CLASSER,
    CARTE_SANS_DETAIL,
    VIREMENTS_ENVOYES,
    "Virements reçus",
    "Banque et frais",
    "Retraits d'espèces",
    "Chèques émis",
    "Chèques et dépôts",
    "Autres entrées",
];

/// Une catégorie de l'app, et non un nom que la personne a écrit à la main dans un de ses fichiers.
pub(crate) fn categorie_de_l_app(nom: &str, regles: &[Regle]) -> bool {
    CATEGORIES_ENTETE.contains(&nom) || SANS_REGLE.contains(&nom) || regles.iter().any(|r| !r.utilisateur && r.categorie == nom)
}

#[derive(Debug, Clone)]
pub struct Regle {
    pub rx: Regex,
    pub categorie: String,
    pub sens: String,
    /// Un ou plusieurs moyens séparés par `|` (« carte|prelevement »), vide pour tous.
    pub moyen: String,
    /// Ce que Claude lit à la place du nom trouvé, quand celui-ci dit une ville (« TCL ») ; « - » pour rien, quand c'est aussi
    /// un prénom (« Paul ») ; vide sinon.
    pub nom: String,
    /// Règle de `regles.csv` (texte simple) plutôt que règle par défaut (expression régulière).
    pub utilisateur: bool,
}

impl Regle {
    /// La règle vaut-elle pour ce moyen de paiement ? Une règle par défaut ne vaut pour un retrait ou des frais que
    /// si elle les nomme : « RETRAIT DAB CARREFOUR » n'est pas une course. À l'inverse, elle vaut toujours pour un
    /// moyen inconnu : les néobanques ne donnent souvent que le nom du commerçant.
    fn vaut_pour(&self, moyen: &str) -> bool {
        let nomme = self.moyen.split('|').any(|m| m == moyen);
        if self.utilisateur {
            nomme || self.moyen.is_empty()
        } else {
            nomme || moyen == "autre" || (self.moyen.is_empty() && !matches!(moyen, "retrait" | "frais"))
        }
    }
}

/// Charge `racine/regles.csv` (créé avec l'en-tête s'il manque, en 600) puis les règles par défaut.
pub fn charger_regles(racine: &Path) -> Result<Vec<Regle>> {
    let chemin = racine.join("regles.csv");
    if !chemin.exists() {
        creer_fichier(&chemin, RULES_HEADER.as_bytes(), true)?;
    }
    let mut regles = Vec::new();
    let sources = [
        ("regles.csv", lire_csv(&chemin)?, true),
        ("regles-defaut.csv", lire_csv_texte(REGLES_DEFAUT)?, false),
    ];
    for (nom, lignes, utilisateur) in sources {
        for (i, r) in lignes.iter().enumerate() {
            let motif = py_strip(r.get("motif").unwrap_or(""));
            if motif.is_empty() || motif.starts_with('#') {
                continue;
            }
            let motif = if utilisateur { regex::escape(&norm(motif)) } else { motif.to_string() };
            let rx = RegexBuilder::new(&motif)
                .case_insensitive(true)
                .build()
                .map_err(|e| anyhow!("{nom} ligne {} : motif invalide ({e}).", i + 2))?;
            let champ = |c: &str| py_strip(r.get(c).unwrap_or("")).to_string();
            regles.push(Regle {
                rx,
                categorie: champ("categorie"),
                sens: champ("sens"),
                moyen: champ("moyen"),
                nom: champ("nom"),
                utilisateur,
            });
        }
    }
    Ok(regles)
}

/// Catégorie d'une opération : première règle qui s'applique, sinon la catégorie que la banque a écrite à la fin du
/// libellé (cartes à débit différé), sinon catégorie selon le moyen et le sens. Un paiement carte dont le libellé
/// ne donne que la ville va avec les relevés de carte sans détail : il n'y a pas de commerçant à classer.
///
/// Une règle par défaut ne se cherche que dans le libellé brut ; une règle utilisateur, partout où dit `motif_vise`.
pub fn categorize(op: &Op, regles: &[Regle]) -> String {
    let sens = if op.cts > 0 { "entree" } else { "sortie" };
    if op.moyen != "releve_carte" {
        let mut possibles = regles.iter().filter(|r| (r.sens.is_empty() || r.sens == sens) && r.vaut_pour(op.moyen));
        let trouvee = possibles.find(|r| if r.utilisateur { motif_vise(&r.rx, op) } else { r.rx.is_match(&op.label) });
        if let Some(r) = trouvee {
            return r.categorie.clone();
        }
    }
    if let Some((_, Some(categorie))) = categorie_carte_differee(&op.label) {
        return categorie.to_string();
    }
    let cat = match op.moyen {
        "releve_carte" => CARTE_SANS_DETAIL,
        "frais" => "Banque et frais",
        "retrait" => "Retraits d'espèces",
        "virement" if sens == "entree" => "Virements reçus",
        "virement" => VIREMENTS_ENVOYES,
        "cheque" | "depot" if sens == "entree" => "Chèques et dépôts",
        "cheque" | "depot" => "Chèques émis",
        _ if sens == "entree" => "Autres entrées",
        _ if ville_seule(&op.label) => CARTE_SANS_DETAIL,
        _ => A_CLASSER,
    };
    cat.to_string()
}

/// Le motif d'une règle utilisateur vise-t-il cette opération ? Il se cherche dans le libellé brut, dans le marchand
/// (`op.cle`, la clé courte affichée par l'interface) et dans les mots du libellé. Ainsi « classer ce marchand »
/// marche même quand le libellé sépare ses mots par `*`, `/`, des chiffres… (« ZEPHYR*BOUTIQUE 75 » → marchand
/// « ZEPHYR BOUTIQUE »), et une règle écrite avec un nom que Maille découpe mieux depuis marche encore. Le marchand
/// inconnu « ? » n'est pas un nom : il ne sert pas à cette correspondance.
pub fn motif_vise(motif: &Regex, op: &Op) -> bool {
    motif.is_match(&op.label) || (op.cle != "?" && (motif.is_match(&op.cle) || motif.is_match(&mots(&op.label))))
}

/// Ajoute la ligne `motif;categorie` à `racine/regles.csv` (créé avec l'en-tête s'il manque, en 600).
///
/// Les espaces aux bords sont coupés. Refuse un motif ou une catégorie vide, ou contenant `;`, `"`
/// ou un saut de ligne (la ligne CSV serait mal relue), un motif qui commence par `#` (lu comme un
/// commentaire) et un motif sans aucun caractère après normalisation (il classerait tout).
pub fn ajouter_regle(racine: &Path, motif: &str, categorie: &str) -> Result<()> {
    let motif = py_strip(motif);
    let categorie = py_strip(categorie);
    for (quoi, valeur) in [("Le motif", motif), ("La catégorie", categorie)] {
        if valeur.is_empty() {
            bail!("{quoi} est vide.");
        }
        if valeur.contains([';', '\n', '\r', '"']) {
            bail!("{quoi} ne doit contenir ni « ; », ni guillemet, ni saut de ligne.");
        }
    }
    if motif.starts_with('#') {
        bail!("Le motif ne doit pas commencer par « # » (la ligne serait lue comme un commentaire).");
    }
    if norm(motif).is_empty() {
        bail!("Le motif ne contient aucune lettre ni aucun chiffre utilisable.");
    }
    creer_dossier(racine)?;
    let chemin = racine.join("regles.csv");
    if !chemin.exists() {
        creer_fichier(&chemin, RULES_HEADER.as_bytes(), true)?;
    }
    let existant = std::fs::read(&chemin).with_context(|| format!("lecture de {}", chemin.display()))?;
    let saut = if existant.last().is_some_and(|&c| c != b'\n' && c != b'\r') { "\n" } else { "" };
    let mut f = OpenOptions::new()
        .append(true)
        .open(&chemin)
        .with_context(|| format!("ouverture de {}", chemin.display()))?;
    f.write_all(format!("{saut}{motif};{categorie}\n").as_bytes())
        .with_context(|| format!("écriture dans {}", chemin.display()))?;
    Ok(())
}
