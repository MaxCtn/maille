// Banques reliées, fichiers importés, comptes tenus à la main : le pont vers le cœur, et sa doublure en mode exemple
// (rien n'est appelé ni écrit, tout a l'air vrai). `useMiseAJour` porte le bouton « Mettre à jour ».
import { useCallback, useEffect, useState } from "react";
import type { Compte, Payload } from "../types";
import { appeler, dansTauri, enExemple, messageErreur, pause, useExemple } from "./donnees";
import { isoJour } from "./format";

/** Page de retour après l'accord de la banque : elle rouvre l'app (public/retour/index.html). */
export const RETOUR = "https://maxctn.github.io/maille/retour/";
export const DEPOT = "https://github.com/MaxCtn/maille";

export interface Banque {
  nom: string;
  pays: string;
  beta: boolean;
}
export interface Connexion {
  id: string;
  banque: string;
  pays: string;
  /** Dernier jour de l'accord (AAAA-MM-JJ). */
  valide_jusqu_au: string;
  jours: number;
  comptes: number;
}
export interface EtatBanques {
  /** Identifiant de l'application Enable Banking de la personne ; null : pas encore créée. */
  application: string | null;
  connexions: Connexion[];
}
export interface Application {
  id: string;
  /** Faux tant qu'aucun compte n'a été autorisé sur le site d'Enable Banking. */
  active: boolean;
}
export interface Demande {
  url: string;
  banque: string;
}
/** Une banque qui n'est pas à jour ; `expire` : son accord est terminé, `incomplet` : le refaire comble ce qui manque. */
export interface Probleme {
  banque: string;
  expire: boolean;
  incomplet: boolean;
  message: string;
}

export interface Correspondance {
  date: number;
  libelle: number[];
  montant: number | null;
  debit: number | null;
  credit: number | null;
  date_operation: number | null;
}
export interface Apercu {
  format: "csv" | "ofx" | "qif";
  banque: string | null;
  colonnes: string[];
  lignes: string[][];
  correspondance: Correspondance | null;
  operations: { date: string; libelle: string; montant: number }[];
  nb: number;
  illisibles: number;
  du: string | null;
  au: string | null;
  compte: string | null;
  type_compte: string | null;
  solde: number | null;
  solde_au: string | null;
}
export interface Cible {
  /** Compte existant ; null : un nouveau. */
  compte_id: string | null;
  nom: string;
  type_compte: string;
  banque: string;
  solde: number | null;
  solde_au: string | null;
}
export interface Releve {
  nom: string;
  /** Contenu du fichier, en base64 : les octets passent tels quels (l'encodage se devine côté Rust). */
  contenu: string;
}
export interface BilanFichier {
  ajoutees: number;
  deja_la: number;
  illisibles: number;
}

const BANQUES_EXEMPLE = ["Banque des Lilas", "Crédit du Canal", "Caisse du Phare", "Néo Exemple", "Banque Marine", "Crédit des Alpages", "La Banque du Coin", "Mutuelle des Dunes"];
let exemple: EtatBanques = { application: null, connexions: [] };
export function remettreExemple() {
  const fin = new Date(Date.now() + 142 * 86_400_000);
  exemple = { application: null, connexions: [{ id: "session", banque: "Banque des Lilas", pays: "FR", valide_jusqu_au: isoJour(fin), jours: 142, comptes: 3 }] };
}
remettreExemple();

/** Une commande du cœur, ou ce que l'exemple répond à sa place. */
async function commande<T>(nom: string, args: Record<string, unknown>, simule: () => T | Promise<T>, attente = 350): Promise<T> {
  if (!enExemple()) return appeler<T>(nom, args);
  await pause(attente);
  return simule();
}

export const etatBanques = () => commande<EtatBanques>("banques_etat", {}, () => exemple, 0);
export const enregistrerApplication = (nom: string, pem: string) =>
  commande<Application>("banques_application", { nom, pem }, () => ({ id: (exemple.application = "exemple"), active: false }), 700);
export const verifierApplication = () => commande<Application>("banques_verifier", {}, () => ({ id: "exemple", active: true }), 600);
export const listeBanques = (pays: string) => commande<Banque[]>("banques_liste", { pays }, () => BANQUES_EXEMPLE.map((nom) => ({ nom, pays, beta: false })));
/** Prépare l'accord et ouvre la page de la banque dans le navigateur. */
export const demanderAccord = (banque: string, pays: string) => commande<Demande>("banques_demander", { banque, pays }, () => ({ url: "", banque }), 700);
/** `adresse` : celle de la page où la banque renvoie, avec son code. */
export const terminerAccord = (adresse: string) =>
  commande<Connexion>("banques_terminer", { adresse }, () => {
    const c = { ...exemple.connexions[0], id: `session-${exemple.connexions.length}`, banque: adresse || "Néo Exemple", jours: 180, comptes: 1 };
    exemple = { ...exemple, connexions: [...exemple.connexions, c] };
    return c;
  });
export const retirerBanque = (id: string) =>
  commande<void>("banques_retirer", { id }, () => {
    exemple = { ...exemple, connexions: exemple.connexions.filter((c) => c.id !== id) };
  });
export const mettreAJour = () => commande<Probleme[]>("mettre_a_jour", {}, () => [], 1600);

