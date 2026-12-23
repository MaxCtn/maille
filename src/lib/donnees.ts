// Seul point d'accès aux données. Dans l'app : commandes Tauri (cœur Rust). En mode exemple (toujours dans un
// navigateur, et dans l'app quand on clique « Voir un exemple ») : des données inventées, sans rien écrire.
import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import type { Payload } from "../types";

export const dansTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function appeler<T>(commande: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(commande, args);
}

export const messageErreur = (e: unknown) =>
  e instanceof Error ? e.message : typeof e === "object" && e !== null && "message" in e ? String(e.message) : String(e);

// ---------- mode exemple ----------

let exemple = !dansTauri;
const abonnesExemple = new Set<() => void>();
export const enExemple = () => exemple;
export function changerExemple(oui: boolean) {
  exemple = oui || !dansTauri;
  abonnesExemple.forEach((f) => f());
}
export function useExemple() {
  return useSyncExternalStore(
    (f) => {
      abonnesExemple.add(f);
      return () => abonnesExemple.delete(f);
    },
    () => exemple,
  );
}
/** Fichier d'exemple servi avec l'app (chemin relatif : la démo web vit dans un sous-dossier). */
export const fichierExemple = (nom: string) => fetch(`${import.meta.env.BASE_URL}exemple/${nom}`);
export const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));

// ---------- comptes et opérations ----------

export async function charger(): Promise<Payload> {
  if (!exemple) return appeler<Payload>("charger");
  // démo web : ?vide montre l'app au premier lancement
  try {
    const r = await fichierExemple(new URLSearchParams(location.search).has("vide") ? "vide.json" : "payload.json");
    if (r.ok) return await r.json();
  } catch {
    // réseau coupé, ou réponse illisible : même message
  }
  throw new Error("Les données d'exemple ne se chargent pas. Vérifie ta connexion, puis réessaie.");
}

/** Ajoute la règle « motif -> catégorie » dans regles.csv et renvoie tout recalculé. */
export async function classer(p: Payload, motif: string, categorie: string): Promise<Payload> {
  if (!exemple) return appeler<Payload>("classer", { motif, categorie });
  await pause(120);
  return {
    ...p,
    operations: p.operations.map((o) => (o.marchand === motif ? { ...o, categorie } : o)),
    a_classer: p.a_classer.filter((m) => m.marchand !== motif),
  };
}

// ---------- abonnements ----------

let abonnementsExemple: string | null = null;

/** Contenu d'abonnements.csv, ou null s'il n'existe pas encore. */
export async function chargerAbonnements(): Promise<string | null> {
  if (!exemple) return appeler<string | null>("abonnements");
  if (abonnementsExemple === null) {
    const r = await fichierExemple("abonnements.csv");
    abonnementsExemple = r.ok ? await r.text() : "";
  }
  return abonnementsExemple;
}

/** Réécrit abonnements.csv avec le texte donné. */
export async function enregistrerAbonnements(texte: string): Promise<void> {
  if (!exemple) return appeler<void>("enregistrer_abonnements", { texte });
  abonnementsExemple = texte;
}

// ---------- état de l'app ----------

export type Etat =
  | { statut: "chargement" }
  | { statut: "erreur"; message: string }
  | { statut: "pret"; payload: Payload };

/** Charge au démarrage, quand le mode exemple change, et quand un nouvel export arrive dans le dossier. */
export function useDonnees() {
  const [etat, setEtat] = useState<Etat>({ statut: "chargement" });
  const ex = useExemple();

  const recharger = useCallback(async () => {
    try {
      const payload = await charger();
      setEtat({ statut: "pret", payload });
      return payload;
    } catch (e) {
      setEtat({ statut: "erreur", message: messageErreur(e) });
      return null;
    }
  }, []);

  useEffect(() => {
    void recharger();
  }, [recharger, ex]);

  useEffect(() => {
    if (!dansTauri) return;
    let fin: (() => void) | undefined;
    let annule = false;
    void import("@tauri-apps/api/event").then(({ listen }) =>
      listen("donnees-mises-a-jour", () => void recharger()).then((f) => (annule ? f() : (fin = f))),
    );
    return () => {
      annule = true;
      fin?.();
    };
  }, [recharger]);

  const remplacer = useCallback((payload: Payload) => setEtat({ statut: "pret", payload }), []);
  return { etat, recharger, remplacer };
}
