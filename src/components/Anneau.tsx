// Un tout en parts de couleur, son montant au milieu. Le détail est toujours écrit à côté : l'anneau le montre, il ne
// le remplace pas.
import type { ReactNode } from "react";

interface Props {
  parts: { nom: string; valeur: number; couleur: string }[];
  taille: number;
  /** Part mise en avant, les autres s'effacent. */
  vue: string | null;
  survoler: (nom: string | null) => void;
  dire: string;
  children: ReactNode;
}

// dans un carré de côté 1
const [DEDANS, DEHORS] = [0.355, 0.5];
const JEU = 0.011;
const COIN = 0.034;

/** Une part aux coins ronds : le contour, rentré d'un rayon, est repassé avec un trait rond de la même couleur. */
function trace(a: number, b: number, coin: number) {
  const [r0, r1] = [DEDANS + coin, DEHORS - coin];
  const point = (r: number, x: number) => `${0.5 + r * Math.sin(x)} ${0.5 - r * Math.cos(x)}`;
  const [d0, d1] = [(coin + JEU / 2) / r0, (coin + JEU / 2) / r1];
  const grand = (x: number) => (x > Math.PI ? 1 : 0);
  return `M${point(r1, a + d1)}A${r1} ${r1} 0 ${grand(b - a - 2 * d1)} 1 ${point(r1, b - d1)}L${point(r0, b - d0)}A${r0} ${r0} 0 ${grand(b - a - 2 * d0)} 0 ${point(r0, a + d0)}Z`;
}

export function Anneau({ parts, taille, vue, survoler, dire, children }: Props) {
  const total = parts.reduce((s, p) => s + p.valeur, 0);
  let fin = 0;
  return (
    <div className="relative aspect-square max-w-full shrink-0" style={{ width: taille }}>
      <svg viewBox="0 0 1 1" width="100%" height="100%" role="img" aria-label={dire} className="block">
        {parts.length === 1 ? (
          <circle cx={0.5} cy={0.5} r={(DEDANS + DEHORS) / 2} fill="none" stroke={parts[0].couleur} strokeWidth={DEHORS - DEDANS} />
        ) : (
          parts.map((p) => {
            const debut = fin;
            fin += (p.valeur / total) * 2 * Math.PI;
            const coin = Math.min(COIN, Math.max(((fin - debut) * DEDANS - JEU) / 2.4, 0.002));
            return (
              <path
                key={p.nom}
                d={trace(debut, fin, coin)}
                fill={p.couleur}
                stroke={p.couleur}
                strokeWidth={coin * 2}
                strokeLinejoin="round"
                opacity={vue !== null && vue !== p.nom ? 0.25 : 1}
                style={{ transition: "opacity 140ms ease" }}
                onPointerEnter={() => survoler(p.nom)}
                onPointerLeave={() => survoler(null)}
              />
            );
          })
        )}
      </svg>
      <div className="pointer-events-none absolute inset-0 grid place-items-center text-center">{children}</div>
    </div>
  );
}
