// Ce que Maille voit sans IA : des pistes chiffrées (doublons d'abonnements, prélèvements qui continuent, échéances
// proches, argent qui dort) et deux repères (10 € gagnés, matelas). Tout se calcule ici, rien ne sort de l'ordinateur.
import type { NomIcone } from "../components/icones";
import type { Onglet, Payload } from "../types";
import { type Abonnement, parAn, rapprocher, statut } from "./abonnements";
import { estFixe, fenetre, sortiesDe } from "./analyse";
import { decalerMois, enPhrase, euros, eurosRonds, isoJour, jour, jourMois, joursEntre, moisDe } from "./format";

export interface Piste {
  id: string;
  /** Verbe + nom : ce qu'il y a à faire. */
  titre: string;
  pourquoi: string;
  /** Son rond : le logo de l'abonnement, ou une icône. */
  rond: { nom?: string; categorie?: string; icone?: NomIcone };
  /** Ce que ça rapporte par an ; null si on ne peut pas le chiffrer. */
  gain: number | null;
  /** Écran où agir. */
  ou: Onglet;
}

/** Services qui font la même chose : au-delà de `seuil`, le moins cher des payants est de trop. */
const FAMILLES: { id: string; seuil: number; est: (a: Abonnement) => boolean; titre: string; rond: Piste["rond"] }[] = [
  { id: "sport", seuil: 2, est: (a) => a.categorie === "Sport", titre: "Garder un seul sport", rond: { categorie: "Sport" } },
  {
    id: "musique",
    seuil: 2,
    est: (a) => /spotify|deezer|apple music|qobuz|tidal|youtube (music|premium)|amazon music|soundcloud/i.test(a.nom),
    titre: "Garder une seule appli de musique",
    rond: { categorie: "Abonnements" },
  },
  {
    id: "video",
    seuil: 3,
    est: (a) => /netflix|disney|prime video|amazon prime|canal ?\+|\bmax\b|hbo|paramount|crunchyroll|apple tv|molotov|mubi/i.test(a.nom),
    titre: "Garder deux plateformes vidéo",
    rond: { categorie: "Abonnements", icone: "video" },
  },
  {
    id: "ia",
    seuil: 2,
    est: (a) => /claude|chatgpt|openai|gemini|google ai|mistral|le chat|perplexity|copilot|grok/i.test(a.nom),
    titre: "Choisir une seule IA",
    rond: { categorie: "Abonnements", icone: "sparkles" },
  },
  {
    id: "stockage",
    seuil: 2,
    est: (a) => /icloud|google (one|drive)|dropbox|onedrive|microsoft 365|pcloud|kdrive|proton drive/i.test(a.nom),
    titre: "Garder un seul stockage",
    rond: { categorie: "Abonnements", icone: "folder" },
  },
  {
    id: "jeux",
    seuil: 2,
    est: (a) => /playstation|ps ?plus|game ?pass|xbox|nintendo switch online|ea play|ubisoft ?\+/i.test(a.nom),
    titre: "Garder un seul abonnement de jeux",
    rond: { categorie: "Loisirs" },
  },
];
const FRAIS = /\b(FRAIS|AGIOS|COMMISSION|COTIS\w* (CARTE|COMPTE)|INTERETS? DEBITEURS?)\b/;

/** Prochain prélèvement d'un annuel dont on connaît le mois. */
function prochain(a: Abonnement, auj: string): string | null {
  if (a.rythme !== "an" || !a.mois) return null;
  const d = jour(auj);
  const le = (annee: number) => isoJour(new Date(annee, a.mois! - 1, a.jour ?? 1, 12));
  return le(d.getFullYear()) >= auj ? le(d.getFullYear()) : le(d.getFullYear() + 1);
}

