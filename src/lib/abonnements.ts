// Dépenses qui reviennent (abonnements, charges fixes), tenues dans abonnements.csv : lecture, statut à une date, coût
// par mois et par an, ajout, modification et retrait d'une ligne sans toucher au reste du fichier. Le fichier reste
// lisible à la main. Rapproche aussi la liste de ce que la banque prélève vraiment (`rapprocher`).
import type { Recurrent } from "../types";

export type Rythme = "mois" | "an";

export interface Abonnement {
  nom: string;
  /** Coût d'un prélèvement, en euros ; 0 pour une offre gratuite. */
  montant: number;
  rythme: Rythme;
  /** Jour du prélèvement dans le mois, null si inconnu. */
  jour: number | null;
  /** Pour un annuel : mois du prélèvement (1 à 12), null si inconnu. */
  mois: number | null;
  categorie: string;
  /** Période d'activité (AAAA-MM-JJ) ; `fin` est le premier jour sans l'abonnement. */
  debut: string | null;
  fin: string | null;
  note: string;
}

export interface Lecture {
  abonnements: Abonnement[];
  /** Lignes non vides qui n'ont pas pu être lues (montant ou rythme manquant…). */
  ignorees: string[];
}

const DATE = /^\d{4}-\d{2}-\d{2}$/;
const ENTETE = "nom;montant;rythme;jour;mois;categorie;debut;fin;note";

function entier(texte: string, min: number, max: number) {
  const n = Number(texte.trim());
  return texte.trim() && Number.isInteger(n) && n >= min && n <= max ? n : null;
}

/** « 1 234,50 € » -> 1234.5 ; NaN si ce n'est pas un montant. */
export function lireMontant(texte: string) {
  const chiffre = texte.replace(/[\s\u00a0\u202f€]/g, "").replace(",", ".");
  return chiffre ? Number(chiffre) : Number.NaN;
}

const utile = (ligne: string) => {
  const t = ligne.replace(/^\ufeff/, "").trim();
  return t !== "" && !t.startsWith("#") && !/^nom\s*;/i.test(t);
};

/** Lit abonnements.csv : séparateur « ; », virgule décimale, lignes « # » ignorées, en-tête facultatif. */
export function lireAbonnements(texte: string): Lecture {
  const abonnements: Abonnement[] = [];
  const ignorees: string[] = [];
  for (const brute of texte.replace(/^\ufeff/, "").split(/\r?\n/)) {
    if (!utile(brute)) continue;
    const ligne = brute.trim();
    const [nom = "", montant = "", rythme = "", jour = "", mois = "", categorie = "", debut = "", fin = "", ...reste] = ligne
      .split(";")
      .map((c) => c.trim());
    // montant vide = illisible ; « 0 » = offre gratuite, gardée
    const valeur = lireMontant(montant);
    const r = rythme.toLowerCase().replace(/^(mensuel|mois)$/, "mois").replace(/^(annuel|an|année|annee)$/, "an");
    if (!nom || !Number.isFinite(valeur) || valeur < 0 || (r !== "mois" && r !== "an")) {
      ignorees.push(nom || ligne);
      continue;
    }
    abonnements.push({
      nom,
      montant: valeur,
      rythme: r,
      jour: entier(jour, 1, 31),
      mois: r === "an" ? entier(mois, 1, 12) : null,
      categorie: categorie || "Abonnements",
      debut: DATE.test(debut) ? debut : null,
      fin: DATE.test(fin) ? fin : null,
      note: reste.join(";").trim(),
    });
  }
  return { abonnements, ignorees };
}

