// Assistant : état partagé hors des composants (une réponse continue de s'écrire si on change d'écran), commandes
// Tauri, et en mode exemple une simulation sans réseau ni vraies données. Aussi : le Claude de la personne, à qui Maille
// peut s'ajouter (serveur MCP local).
import { useSyncExternalStore } from "react";
import { matelas, moyennes } from "./conseils";
import { appeler, charger, dansTauri, enExemple, fichierExemple, messageErreur, pause } from "./donnees";
import { eurosRonds } from "./format";

export interface Source {
  titre: string;
  url: string;
}
export type Element = { type: "texte"; texte: string } | { type: "etape"; libelle: string } | { type: "sources"; sources: Source[] };
export interface VueMessage {
  role: "moi" | "conseiller";
  elements: Element[];
  /** Coût de la réponse, en dollars. */
  cout: number | null;
}
export interface VueFil {
  messages: VueMessage[];
  cout: number;
}
/** D'où vient l'accès à Claude. */
export type Origine = "variable" | "trousseau" | "ant";
export interface EtatConseiller {
  acces: Origine | null;
  /** La CLI `ant` d'Anthropic est installée. */
  ant: boolean;
  fil: VueFil;
  /** Conversation illisible. */
  erreur: string | null;
  memoire: string;
  /** La mémoire que Claude propose à la place : rien n'est gardé sans l'accord de la personne. */
  proposition: string | null;
  /** Jour (AAAA-MM-JJ) du dernier export Trade Republic. */
  portefeuille: string | null;
  occupe: boolean;
}
type Evenement = { type: "reflexion" } | { type: "texte"; delta: string } | { type: "etape"; libelle: string };
interface ErreurVue {
  genre: string;
  message: string;
}

export interface Store {
  etat: EtatConseiller | null;
  /** L'état n'a pas pu être lu. */
  erreurEtat: string | null;
  /** Réponse en train de s'écrire. */
  enCours: { id: number; question: string; elements: Element[] } | null;
  /** Dernière question qui n'a pas abouti (elle n'est pas enregistrée). */
  echec: { question: string; genre: string; message: string } | null;
  brouillon: string;
  /** Sur une fenêtre étroite, un seul des deux volets. */
  vue: "discussion" | "pistes";
}

let store: Store = { etat: null, erreurEtat: null, enCours: null, echec: null, brouillon: "", vue: "discussion" };
const abonnes = new Set<() => void>();

function maj(f: (s: Store) => Partial<Store>) {
  store = { ...store, ...f(store) };
  abonnes.forEach((a) => a());
}

export function useConseiller(): Store {
  return useSyncExternalStore(
    (a) => {
      abonnes.add(a);
      return () => abonnes.delete(a);
    },
    () => store,
  );
}

export const setBrouillon = (brouillon: string) => maj(() => ({ brouillon }));
export const setVue = (vue: Store["vue"]) => maj(() => ({ vue }));
export const oublierEchec = () => maj(() => ({ echec: null }));

/** Ajoute un morceau de réponse à ce qui s'affiche. */
function appliquer(elements: Element[], e: Evenement): Element[] {
  if (e.type === "etape") return [...elements, { type: "etape", libelle: e.libelle }];
  if (e.type !== "texte") return elements;
  const dernier = elements[elements.length - 1];
  if (dernier?.type === "texte") return [...elements.slice(0, -1), { type: "texte", texte: dernier.texte + e.delta }];
  return [...elements, { type: "texte", texte: e.delta }];
}

function recevoir(id: number, e: Evenement) {
  maj((s) => (s.enCours?.id === id ? { enCours: { ...s.enCours, elements: appliquer(s.enCours.elements, e) } } : {}));
}

// Les morceaux de réponse arrivent par un événement Tauri, écouté une fois pour toute la vie de l'app.
const ecoute: Promise<unknown> = dansTauri
  ? import("@tauri-apps/api/event").then(({ listen }) =>
      listen<{ id: number; evenement: Evenement }>("conseiller-flux", (m) => recevoir(m.payload.id, m.payload.evenement)),
    )
  : Promise.resolve();