/** Pistes, la plus rentable d'abord, et leur total sans compter deux fois le même abonnement. */
export function pistes(p: Payload, liste: Abonnement[]): { pistes: Piste[]; total: number } {
  const auj = p.aujourd_hui;
  const actifs = liste.filter((a) => statut(a, auj) === "en_cours");
  const out: Piste[] = [];
  const comptes = new Map<string, number>(); // nom -> gain déjà compté
  const ajouter = (piste: Omit<Piste, "gain" | "rond"> & Partial<Piste>, a: Abonnement, gain = parAn(a)) => {
    out.push({ rond: { nom: a.nom, categorie: a.categorie }, ...piste, gain });
    comptes.set(a.nom, Math.max(comptes.get(a.nom) ?? 0, gain));
  };
  const { encorePreleves, prixChanges } = rapprocher(liste, p.recurrents, auj);

  for (const { a, r } of encorePreleves)
    ajouter({ id: `rembourser-${a.nom}`, titre: `Faire rembourser ${a.nom}`, pourquoi: `Prélevé malgré l'arrêt, le ${jourMois(r.dernier)}`, ou: "abonnements" }, a, r.montant * 12);
  for (const a of actifs.filter((a) => /r[ée]silier|arr[êe]ter/i.test(a.note)))
    ajouter({ id: `resilier-${a.nom}`, titre: `Résilier ${a.nom}`, pourquoi: "Tu l'as noté", ou: "abonnements" }, a);
  for (const f of FAMILLES) {
    const l = actifs.filter(f.est);
    const payants = l.filter((a) => a.montant > 0).sort((x, y) => parAn(x) - parAn(y));
    if (l.length < f.seuil || !payants.length) continue;
    ajouter({ id: f.id, titre: f.titre, pourquoi: enPhrase(l.map((a) => a.nom)), rond: f.rond, ou: "abonnements" }, payants[0]);
  }
  for (const a of actifs) {
    const le = prochain(a, auj);
    if (!le || a.montant <= 0 || joursEntre(auj, le) > 45) continue;
    ajouter({ id: `annuel-${a.nom}`, titre: `Garder ${a.nom} ou pas`, pourquoi: `${euros(a.montant)} d'un coup le ${jourMois(le)}`, ou: "abonnements" }, a);
  }
  for (const { a, r } of prixChanges.filter(({ a, r }) => r.montant > a.montant))
    ajouter({ id: `hausse-${a.nom}`, titre: `Contester la hausse de ${a.nom}`, pourquoi: `${euros(a.montant)} avant, ${euros(r.montant)} maintenant`, ou: "abonnements" }, a, (r.montant - a.montant) * 12);

  const depuis = `${decalerMois(moisDe(auj), -12)}-01`;
  const frais = p.operations.filter((o) => !o.doublon && o.montant < 0 && o.depense >= depuis && FRAIS.test(o.libelle.toUpperCase())).reduce((s, o) => s - o.montant, 0);
  if (frais >= 10) out.push({ id: "frais", titre: "Négocier tes frais de banque", pourquoi: `${eurosRonds(frais)} en un an`, rond: { icone: "pillar" }, gain: null, ou: "operations" });

  const { depenses } = moyennes(p);
  const dort = p.libre ? p.libre.montant - depenses : 0;
  if (depenses > 0 && dort > 300)
    out.push({ id: "dort", titre: `Mettre ${eurosRonds(Math.floor(dort / 50) * 50)} sur un livret`, pourquoi: "Ça dort sur ton compte courant", rond: { categorie: "Épargne et placements" }, gain: null, ou: "comptes" });

  out.sort((x, y) => (y.gain ?? -1) - (x.gain ?? -1));
  return { pistes: out, total: [...comptes.values()].reduce((s, g) => s + g, 0) };
}

/** Moyennes par mois sur les six derniers mois lisibles. */
export function moyennes(p: Payload) {
  const { mois } = fenetre(p, "6");
  const n = Math.max(mois.length, 1);
  const voulus = new Set(mois);
  const stats = p.mois.filter((m) => voulus.has(m.mois));
  const ops = sortiesDe(p, mois);
  const depenses = ops.reduce((s, o) => s - o.montant, 0) / n;
  const fixes = ops.filter(estFixe).reduce((s, o) => s - o.montant, 0) / n;
  return { mois: mois.length, entrees: stats.reduce((s, m) => s + m.entrees, 0) / n, depenses, fixes };
}

export interface Repartition {
  /** Euros (sur 10) pour les charges fixes, la vie courante et ce qui reste ; au-delà de 10 : `trop`. */
  fixes: number;
  courant: number;
  garde: number;
  trop: number;
}
/** « Sur 10 € gagnés » : null sans revenu connu. */
export function surDix(p: Payload): Repartition | null {
  const m = moyennes(p);
  if (m.entrees <= 0 || m.mois === 0) return null;
  const fixes = Math.round((m.fixes / m.entrees) * 10);
  const courant = Math.round(((m.depenses - m.fixes) / m.entrees) * 10);
  return { fixes, courant, garde: Math.max(10 - fixes - courant, 0), trop: Math.max(fixes + courant - 10, 0) };
}

/** Mois de dépenses que couvre l'épargne disponible ; null si on ne peut pas le dire. */
export function matelas(p: Payload): { mois: number; epargne: number } | null {
  const livrets = p.comptes.filter((c) => c.type_compte === "SAVINGS" && c.solde !== null);
  const { depenses } = moyennes(p);
  if (!livrets.length || depenses <= 0) return null;
  const epargne = livrets.reduce((s, c) => s + c.solde!, 0);
  return { mois: epargne / depenses, epargne };
}