/** Un champ ne contient ni séparateur ni retour à la ligne ; « # » en tête ferait un commentaire. */
const champ = (s: string) => s.replace(/\s*[;\r\n]+\s*/g, ", ").replace(/^#+\s*/, "").trim();

const ecrireLigne = (a: Abonnement) =>
  [champ(a.nom), String(a.montant).replace(".", ","), a.rythme, a.jour ?? "", a.rythme === "an" ? (a.mois ?? "") : "", champ(a.categorie), a.debut ?? "", a.fin ?? "", champ(a.note)].join(";");

/**
 * Remplace la ligne `nom` (null : la retire ; `nom` absent : en ajoute une à la fin) sans toucher aux autres
 * (commentaires et ordre gardés). Renvoie null si la ligne n'est pas trouvée.
 */
export function changerLigne(texte: string, nom: string | null, a: Abonnement | null): string | null {
  if (nom === null) {
    if (!a) return null;
    const base = texte.trim() ? texte.replace(/\s*$/, "\n") : `${ENTETE}\n`;
    return `${base}${ecrireLigne(a)}\n`;
  }
  const lignes = texte.split("\n");
  const i = lignes.findIndex((l) => utile(l) && l.replace(/^\ufeff/, "").split(";")[0].trim() === nom);
  if (i < 0) return null;
  if (a) lignes[i] = ecrireLigne(a) + (lignes[i].endsWith("\r") ? "\r" : "");
  else lignes.splice(i, 1);
  return lignes.join("\n");
}

export type Statut = "en_cours" | "arrete" | "bientot";

/** À une date (AAAA-MM-JJ) : arrêté dès sa date de fin, « bientôt » tant que son début n'est pas arrivé. */
export function statut(a: Abonnement, auj: string): Statut {
  if (a.fin && a.fin <= auj) return "arrete";
  if (a.debut && a.debut > auj) return "bientot";
  return "en_cours";
}

/** Coût d'un mois moyen : un annuel compte pour un douzième. */
export const parMois = (a: Abonnement) => (a.rythme === "mois" ? a.montant : a.montant / 12);
/** Coût sur une année pleine. */
export const parAn = (a: Abonnement) => (a.rythme === "mois" ? a.montant * 12 : a.montant);
export const somme = (l: Abonnement[]) => l.reduce((s, a) => s + parMois(a), 0);

// ---------- la liste face à la banque ----------

const mots = (s: string) =>
  new Set(
    s
      .normalize("NFD")
      .replace(/\p{M}/gu, "")
      .toLowerCase()
      .split(/[^a-z0-9]+/)
      .filter((m) => m.length >= 4),
  );
const proche = (x: number, y: number, part: number) => Math.abs(x - y) <= Math.max(x, y) * part;

/** Même dépense : au centime près, ou un mot du nom en commun et un prix voisin (une hausse reste la même). */
function memeDepense(a: Abonnement, r: Recurrent) {
  if (a.rythme !== "mois" || a.montant === 0) return false;
  if (proche(a.montant, r.montant, 0.0005)) return true;
  const connus = mots(a.nom);
  return proche(a.montant, r.montant, 0.35) && [...mots(r.nom)].some((m) => connus.has(m));
}

export interface Rapprochement {
  /** Ce que la banque prélève chaque mois et qui n'est pas dans la liste. */
  nouveaux: Recurrent[];
  /** Marqué résilié, mais prélevé depuis. */
  encorePreleves: { a: Abonnement; r: Recurrent }[];
  /** En cours, mais prélevé à un autre prix que celui de la liste. */
  prixChanges: { a: Abonnement; r: Recurrent }[];
}

export function rapprocher(liste: Abonnement[], recurrents: Recurrent[], auj: string): Rapprochement {
  const res: Rapprochement = { nouveaux: [], encorePreleves: [], prixChanges: [] };
  const libres = [...liste];
  for (const r of recurrents) {
    // au centime près d'abord : deux abonnements voisins ne se volent pas leur prélèvement
    const i = [0.0005, 1].reduce((t, part) => (t >= 0 ? t : libres.findIndex((a) => memeDepense(a, r) && proche(a.montant, r.montant, part))), -1);
    if (i < 0) {
      res.nouveaux.push(r);
      continue;
    }
    const [a] = libres.splice(i, 1);
    if (statut(a, auj) === "arrete") {
      if (r.dernier > a.fin!) res.encorePreleves.push({ a, r });
    } else if (!proche(a.montant, r.montant, 0.01)) {
      res.prixChanges.push({ a, r });
    }
  }
  return res;
}