export async function lireReleve(f: File): Promise<Releve> {
  const url = await new Promise<string>((ok, non) => {
    const l = new FileReader();
    l.onload = () => ok(l.result as string);
    l.onerror = () => non(new Error("Ce fichier n'a pas pu être lu."));
    l.readAsDataURL(f);
  });
  return { nom: f.name, contenu: url.slice(url.indexOf(",") + 1) };
}
export const apercu = (r: Releve, correspondance: Correspondance | null) => commande<Apercu>("fichier_apercu", { ...r, correspondance }, () => APERCU_EXEMPLE);
export const importer = (r: Releve, correspondance: Correspondance | null, cible: Cible) =>
  commande<BilanFichier>("fichier_importer", { ...r, correspondance, cible }, () => ({ ajoutees: 214, deja_la: 12, illisibles: 0 }), 900);

const APERCU_EXEMPLE: Apercu = {
  format: "csv",
  banque: "Néo Exemple",
  colonnes: ["Date", "Libellé", "Débit", "Crédit"],
  lignes: [
    ["21/12/2026", "BOULANGERIE DU PORT", "4,20", ""],
    ["20/12/2026", "VIR SEPA ACME INDUSTRIES", "", "2 195,16"],
  ],
  correspondance: { date: 0, libelle: [1], montant: null, debit: 2, credit: 3, date_operation: null },
  operations: [
    { date: "2026-12-21", libelle: "BOULANGERIE DU PORT", montant: -4.2 },
    { date: "2026-12-20", libelle: "VIR SEPA ACME INDUSTRIES", montant: 2195.16 },
    { date: "2026-12-19", libelle: "LIBRAIRIE DES QUAIS", montant: -23.5 },
    { date: "2026-12-18", libelle: "EAU DU CANAL", montant: -31.08 },
  ],
  nb: 226,
  illisibles: 0,
  du: "2026-09-23",
  au: "2026-12-21",
  compte: null,
  type_compte: null,
  solde: null,
  solde_au: null,
};

// ---------- comptes tenus à la main ----------

export interface CompteManuel {
  /** Vide : un nouveau compte. */
  id: string;
  nom: string;
  banque: string;
  type_compte: string;
  solde: number;
  solde_au: string;
}
export const enregistrerCompte = (compte: CompteManuel) => commande<void>("compte_enregistrer", { compte }, () => {});
export const retirerCompte = (id: string) => commande<void>("compte_retirer", { id }, () => {});
export const renommerCompte = (id: string, nom: string) => commande<void>("compte_renommer", { id, nom }, () => {});

export const TYPES: { id: string; nom: string }[] = [
  { id: "CHECKING", nom: "Compte courant" },
  { id: "SAVINGS", nom: "Épargne" },
  { id: "MARKET", nom: "Placements" },
  { id: "CARD", nom: "Carte" },
  { id: "LOAN", nom: "Crédit à rembourser" },
];
/** Ce que chaque compte ajoute à « Tu as » : une carte est déjà comptée par le compte qu'elle débite. */
export const avoir = (c: Compte) => (c.type_compte === "CARD" ? 0 : c.type_compte === "LOAN" ? -Math.abs(c.solde ?? 0) : (c.solde ?? 0));

// ---------- mise à jour ----------

export interface MiseAJour {
  /** Au moins une banque est reliée. */
  possible: boolean;
  enCours: boolean;
  /** Ce que la dernière mise à jour a donné. */
  message: string | null;
  problemes: Probleme[];
  banques: EtatBanques | null;
  lancer: () => Promise<void>;
  relire: () => Promise<void>;
}

/** « Mettre à jour » : interroge les banques reliées, puis relit les comptes. */
export function useMiseAJour(recharger: () => Promise<Payload | null>): MiseAJour {
  const ex = useExemple();
  const [banques, setBanques] = useState<EtatBanques | null>(null);
  const [enCours, setEnCours] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [problemes, setProblemes] = useState<Probleme[]>([]);

  const relire = useCallback(async () => {
    try {
      setBanques(await etatBanques());
    } catch {
      setBanques(null); // dossier illisible : l'écran Comptes le dira par `charger`
    }
  }, []);
  useEffect(() => {
    void relire();
    setMessage(null);
    setProblemes([]);
  }, [relire, ex]);

  const lancer = useCallback(async () => {
    setEnCours(true);
    setMessage(null);
    setProblemes([]);
    try {
      const ratees = await mettreAJour();
      const p = await recharger();
      setProblemes(ratees);
      if (!ratees.length) setMessage(p?.nouvelles ? `${p.nouvelles} ${p.nouvelles > 1 ? "nouvelles opérations" : "nouvelle opération"}` : "Rien de nouveau");
    } catch (e) {
      setProblemes([{ banque: "", expire: false, incomplet: false, message: messageErreur(e) }]);
    }
    await relire();
    setEnCours(false);
  }, [recharger, relire]);

  return { possible: (banques?.connexions.length ?? 0) > 0, enCours, message, problemes, banques, lancer, relire };
}

/** Prévient quand la page de retour rouvre l'app avec le code de la banque. */
export function surRetour(f: (adresse: string) => void): () => void {
  if (!dansTauri) return () => {};
  let fin: (() => void) | undefined;
  let annule = false;
  void import("@tauri-apps/api/event").then(({ listen }) => listen<string>("retour-banque", (e) => f(e.payload)).then((g) => (annule ? g() : (fin = g))));
  return () => {
    annule = true;
    fin?.();
  };
}
