// Des barres verticales : une par jour ou par mois, avec la moyenne en pointillé. Survol ou clavier : le détail.
// Un seul arrêt de tabulation, puis les flèches d'une barre à l'autre ; Entrée ouvre.
import { type KeyboardEvent, type ReactNode, useRef, useState } from "react";
import { eurosRonds } from "../lib/format";
import { aLaSouris, Bulle } from "./Bulle";

export interface Barre {
  cle: string;
  /** Du bas vers le haut. */
  parts: { valeur: number; couleur: string }[];
  /** Sous la barre. */
  libelle?: string;
  /** Mise en avant : son libellé est à l'encre. */
  forte?: boolean;
  /** Son montant est écrit au-dessus. */
  chiffree?: boolean;
  /** Pas encore arrivé, ou mal connu : un simple contour. */
  creuse?: boolean;
  /** Lu par un lecteur d'écran. */
  dire: string;
  /** C'est elle qui est affichée ailleurs dans l'écran. */
  choisie?: boolean;
}

interface Props {
  nom: string;
  barres: Barre[];
  hauteur: number;
  moyenne?: number;
  /** Largeur d'une barre, au plus. */
  large?: number;
  className?: string;
  bulle: (cle: string) => ReactNode;
  choisir?: (cle: string) => void;
}

const total = (b: Barre) => b.parts.reduce((s, x) => s + x.valeur, 0);

/** Légende du trait pointillé, à poser dans le titre de la carte : écrite dans le graphique, elle couvrirait une barre. */
export const Moyenne = ({ valeur }: { valeur: number }) => (
  <span className="flex items-center gap-2">
    <span aria-hidden className="w-5 border-t-[1.5px] border-dashed border-muted" />
    {eurosRonds(valeur)} en moyenne
  </span>
);

export function Barres({ nom, barres, hauteur, moyenne = 0, large = 16, className = "relative", bulle, choisir }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const [vue, setVue] = useState<number | null>(null);
  const [arret, setArret] = useState(() => Math.max(barres.findLastIndex((b) => !b.creuse && total(b) > 0), 0));
  const max = Math.max(moyenne * 1.15, ...barres.map(total), 1);
  const y = (v: number) => (v / max) * hauteur;
  const ici = Math.min(arret, barres.length - 1);

  function touche(e: KeyboardEvent) {
    const i = { ArrowLeft: ici - 1, ArrowRight: ici + 1, Home: 0, End: barres.length - 1 }[e.key];
    if (i === undefined) return;
    e.preventDefault();
    e.stopPropagation(); // ailleurs dans l'écran, ← et → changent de mois
    const cible = ref.current?.querySelectorAll<HTMLElement>("[data-barre]")[Math.min(Math.max(i, 0), barres.length - 1)];
    cible?.focus();
  }

  const colonne = ref.current?.querySelectorAll<HTMLElement>("[data-barre]")[vue ?? 0];
  return (
    <div ref={ref} role="group" aria-label={nom} className={`pt-6 ${className}`} onKeyDown={touche} onPointerLeave={aLaSouris(() => setVue(null))}>
      {moyenne > 0 && (
        <div aria-hidden className="pointer-events-none absolute inset-x-0 z-10 border-t-[1.5px] border-dashed border-muted/70" style={{ top: 24 + hauteur - y(moyenne) }} />
      )}
      <div className="flex">
        {barres.map((b, i) => {
          const t = total(b);
          const Balise = choisir && t > 0 ? "button" : "div";
          return (
            <Balise
              key={b.cle}
              data-barre
              {...(Balise === "button" ? { type: "button" as const, onClick: () => choisir!(b.cle), "aria-pressed": b.choisie } : { role: "img" })}
              tabIndex={i === ici ? 0 : -1}
              aria-label={b.dire}
              onPointerEnter={() => setVue(i)}
              onPointerDown={() => setVue(i)}
              onFocus={(e) => {
                setArret(i);
                if (e.currentTarget.matches(":focus-visible")) setVue(i);
              }}
              onBlur={() => setVue(null)}
              className="relative flex min-w-0 flex-1 flex-col items-center -outline-offset-1!"
            >
              <span className="flex w-full justify-center" style={{ height: hauteur, opacity: vue !== null && vue !== i ? 0.45 : 1, transition: "opacity 120ms ease" }}>
                <span className={`mt-auto flex w-[62%] flex-col-reverse gap-[2px] ${t > 0 && !b.creuse ? "pousse" : ""}`} style={{ maxWidth: large, height: t > 0 ? Math.max(y(t), 4) : b.creuse ? Math.max(y(moyenne), 6) : 4, "--i": i * 14 } as React.CSSProperties}>
                  {t <= 0 || b.creuse ? (
                    <span className="block h-full rounded-[5px]" style={b.creuse ? { border: "1.5px dashed var(--barre)" } : { background: "var(--piste)" }} />
                  ) : (
                    b.parts
                      .filter((x) => x.valeur > 0)
                      .map((x, k, l) => (
                        <span key={k} className="block" style={{ background: x.couleur, flex: `${x.valeur} 1 0`, minHeight: 2, borderRadius: `${k === l.length - 1 ? 5 : 2}px ${k === l.length - 1 ? 5 : 2}px ${k === 0 ? 5 : 2}px ${k === 0 ? 5 : 2}px` }} />
                      ))
                  )}
                </span>
              </span>
              {b.chiffree && t > 0 && (
                <span aria-hidden className="pointer-events-none absolute left-1/2 z-10 -translate-x-1/2 rounded-md bg-carte px-1 text-[13px] font-bold whitespace-nowrap" style={{ top: hauteur - y(t) - 21 }}>
                  {eurosRonds(t)}
                </span>
              )}
              <span aria-hidden className={`mt-2 h-[18px] text-[12.5px] leading-[18px] whitespace-nowrap ${b.forte ? "font-bold text-ink" : vue === i ? "font-semibold text-ink" : "text-muted"}`}>
                {b.libelle}
              </span>
            </Balise>
          );
        })}
      </div>
      {vue !== null && barres[vue] && colonne && (
        <Bulle x={colonne.offsetLeft + colonne.offsetWidth / 2} y={24 + hauteur / 2} largeur={ref.current!.offsetWidth} fermer={() => setVue(null)}>
          {bulle(barres[vue].cle)}
        </Bulle>
      )}
    </div>
  );
}
