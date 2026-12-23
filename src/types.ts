// Miroir du contrat cœur -> interface (core/src/contrat.rs). Montants en euros, négatif = sortie.

export interface Payload {
  version: number;
  aujourd_hui: string;
  export_du: string | null;
  nouvelles: number;
  resume: Resume;
  mois: MoisStats[];
  operations: OperationVue[];
  a_classer: Marchand[];
  categories: string[];
  comptes: Compte[];
  /** null : solde du compte courant inconnu. */
  libre: Libre | null;
  /** Ce qui revient chaque mois, reconnu dans les opérations. */
  recurrents: Recurrent[];
  /** Premier mois (AAAA-MM) aux catégories fiables : avant, l'export ne donnait pas le détail de la carte. */
  categories_depuis: string | null;
  /** Comme resume.qualite, mais depuis categories_depuis quand il tombe dans les 12 derniers mois. */
  flou: Qualite;
}

export interface Resume {
  version: number;
  genere_le?: string;
  export_du: string;
  mois: string;
  mois_courant: { entrees: number; sorties: number; epargne: number; categories: CategorieMontant[] };
  historique: { mois: string; entrees: number; sorties: number; epargne: number }[];
  echeances: Echeance[];
  solde_courant: number | null;
  point_bas: { date: string; solde: number } | null;
  qualite: Qualite;
}

export interface Qualite {
  a_classer: number;
  carte_sans_detail: number;
  virements_envoyes: number;
}

export interface Echeance {
  date: string;
  libelle: string;
  categorie: string;
  montant: number;
  estime: boolean;
  source: "recurrent" | "a_venir";
  jours: number;
}

export interface MoisStats {
  mois: string;
  entrees: number;
  sorties: number;
  epargne: number;
  categories: CategorieMontant[];
}

export interface CategorieMontant {
  nom: string;
  montant: number;
}

export interface OperationVue {
  id: string;
  compte: string;
  type_compte: string;
  date: string;
  depense: string;
  montant: number;
  libelle: string;
  marchand: string;
  categorie: string;
  moyen: string;
  interne: boolean;
  doublon: boolean;
}

export interface Marchand {
  marchand: string;
  categorie: string;
  nb: number;
  montant: number;
  derniere: string;
}

export interface Compte {
  id: string;
  /** CHECKING, SAVINGS, CARD, MARKET (placements), LOAN… */
  type_compte: string;
  nom: string;
  banque: string | null;
  solde: number | null;
  /** Date du solde (AAAA-MM-JJ). */
  solde_au: string | null;
  /** Saisi à la main : seul son solde est connu. */
  manuel: boolean;
  export: string;
}

/** Paiement reconnu trois mois de suite : abonnement, loyer, assurance… */
export interface Recurrent {
  nom: string;
  categorie: string;
  /** Dernier montant payé, positif. */
  montant: number;
  dernier: string;
}

/** Ce qu'on peut dépenser avant la prochaine paie sans que le compte courant passe sous zéro. */
export interface Libre {
  /** Solde le plus bas d'ici la paie, prélèvements prévus compris (négatif : il manquera cette somme). */
  montant: number;
  /** Prélèvements prévus avant la paie, positif. */
  promis: number;
  /** Jours d'ici la paie (ou la fin de la prévision), au moins 1. */
  jours: number;
  paie: { date: string; montant: number } | null;
}

export type Onglet = "mois" | "depenses" | "abonnements" | "operations" | "comptes" | "assistant" | "reglages";