export async function rafraichir(): Promise<EtatConseiller | null> {
  try {
    const etat = enExemple() ? await simulation.etat() : await appeler<EtatConseiller>("conseiller_etat");
    maj(() => ({ etat, erreurEtat: null }));
    return etat;
  } catch (e) {
    maj(() => ({ erreurEtat: messageErreur(e) }));
    return null;
  }
}

export async function demander(texte: string) {
  const question = texte.trim();
  if (!question || store.enCours) return;
  const id = Date.now();
  maj(() => ({ enCours: { id, question, elements: [] }, echec: null, brouillon: "" }));
  try {
    await ecoute;
    const fil = enExemple()
      ? await simulation.demander(question, (e) => recevoir(id, e))
      : await appeler<VueFil>("conseiller_demander", { id, question });
    maj((s) => ({ enCours: null, etat: s.etat && { ...s.etat, fil } }));
    void rafraichir(); // la mémoire a pu changer
  } catch (e) {
    const err: ErreurVue =
      typeof e === "object" && e !== null && "genre" in e ? (e as ErreurVue) : { genre: "interne", message: messageErreur(e) };
    if (err.genre === "arret" || err.genre === "acces") {
      // rien n'est enregistré : la question revient dans le champ, à reformuler ou à renvoyer une fois l'accès réglé
      maj((s) => ({
        enCours: null,
        brouillon: s.brouillon || question,
        etat: err.genre === "acces" && s.etat ? { ...s.etat, acces: null } : s.etat,
      }));
      return;
    }
    maj(() => ({ enCours: null, echec: { question, ...err } }));
  }
}

export async function arreter() {
  if (enExemple()) simulation.arreter();
  else await appeler<void>("conseiller_arreter");
}

/** Range la conversation dans les archives et en commence une nouvelle (la mémoire reste). */
export async function nouvelle() {
  if (enExemple()) simulation.nouvelle();
  else await appeler<void>("conseiller_nouvelle");
  maj(() => ({ echec: null }));
  await rafraichir();
}

export async function enregistrerCle(cle: string) {
  if (enExemple()) simulation.acces = "trousseau";
  else await appeler<void>("conseiller_enregistrer_cle", { cle });
  maj(() => ({ echec: null }));
  await rafraichir();
}

export async function oublierCle() {
  if (enExemple()) simulation.acces = null;
  else await appeler<void>("conseiller_oublier_cle");
  await rafraichir();
}

/** Garde, ou non, la mémoire proposée. `texte` : celle qui est à l'écran, au cas où Claude en aurait proposé une autre depuis. */
export async function trancherMemoire(texte: string, garder: boolean) {
  try {
    if (enExemple()) simulation.trancherMemoire(garder);
    else await appeler<void>("conseiller_trancher_memoire", { texte, garder });
  } finally {
    await rafraichir();
  }
}

/** Ouvre la mémoire (éditeur de texte) ou le dossier des exports Trade Republic. */
export async function ouvrir(quoi: "memoire" | "portefeuille") {
  if (!enExemple()) await appeler<void>("conseiller_ouvrir", { quoi });
}

/** Le texte exact que Claude reçoit quand il consulte le budget. */
export async function envoi(): Promise<string> {
  const v = enExemple() ? await (await fichierExemple("envoi.json")).json() : await appeler<unknown>("conseiller_envoi");
  return JSON.stringify(v, null, 2);
}

// ---------- le Claude de la personne ----------

export interface ClaudeLocal {
  /** L'app Claude est installée. */
  desktop: boolean;
  /** Claude Code est installé. */
  code: boolean;
  /** Commande qui ajoute Maille à Claude Code ; vide s'il y a un `probleme`. */
  commande: string;
  /** Ce qui empêche de brancher Claude pour l'instant, et comment y remédier. */
  probleme: string | null;
}
export const claudeLocal = async (): Promise<ClaudeLocal> =>
  enExemple()
    ? { desktop: true, code: true, commande: "claude mcp add --scope user maille -- '/Applications/Maille.app/Contents/MacOS/maille' --mcp", probleme: null }
    : appeler<ClaudeLocal>("claude_etat");
