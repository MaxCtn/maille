// Ce qui permet de reconnaître une catégorie d'un coup d'œil : son icône, sa couleur, son nom court.
import type { NomIcone } from "../components/icones";
import { A_CLASSER } from "./calculs";

export const CARTE_SANS_DETAIL = "Carte (détail indisponible)";

const ICONES: Record<string, NomIcone> = {
  Courses: "apple",
  "Restaurants et sorties": "cutlery",
  Transports: "metro",
  Carburant: "car",
  "Logement et énergie": "home",
  Assurances: "lock",
  "Télécom et internet": "phone",
  Abonnements: "play",
  Sport: "walk",
  Santé: "heart",
  Shopping: "bag",
  Études: "graduation-hat",
  "Impôts et administration": "paper",
  "Épargne et placements": "piggy-bank",
  "Cadeaux et dons": "star",
  Voyages: "map-pin",
  Loisirs: "emoji",
  Divers: "tag",
  Salaire: "arrow-down-box",
  Aides: "accessibility",
  "Achats en ligne (PayPal)": "globe",
  [CARTE_SANS_DETAIL]: "card",
  "Retraits d'espèces": "arrow-up-box",
  "Virements envoyés": "arrow-right-up",
  "Virements reçus": "arrow-left-down",
  [A_CLASSER]: "help-circle",
};

export const iconeDe = (categorie: string): NomIcone => ICONES[categorie] ?? "tag";

/** Les couleurs de index.css (--c-…). « encre » : l'argent qui rentre. */
export type Teinte = "bleu" | "orange" | "violet" | "jaune" | "rose" | "ciel" | "brun" | "marine" | "gris" | "encre";
const TEINTES: Record<string, Teinte> = {
  "Logement et énergie": "bleu",
  Courses: "orange",
  "Restaurants et sorties": "rose",
  Shopping: "violet",
  Transports: "jaune",
  Carburant: "brun",
  "Virements envoyés": "marine",
  Abonnements: "ciel",
  "Télécom et internet": "ciel",
  Voyages: "ciel",
  Assurances: "marine",
  Études: "marine",
  "Épargne et placements": "marine",
  "Achats en ligne (PayPal)": "marine",
  Santé: "rose",
  "Cadeaux et dons": "rose",
  Sport: "orange",
  Loisirs: "jaune",
  "Impôts et administration": "brun",
  "Retraits d'espèces": "brun",
  Salaire: "encre",
  Aides: "encre",
  "Virements reçus": "encre",
};
const LIBRES: Teinte[] = ["bleu", "orange", "violet", "jaune", "ciel", "brun", "rose", "marine"];

export const teinteDe = (categorie: string): Teinte => TEINTES[categorie] ?? "gris";
export const couleur = (t: Teinte) => `var(--c-${t})`;

/** Les couleurs de catégories montrées ensemble : la sienne d'abord, une autre si elle est déjà prise. */
export function teintes(noms: string[]): Map<string, Teinte> {
  const choix = new Map<string, Teinte>();
  const prises = new Set<Teinte>();
  for (const n of noms) {
    const voulue = teinteDe(n);
    const t = voulue !== "gris" && prises.has(voulue) ? (LIBRES.find((x) => !prises.has(x)) ?? "gris") : voulue;
    prises.add(t);
    choix.set(n, t);
  }
  return choix;
}

/** Nom court, pour les rangées étroites. */
const COURTS: Record<string, string> = {
  "Restaurants et sorties": "Restaurants",
  "Logement et énergie": "Logement",
  "Télécom et internet": "Télécom",
  "Impôts et administration": "Impôts",
  "Épargne et placements": "Épargne",
  "Cadeaux et dons": "Cadeaux",
  "Achats en ligne (PayPal)": "PayPal",
  [CARTE_SANS_DETAIL]: "Carte sans détail",
  "Retraits d'espèces": "Espèces",
  "Virements envoyés": "Virements",
  "Virements entre amis": "Entre amis",
  "Virements reçus": "Virements reçus",
  [A_CLASSER]: "À ranger",
};
export const nomCourt = (categorie: string) => COURTS[categorie] ?? categorie;

/** Catégories que Maille ne sait pas détailler : affichées en retrait. */
export const estFlou = (categorie: string) => categorie === A_CLASSER || categorie === CARTE_SANS_DETAIL;
