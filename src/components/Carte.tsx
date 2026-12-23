// Les pièces communes à tous les écrans : la carte et son titre, la rangée, la jauge, et l'icône quand il n'y a rien.
import type { ReactNode } from "react";
import { eurosRonds } from "../lib/format";
import { Icone } from "./Icone";
import type { NomIcone } from "./icones";
import { Montant } from "./Montant";

export function Carte({ titre, aide, className = "", children }: { titre: string; aide?: ReactNode; className?: string; children: ReactNode }) {
  return (
    <section className={`carte @container flex flex-col ${className}`}>
      <div className="flex min-h-6 items-baseline justify-between gap-4">
        <h2>{titre}</h2>
        {aide && <div className="shrink-0 text-[13.5px] text-muted">{aide}</div>}
      </div>
      {children}
    </section>
  );
}

/** Une icône et une phrase, quand il n'y a rien à montrer. */
export const Rien = ({ icone, children }: { icone: NomIcone; children: ReactNode }) => (
  <div className="grid flex-1 place-content-center justify-items-center gap-3 px-4 py-8 text-center text-muted">
    <span className="rond size-12 bg-creux">
      <Icone nom={icone} taille={22} />
    </span>
    <p className="max-w-[34ch]">{children}</p>
  </div>
);

interface PropsRangee {
  rond: ReactNode;
  nom: string;
  sous?: ReactNode;
  aide?: string;
  /** Toute la rangée se clique. */
  ouvrir?: () => void;
  /** Boutons au bout de la rangée. */
  actions?: ReactNode;
  className?: string;
  children?: ReactNode;
}

export function Rangee({ rond, nom, sous, aide, ouvrir, actions, className = "", children }: PropsRangee) {
  const dedans = (
    <>
      {rond}
      <span className="min-w-0 flex-1 leading-tight">
        <span className="block truncate font-medium" title={aide ? undefined : nom}>
          {nom}
        </span>
        {sous && <span className="text-[13.5px] text-muted">{sous}</span>}
      </span>
      {children !== undefined && <span className="shrink-0 font-bold whitespace-nowrap">{children}</span>}
      {actions}
    </>
  );
  if (ouvrir) {
    return (
      <li className={className}>
        <button onClick={ouvrir} title={aide} className="rangee -mx-2.5 flex w-[calc(100%+20px)] items-center gap-3 px-2.5 py-1.5 text-left">
          {dedans}
        </button>
      </li>
    );
  }
  return (
    <li className={`flex items-center gap-3 py-1.5 ${className}`} title={aide}>
      {dedans}
    </li>
  );
}

const taille = (texte: string) => (texte.length <= 7 ? "text-[min(72px,20cqw)]" : texte.length <= 9 ? "text-[min(58px,16cqw)]" : "text-[min(46px,13cqw)]");

/** Le chiffre de l'écran, dans la carte à l'encre : aussi grand que la carte le permet. */
export const GrosMontant = ({ valeur, className = "" }: { valeur: number; className?: string }) => (
  <Montant valeur={valeur} ronds className={`mt-1 block leading-none font-bold tracking-[-0.05em] ${taille(eurosRonds(valeur))} ${className}`} />
);

/** Un chiffre et deux mots. */
export const Fait = ({ valeur, nom }: { valeur: string; nom: string }) => (
  <div className="rounded-[15px] bg-creux px-3.5 py-2.5">
    <div className="text-[19px] leading-tight font-bold tracking-[-0.02em]">{valeur}</div>
    <div className="text-[13.5px] text-muted">{nom}</div>
  </div>
);

/** La somme en couleur ; le trait vertical, c'est la somme habituelle. */
export function Jauge({ valeur, habituel = 0, max, couleur, retard = 0 }: { valeur: number; habituel?: number; max: number; couleur: string; retard?: number }) {
  return (
    <span aria-hidden className="relative mt-1 block h-[7px] rounded-full bg-piste">
      <span className="pousse-large absolute inset-y-0 left-0 rounded-full" style={{ width: `max(${(valeur / max) * 100}%, 7px)`, background: couleur, "--i": retard } as React.CSSProperties} />
      {habituel > 0 && <span className="absolute -inset-y-[3px] w-[3px] -translate-x-1/2 rounded-full bg-ink ring-2 ring-carte" style={{ left: `${(habituel / max) * 100}%` }} />}
    </span>
  );
}
