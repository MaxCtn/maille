//! Contrat cœur → interface : ce que renvoient `maille-core payload` et la commande Tauri `charger`.
//!
//! JSON en snake_case, montants en euros (nombre à 2 décimales, négatif = sortie),
//! dates `AAAA-MM-JJ`, mois `AAAA-MM`.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Payload {
    /// Toujours 1.
    pub version: u32,
    pub aujourd_hui: String,
    /// Date du dernier export importé.
    pub export_du: Option<String>,
    /// Opérations ajoutées par cet import.
    pub nouvelles: usize,
    /// Exactement la structure de `resume.json`.
    pub resume: Resume,
    /// Tous les mois connus, du plus ancien au plus récent.
    pub mois: Vec<MoisStats>,
    /// Toutes, la plus récente d'abord.
    pub operations: Vec<OperationVue>,
    /// 12 derniers mois, plus gros total d'abord.
    pub a_classer: Vec<Marchand>,
    /// Catégories proposées, triées.
    pub categories: Vec<String>,
    pub comptes: Vec<Compte>,
    /// `None` : solde du compte courant inconnu.
    pub libre: Option<Libre>,
    /// Ce qui revient chaque mois, reconnu dans les opérations.
    pub recurrents: Vec<Recurrent>,
    /// Premier mois (`AAAA-MM`) dont les catégories sont fiables : avant, l'export ne donnait pas le détail
    /// des paiements par carte (certaines banques ne le gardent que deux mois). `None` : tous les mois l'ont, rien à couper.
    pub categories_depuis: Option<String>,
    /// Comme `resume.qualite`, mais depuis `categories_depuis` quand il tombe dans les 12 derniers mois.
    pub flou: Qualite,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct MoisStats {
    pub mois: String,
    pub entrees: f64,
    pub sorties: f64,
    pub epargne: f64,
    /// Sorties par catégorie, décroissant.
    pub categories: Vec<CategorieMontant>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct CategorieMontant {
    pub nom: String,
    /// Montant positif.
    pub montant: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct OperationVue {
    /// Stable : `compte|date|cts|libelle|n` (n = 0 pour la ligne calculée « RELEVE CARTE SANS DETAIL »).
    pub id: String,
    pub compte: String,
    pub type_compte: String,
    /// Date de débit.
    pub date: String,
    /// Date d'achat (carte), sinon date de débit.
    pub depense: String,
    pub montant: f64,
    /// Libellé normalisé.
    pub libelle: String,
    /// Clé courte (`merchant()`).
    pub marchand: String,
    pub categorie: String,
    pub moyen: String,
    /// Virement entre ses comptes.
    pub interne: bool,
    /// Relevé carte remplacé par son détail.
    pub doublon: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Marchand {
    pub marchand: String,
    pub categorie: String,
    pub nb: usize,
    /// Total sorti, positif.
    pub montant: f64,
    pub derniere: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Compte {
    pub id: String,
    /// CHECKING, SAVINGS, CARD, MARKET (placements), LOAN…
    pub type_compte: String,
    /// Nom choisi, sinon celui de la banque, sinon celui du type.
    pub nom: String,
    pub banque: Option<String>,
    pub solde: Option<f64>,
    /// Date du solde (AAAA-MM-JJ).
    pub solde_au: Option<String>,
    /// Compte saisi à la main : seul son solde est connu.
    pub manuel: bool,
    pub export: String,
}

/// Ce qu'on peut dépenser avant la prochaine paie sans que le compte courant passe sous zéro.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Libre {
    /// Solde le plus bas d'ici la paie, prélèvements prévus compris (négatif : il manquera cette somme).
    pub montant: f64,
    /// Prélèvements prévus avant la paie, positif.
    pub promis: f64,
    /// Jours d'ici la paie (ou la fin de la prévision), au moins 1.
    pub jours: i64,
    /// `None` : aucune paie reconnue, le calcul va jusqu'au bout de la prévision (45 jours).
    pub paie: Option<Paie>,
}

/// Paiement reconnu trois mois de suite : abonnement, loyer, assurance…
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Recurrent {
    pub nom: String,
    pub categorie: String,
    /// Dernier montant payé, positif.
    pub montant: f64,
    /// Date du dernier paiement (AAAA-MM-JJ).
    pub dernier: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Paie {
    pub date: String,
    pub montant: f64,
}

// ---------- resume.json (synthèse sans libellés, clés dans un ordre fixe) ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Resume {
    pub version: u32,
    /// Heure locale de calcul, `AAAA-MM-JJTHH:MM:SS` (seul champ qui diffère d'un calcul à l'autre).
    pub genere_le: String,
    pub export_du: String,
    pub mois: String,
    pub mois_courant: MoisCourant,
    pub historique: Vec<Historique>,
    pub echeances: Vec<Echeance>,
    pub solde_courant: Option<f64>,
    pub point_bas: Option<PointBas>,
    pub qualite: Qualite,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct MoisCourant {
    pub entrees: f64,
    pub sorties: f64,
    pub epargne: f64,
    /// Les 8 plus grosses catégories de sorties du mois.
    pub categories: Vec<CategorieMontant>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Historique {
    pub mois: String,
    pub entrees: f64,
    pub sorties: f64,
    pub epargne: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Echeance {
    pub date: String,
    pub libelle: String,
    pub categorie: String,
    pub montant: f64,
    pub estime: bool,
    /// `recurrent` ou `a_venir`.
    pub source: String,
    pub jours: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct PointBas {
    pub date: String,
    pub solde: f64,
}

/// Part des sorties (en %) restée « À classer », « Carte (détail indisponible) », « Virements envoyés ».
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Qualite {
    pub a_classer: i64,
    pub carte_sans_detail: i64,
    pub virements_envoyes: i64,
}
