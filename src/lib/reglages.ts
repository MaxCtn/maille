// Réglages : dossier des données, export, effacement, version. Hors de l'app (démo web), seul l'export existe.
import type { Payload } from "../types";
import { appeler, dansTauri } from "./donnees";

export interface Infos {
  dossier: string;
  version: string;
}
export const infos = async (): Promise<Infos> => (dansTauri ? appeler<Infos>("infos") : { dossier: "", version: __VERSION__ });
export const ouvrirDossier = () => appeler<void>("dossier_ouvrir");
export const toutEffacer = () => appeler<void>("tout_effacer");
export const verifierVersion = () => appeler<{ derniere: string; nouvelle: boolean; url: string }>("version_verifier");

/** Une cellule de CSV ; un texte qui commence comme une formule est neutralisé pour les tableurs. */
function cellule(v: string) {
  const s = /^[=+\-@\t\r]/.test(v) && !/^-?\d+(,\d+)?$/.test(v) ? `'${v}` : v;
  return /[;"\n\r]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s;
}

/** Toutes les opérations dans un CSV lisible par un tableur. Renvoie ce qu'il faut dire à la personne. */
export async function emporter(p: Payload): Promise<string> {
  const noms = new Map(p.comptes.map((c) => [c.id, [c.banque, c.nom].filter(Boolean).join(" ")]));
  const lignes = p.operations
    .filter((o) => !o.doublon)
    .map((o) => [o.depense, o.marchand, o.libelle, String(o.montant).replace(".", ","), o.categorie, noms.get(o.compte) ?? ""].map(cellule).join(";"));
  const texte = `\ufeffdate;nom;libelle;montant;categorie;compte\r\n${lignes.join("\r\n")}\r\n`;
  const nom = `maille-operations-${p.aujourd_hui}.csv`;
  if (dansTauri) return `Enregistré dans ${await appeler<string>("exporter", { nom, texte })}.`;
  const url = URL.createObjectURL(new Blob([texte], { type: "text/csv" }));
  const a = Object.assign(document.createElement("a"), { href: url, download: nom });
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 5000);
  return `${nom} est dans tes téléchargements.`;
}
