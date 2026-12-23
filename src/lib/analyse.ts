// Analyses des dépenses sur une période : par catégorie et par commerçant.
// Seuls les mois « lisibles » comptent : un mois où la carte sans détail fait au moins la moitié des sorties est
// mis de côté (même règle que le cœur), sinon il fausserait toutes les parts et toutes les comparaisons.
import type { OperationVue, Payload } from "../types";
import { estSortie, moisCourant } from "./calculs";
import { CARTE_SANS_DETAIL } from "./categories";
import { decalerMois, moisDe } from "./format";

export type Periode = "3" | "6" | "12" | "annee";
export const PERIODES: { id: Periode; nom: string }[] = [
  { id: "3", nom: "3 mois" },
  { id: "6", nom: "6 mois" },
  { id: "12", nom: "12 mois" },
  { id: "annee", nom: "Cette année" },
];

/** Mois où la banque n'a pas donné le détail de la carte (au moins la moitié des sorties). */
export function moisFlous(p: Payload): Set<string> {
  const flous = new Set<string>();
  for (const m of p.mois) {
    const sansDetail = m.categories.find((c) => c.nom === CARTE_SANS_DETAIL)?.montant ?? 0;
    if (m.sorties > 0 && 2 * Math.abs(sansDetail) >= m.sorties) flous.add(m.mois);
  }
  return flous;
}

export interface Fenetre {
  /** Mois retenus (terminés et lisibles), du plus ancien au plus récent. */
  mois: string[];
  /** Mois de la période mis de côté faute de détail de la carte. */
  ecartes: string[];
}

/** Mois terminés de la période ; « Cette année » va de janvier au dernier mois terminé (sinon 12 mois). */
export function fenetre(p: Payload, periode: Periode): Fenetre {
  const fin = decalerMois(moisCourant(p), -1);
  let n = periode === "annee" ? Number(fin.slice(5, 7)) : Number(periode);
  if (periode === "annee" && fin.slice(0, 4) !== moisCourant(p).slice(0, 4)) n = 12;
  const connus = new Set(p.mois.map((m) => m.mois));
  const flous = moisFlous(p);
  const tous = Array.from({ length: n }, (_, i) => decalerMois(fin, i - n + 1)).filter((m) => connus.has(m));
  return { mois: tous.filter((m) => !flous.has(m)), ecartes: tous.filter((m) => flous.has(m)) };
}

/** Sorties des mois donnés (hors carte sans détail résiduelle, comptée à part). */
export function sortiesDe(p: Payload, mois: string[]) {
  const voulus = new Set(mois);
  return p.operations.filter((o) => estSortie(o) && voulus.has(moisDe(o.depense)));
}

const FIXES = new Set(["Logement et énergie", "Assurances", "Télécom et internet", "Abonnements"]);
/** Charge fixe : prélevée automatiquement, ou d'une catégorie qui revient chaque mois au même prix. */
export const estFixe = (o: OperationVue) => o.moyen === "prelevement" || FIXES.has(o.categorie);

const cout = (o: OperationVue) => -o.montant;

export interface StatCategorie {
  nom: string;
  total: number;
  parMois: number;
  part: number;
  /** Montant de chaque mois de la fenêtre, dans l'ordre de `mois`. */
  serie: number[];
  nb: number;
}

export function parCategorie(ops: OperationVue[], mois: string[]): StatCategorie[] {
  const total = ops.reduce((s, o) => s + cout(o), 0);
  const groupes = new Map<string, OperationVue[]>();
  for (const o of ops) groupes.set(o.categorie, [...(groupes.get(o.categorie) ?? []), o]);
  return [...groupes.entries()]
    .map(([nom, liste]) => {
      const t = liste.reduce((s, o) => s + cout(o), 0);
      return {
        nom,
        total: t,
        parMois: mois.length ? t / mois.length : 0,
        part: total > 0 ? t / total : 0,
        serie: mois.map((m) => liste.filter((o) => moisDe(o.depense) === m).reduce((s, o) => s + cout(o), 0)),
        nb: liste.length,
      };
    })
    .sort((a, b) => b.total - a.total);
}

export interface StatMarchand {
  marchand: string;
  categorie: string;
  nb: number;
  total: number;
  ticket: number;
  derniere: string;
  serie: number[];
}

export function parMarchand(ops: OperationVue[], mois: string[]): StatMarchand[] {
  const groupes = new Map<string, OperationVue[]>();
  for (const o of ops) {
    const cle = o.marchand || o.libelle;
    groupes.set(cle, [...(groupes.get(cle) ?? []), o]);
  }
  return [...groupes.entries()]
    .map(([marchand, liste]) => {
      const total = liste.reduce((s, o) => s + cout(o), 0);
      const cats = new Map<string, number>();
      for (const o of liste) cats.set(o.categorie, (cats.get(o.categorie) ?? 0) + 1);
      return {
        marchand,
        categorie: [...cats.entries()].sort((a, b) => b[1] - a[1])[0][0],
        nb: liste.length,
        total,
        ticket: total / liste.length,
        derniere: liste.reduce((d, o) => (o.depense > d ? o.depense : d), ""),
        serie: mois.map((m) => liste.filter((o) => moisDe(o.depense) === m).reduce((s, o) => s + cout(o), 0)),
      };
    })
    .sort((a, b) => b.total - a.total);
}

export interface JourDepense {
  date: string;
  /** Dépenses de tous les jours : ni charges fixes, ni relevé de carte sans détail. */
  montant: number;
  ops: OperationVue[];
}

/** Ce qui est sorti chaque jour pour la vie courante, par date d'achat. */
export function parJour(p: Payload): Map<string, JourDepense> {
  const jours = new Map<string, JourDepense>();
  for (const o of p.operations) {
    if (!estSortie(o) || estFixe(o) || o.categorie === CARTE_SANS_DETAIL) continue;
    const j = jours.get(o.depense) ?? { date: o.depense, montant: 0, ops: [] };
    j.montant += cout(o);
    j.ops.push(o);
    jours.set(o.depense, j);
  }
  return jours;
}
