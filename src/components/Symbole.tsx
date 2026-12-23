// Le logo : deux mailles à l'envers font un M, la dernière moitié en framboise. Et l'attente, qui le dessine en boucle.
import type { CSSProperties } from "react";

/** Une demi-maille dans un carré de côté 1 ; l'autre moitié est son reflet. */
const DEMI =
  "M.075 .004C.235 .02 .452 .27 .478 .62C.49 .79 .478 .925 .447 .985C.44 1 .425 1.002 .41 .994C.19 .905 .016 .62 .016 .305C.016 .165 .022 .075 .036 .03C.042 .011 .056 .002 .075 .004Z";

interface Props {
  taille?: number;
  encre?: string;
  accent?: string;
  className?: string;
}

export function Symbole({ taille = 36, encre = "var(--ink)", accent = "var(--framboise)", className = "" }: Props) {
  const demi = (i: number, couleur: string) => {
    const reflet = i % 2 === 1;
    const x = i < 2 ? 0 : 46;
    return <path d={DEMI} fill={couleur} data-accent={couleur === accent ? "" : undefined} transform={`translate(${x + (reflet ? 46 : 0)} 66) scale(${reflet ? -46 : 46} -66)`} style={{ "--i": i } as CSSProperties} />;
  };
  return (
    <svg width={taille} height={(taille * 66) / 92} viewBox="0 0 92 66" aria-hidden className={`shrink-0 ${className}`}>
      {demi(0, encre)}
      {demi(1, encre)}
      {demi(2, encre)}
      {demi(3, accent)}
    </svg>
  );
}

/** Le logo qui se dessine en boucle, avec le nom de ce qu'on attend. */
export function Attente({ children, className = "" }: { children?: string; className?: string }) {
  return (
    <div role="status" className={`flex items-center gap-3 ${className}`}>
      <Symbole taille={34} className="attente" />
      {children && <span className="text-[14.5px] text-muted">{children}</span>}
    </div>
  );
}
