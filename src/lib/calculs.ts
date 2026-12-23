// Calculs d'affichage dérivés du Payload. Le cœur Rust fait les vrais calculs ; ici seulement des vues.
import type { Echeance, MoisStats, OperationVue, Payload } from "../types";
import { decalerMois, isoJour, jour, moisDe } from "./format";

export const A_CLASSER = "À classer";
export const EPARGNE = "Épargne et placements";
const COURANT = new Set(["CHECKING", "CARD"]);

/** Même règle que month_stats : une sortie du compte courant ou de la carte, ni interne, ni relevé remplacé. */
export function estSortie(o: OperationVue) {
  return COURANT.has(o.type_compte) && !o.interne && !o.doublon && o.montant < 0 && o.categorie !== EPARGNE;
}

export interface JourProjete {
  date: string;
  solde: number;
  echeances: Echeance[];
}

/** Solde du compte courant jour par jour, d'aujourd'hui à l'horizon des échéances (45 jours). */
export function projection(p: Payload, horizon = 45): JourProjete[] {
  const depart = p.resume.solde_courant;
  if (depart == null) return [];
  const parJour = new Map<string, Echeance[]>();
  for (const e of p.resume.echeances) parJour.set(e.date, [...(parJour.get(e.date) ?? []), e]);
  const jours: JourProjete[] = [];
  let solde = depart;
  const d = jour(p.aujourd_hui);
  for (let i = 0; i <= horizon; i++) {
    const date = isoJour(d);
    const ech = parJour.get(date) ?? [];
    solde = Math.round((solde + ech.reduce((s, e) => s + e.montant, 0)) * 100) / 100;
    jours.push({ date, solde, echeances: ech });
    d.setDate(d.getDate() + 1);
  }
  return jours;
}

/** Les n derniers mois terminés avant `mois`. */
export function moisPrecedents(tous: MoisStats[], mois: string, n = 6) {
  const voulus = new Set(Array.from({ length: n }, (_, i) => decalerMois(mois, -(i + 1))));
  return tous.filter((m) => voulus.has(m.mois));
}

/** Moyenne mensuelle d'une catégorie sur les mois donnés (0 si absente). */
export function moyenneCategorie(mois: MoisStats[], nom: string) {
  if (!mois.length) return 0;
  return mois.reduce((s, m) => s + (m.categories.find((c) => c.nom === nom)?.montant ?? 0), 0) / mois.length;
}

/** Rythme : sorties du mois en cours jusqu'à aujourd'hui, et moyenne à la même date sur les 6 mois d'avant. */
export function rythme(p: Payload) {
  const auj = p.aujourd_hui;
  const jourDuMois = Number(auj.slice(8, 10));
  const mois = moisDe(auj);
  const precedents = new Set(Array.from({ length: 6 }, (_, i) => decalerMois(mois, -(i + 1))));
  let courant = 0;
  const parMois = new Map<string, number>();
  for (const o of p.operations) {
    if (!estSortie(o) || Number(o.depense.slice(8, 10)) > jourDuMois) continue;
    const m = moisDe(o.depense);
    if (m === mois && o.depense <= auj) courant -= o.montant;
    else if (precedents.has(m)) parMois.set(m, (parMois.get(m) ?? 0) - o.montant);
  }
  const habituel = parMois.size ? [...parMois.values()].reduce((a, b) => a + b, 0) / parMois.size : null;
  return { courant, habituel, jourDuMois, nbMois: parMois.size };
}

/** Plus grosses sorties d'un mois (vue des mois passés). */
export function plusGrossesSorties(p: Payload, mois: string, n = 8) {
  return p.operations
    .filter((o) => estSortie(o) && moisDe(o.depense) === mois)
    .sort((a, b) => a.montant - b.montant)
    .slice(0, n);
}

/** Dernier mois connu (celui de l'export), sinon le mois d'aujourd'hui. */
export function moisCourant(p: Payload) {
  return p.resume.mois || moisDe(p.aujourd_hui);
}

/** Début des catégories quand il coupe la fenêtre de 12 mois (mois en cours compris), sinon null. */
export function debutCategories(p: Payload) {
  const d = p.categories_depuis;
  return d && d > decalerMois(moisCourant(p), -11) ? d : null;
}

const ageDe = (p: Payload, date: string) => Math.round((jour(p.aujourd_hui).getTime() - jour(date).getTime()) / 86_400_000);

/** Jours après lesquels un solde ne vaut plus pour aujourd'hui. */
export const VIEUX = 7;

/** Ce qui rend « Il te reste » discutable : un solde qui date, ou un compte courant dont le solde manque. */
export function fiabilite(p: Payload) {
  const courants = p.comptes.filter((c) => c.type_compte === "CHECKING" && !c.manuel);
  const au = courants.flatMap((c) => (c.solde !== null && c.solde_au ? [c.solde_au.slice(0, 10)] : [])).sort()[0] ?? null;
  return { au, age: au ? ageDe(p, au) : 0, sansSolde: courants.filter((c) => c.solde === null) };
}

/** De quand datent les comptes : leur solde courant le moins frais, sinon le dernier import (null : rien d'importé). */
export function fraicheur(p: Payload) {
  const au = fiabilite(p).au ?? p.export_du;
  return au ? { au, age: ageDe(p, au) } : null;
}

/** Échelle « jolie » pour un axe : bornes arrondies et 3 à 5 graduations. */
export function graduations(min: number, max: number, cible = 4) {
  const etendue = Math.max(max - min, 1);
  const brut = etendue / cible;
  const puissance = 10 ** Math.floor(Math.log10(brut));
  const pas = [1, 2, 2.5, 5, 10].map((k) => k * puissance).find((k) => etendue / k <= cible + 1) ?? puissance * 10;
  const debut = Math.floor(min / pas) * pas;
  const fin = Math.ceil(max / pas) * pas;
  const ticks: number[] = [];
  for (let v = debut; v <= fin + pas / 2; v += pas) ticks.push(Math.round(v * 100) / 100);
  return { debut, fin, ticks };
}
