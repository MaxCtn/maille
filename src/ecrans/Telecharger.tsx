// Télécharger Maille depuis la démo web : le bon fichier pour cet ordinateur, et ce que le système va dire au premier
// lancement. C'est là que les gens calent : l'app n'est pas signée par Apple ni par Microsoft.
import { type ReactNode, useState } from "react";
import { Copier } from "../components/Copier";
import { Feuille } from "../components/Feuille";
import { DEPOT } from "../lib/banques";
import { Pas } from "./RelierBanque";

const FICHIERS = `${DEPOT}/releases/latest/download/`;
const DEMO = "https://maxctn.github.io/maille/";

type Systeme = "mac" | "windows" | "linux";
const SYSTEMES: Record<Systeme, { nom: string; fichier: string; pour: string; pas: [string, ReactNode][] }> = {
  mac: {
    nom: "Mac",
    fichier: "Maille-mac.dmg",
    pour: "macOS 13.3 ou plus récent",
    pas: [
      ["Glisse Maille dans Applications", null],
      ["Ouvre Maille, et ferme le message d'alerte", null],
      ["Réglages Système, Confidentialité et sécurité", "Tout en bas : « Ouvrir quand même »"],
    ],
  },
  windows: {
    nom: "Windows",
    fichier: "Maille-windows.exe",
    pour: "Windows 10 ou 11",
    pas: [
      ["Ouvre le fichier", "Windows t'arrête : « Informations complémentaires », puis « Exécuter quand même »"],
      ["Suis l'installation, puis ouvre Maille", null],
    ],
  },
  linux: {
    nom: "Linux",
    fichier: "Maille-linux.AppImage",
    pour: "la plupart des distributions récentes",
    pas: [
      [
        "Rends le fichier exécutable, puis ouvre-le",
        <span key="c" className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <code className="font-mono text-[13px]">chmod +x Maille-linux.AppImage</code>
          <Copier texte="chmod +x Maille-linux.AppImage" nom="la commande" />
        </span>,
      ],
      [
        "Sur Debian ou Ubuntu, prends plutôt le paquet",
        <a key="d" href={`${FICHIERS}Maille-linux.deb`} className="lien text-ink">
          Télécharger Maille-linux.deb
        </a>,
      ],
    ],
  },
};

/** L'ordinateur de la personne, ou null sur un téléphone. */
function systeme(): Systeme | null {
  const ua = navigator.userAgent;
  if (/Android|iPhone|iPad|Mobile/.test(ua) || (/Mac/.test(ua) && navigator.maxTouchPoints > 1)) return null;
  return /Windows/.test(ua) ? "windows" : /Linux|X11/.test(ua) ? "linux" : "mac";
}

export function Telecharger({ fermer }: { fermer: () => void }) {
  const [ici] = useState(systeme);
  const [choix, setChoix] = useState<Systeme>(ici ?? "mac");
  if (!ici) {
    return (
      <Feuille titre="Maille s'installe sur un ordinateur" fermer={fermer}>
        <p className="leading-relaxed text-muted">Ouvre cette adresse sur ton Mac ou ton PC :</p>
        <p className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2">
          <span className="font-semibold break-all">{DEMO.replace("https://", "")}</span>
          <Copier texte={DEMO} nom="l'adresse" />
        </p>
      </Feuille>
    );
  }
  const s = SYSTEMES[choix];
  return (
    <Feuille titre="Télécharger Maille" fermer={fermer}>
      <div className="seg" role="group" aria-label="Ton ordinateur">
        {(Object.keys(SYSTEMES) as Systeme[]).map((id) => (
          <button key={id} aria-pressed={choix === id} onClick={() => setChoix(id)} className="seg-btn">
            {SYSTEMES[id].nom}
          </button>
        ))}
      </div>
      <div className="mt-6 flex flex-wrap items-center gap-x-4 gap-y-2">
        <a href={FICHIERS + s.fichier} className="bouton">
          Télécharger pour {s.nom}
        </a>
        <span className="text-[14.5px] text-muted">{s.pour}</span>
      </div>
      <h3 className="mt-8 mb-4 text-[17px] font-semibold">Au premier lancement</h3>
      <ol className="flex flex-col gap-4">
        {s.pas.map(([titre, suite], i) => (
          <Pas key={titre} n={i + 1} titre={titre}>
            {suite && <div className="-mt-2.5 text-muted">{suite}</div>}
          </Pas>
        ))}
      </ol>
      <p className="mt-7 text-[14.5px] leading-relaxed text-muted">
        {choix === "linux" ? "" : `${choix === "mac" ? "Apple" : "Microsoft"} ne connaît pas encore Maille : c'est à faire une seule fois. `}
        <a href={`${DEPOT}#vérifier-le-fichier`} target="_blank" rel="noopener noreferrer" className="lien text-ink">
          Vérifier le fichier
        </a>
      </p>
    </Feuille>
  );
}