/** Prépare l'extension et l'ouvre dans Claude, qui demande lui-même s'il faut l'installer. */
export async function ajouterAClaude(): Promise<void> {
  if (enExemple()) await pause(700);
  else await appeler<string>("claude_extension");
}

// ---------- mode exemple : simulation ----------

/** Une réponse écrite d'avance, avec les chiffres de l'exemple. */
async function reponseExemple(): Promise<string> {
  const p = await charger();
  const { depenses, entrees } = moyennes(p);
  const epargne = matelas(p)?.epargne ?? 0;
  const vise = depenses * 3;
  const manque = Math.max(vise - epargne, 0);
  const parMois = Math.max(Math.floor((entrees - depenses) / 50) * 50, 50);
  return `*Réponse d'exemple, écrite d'avance : Claude n'a pas été appelé.*

## En bref
Il te reste en moyenne **${eurosRonds(entrees - depenses)} par mois**. Mets **${eurosRonds(parMois)}** de côté le jour de la paie, avant de commencer à dépenser.

## Le calcul
| | Montant |
|---|---:|
| Tu gagnes, par mois | ${eurosRonds(entrees)} |
| Tu dépenses, par mois | ${eurosRonds(depenses)} |
| Trois mois de dépenses | ${eurosRonds(vise)} |
| Déjà sur tes livrets | ${eurosRonds(epargne)} |
| **Il manque** | **${eurosRonds(manque)}** |

## Ensuite
1. ${manque > 0 ? `À ce rythme, tes trois mois d'avance sont complets dans ${Math.ceil(manque / parMois)} mois.` : "Tes trois mois d'avance sont déjà là."}
2. Pour la suite, un repère : un placement peut baisser, il se garde des années, pas des mois.

Quel placement, et quand : c'est à toi de décider.`;
}

const simulation = {
  acces: null as Origine | null,
  fil: { messages: [], cout: 0 } as VueFil,
  arret: false,
  memoire: "",
  proposition: null as string | null,

  async etat(): Promise<EtatConseiller> {
    await pause(150);
    return {
      acces: this.acces,
      ant: false,
      fil: this.fil,
      erreur: null,
      memoire: this.memoire,
      proposition: this.proposition,
      portefeuille: null,
      occupe: false,
    };
  },

  async demander(question: string, emettre: (e: Evenement) => void): Promise<VueFil> {
    this.arret = false;
    if (!this.acces) throw { genre: "acces", message: "L'assistant n'a pas encore accès à Claude." };
    const etapes = ["Budget consulté"];
    const reponse = await reponseExemple();
    emettre({ type: "reflexion" });
    for (const libelle of etapes) {
      await pause(700);
      if (this.arret) throw { genre: "arret", message: "Arrêté." };
      emettre({ type: "etape", libelle });
    }
    for (const mot of reponse.split(/(?<= )/)) {
      await pause(18);
      if (this.arret) throw { genre: "arret", message: "Arrêté." };
      emettre({ type: "texte", delta: mot });
    }
    this.fil = {
      messages: [
        ...this.fil.messages,
        { role: "moi", elements: [{ type: "texte", texte: question }], cout: null },
        {
          role: "conseiller",
          elements: [
            ...etapes.map((libelle): Element => ({ type: "etape", libelle })),
            { type: "texte", texte: reponse },
          ],
          cout: null,
        },
      ],
      cout: 0,
    };
    if (!this.memoire) this.proposition = "- Objectif : trois mois de dépenses de côté";
    return this.fil;
  },

  trancherMemoire(garder: boolean) {
    if (garder) this.memoire = this.proposition ?? "";
    this.proposition = null;
  },

  arreter() {
    this.arret = true;
  },

  nouvelle() {
    this.fil = { messages: [], cout: 0 };
  },
};
