// Ce que le compte courant devrait contenir jour après jour, sur 45 jours. Il ne bouge qu'aux échéances, donc il monte
// et descend en marches. Le point framboise est le jour le plus bas : c'est lui, le chiffre « Il te reste ».
import { useId, useState } from "react";
import type { JourProjete } from "../lib/calculs";
import { CARTE_SANS_DETAIL } from "../lib/categories";
import { dateCourte, dateLongue, euros, eurosRonds, titre } from "../lib/format";
import { useTaille } from "../lib/useTaille";
import type { Echeance } from "../types";
import { aLaSouris, Bulle, LigneBulle, TitreBulle } from "./Bulle";

const M = { haut: 30, bas: 34 };

/** « Paie », « Carte », ou le nom du commerçant. */
export const nomEcheance = (e: Echeance) => (e.categorie === "Salaire" ? "Paie" : e.categorie === CARTE_SANS_DETAIL ? "Carte" : titre(e.libelle));

export function Courbe({ jours, hauteur }: { jours: JourProjete[]; hauteur: number }) {
  const [ref, { largeur }] = useTaille<HTMLDivElement>();
  const [survol, setSurvol] = useState<number | null>(null);
  const degrade = useId();
  const n = jours.length;
  const soldes = jours.map((j) => j.solde);
  const bas = Math.min(...soldes);
  const haut = Math.max(...soldes);
  const iBas = soldes.indexOf(bas);
  const x = (i: number) => 24 + (i / Math.max(n - 1, 1)) * (largeur - 24);
  const y = (v: number) => M.haut + (1 - (v - bas) / (haut - bas || 1)) * (hauteur - M.haut - M.bas);

  // des marches aux coins ronds, prolongées jusqu'aux bords de la carte
  let ligne = `M0 ${y(soldes[0] ?? 0)}`;
  for (let i = 1; i < n; i++) {
    const [ya, yb] = [y(soldes[i - 1]), y(soldes[i])];
    if (ya === yb) continue;
    const r = Math.min(7, Math.abs(yb - ya) / 2);
    const s = Math.sign(yb - ya);
    ligne += `H${x(i) - r}Q${x(i)} ${ya} ${x(i)} ${ya + s * r}V${yb - s * r}Q${x(i)} ${yb} ${x(i) + r} ${yb}`;
  }
  ligne += `H${largeur}`;
  const paies = jours.flatMap((j, i) => (j.echeances.some((e) => e.categorie === "Salaire") ? [{ i, date: j.date }] : []));

  function bouger(e: React.PointerEvent<SVGSVGElement>) {
    const b = e.currentTarget.getBoundingClientRect();
    setSurvol(Math.min(Math.max(Math.round(((e.clientX - b.left - 24) / (largeur - 24)) * (n - 1)), 0), n - 1));
  }

  return (
    <div ref={ref} className="relative" style={{ height: hauteur }}>
      {largeur > 0 && n > 1 && (
        <svg
          width={largeur}
          height={hauteur}
          className="block rounded-b-[24px]"
          role="img"
          aria-label={`Solde prévu sur 45 jours, au plus bas ${eurosRonds(bas)} le ${dateCourte(jours[iBas].date)}`}
          onPointerDown={bouger}
          onPointerMove={bouger}
          onPointerLeave={aLaSouris(() => setSurvol(null))}
        >
          <defs>
            <linearGradient id={degrade} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="currentColor" stopOpacity="0.2" />
              <stop offset="1" stopColor="currentColor" stopOpacity="0" />
            </linearGradient>
          </defs>
          <path d={`${ligne}V${hauteur}H0Z`} fill={`url(#${degrade})`} />
          <path d={ligne} fill="none" stroke="currentColor" strokeWidth={3} strokeLinejoin="round" />
          {paies.map(({ i, date }) => (
            <text key={i} x={Math.min(x(i) + 8, largeur - 86)} y={y(soldes[i]) - 11} fontSize={12.5} fontWeight={600} fill="currentColor">
              Paie {dateCourte(date)}
            </text>
          ))}
          <circle cx={x(iBas)} cy={y(bas)} r={7.5} fill="var(--framboise)" stroke="var(--ink)" strokeWidth={3} />
          {survol !== null && <circle cx={x(survol)} cy={y(soldes[survol])} r={6} fill="currentColor" stroke="var(--ink)" strokeWidth={3} pointerEvents="none" />}
        </svg>
      )}
      {survol !== null && jours[survol] && (
        <Bulle x={x(survol)} y={y(soldes[survol])} largeur={largeur} fermer={() => setSurvol(null)}>
          <TitreBulle>{dateLongue(jours[survol].date)}</TitreBulle>
          <LigneBulle libelle="Solde prévu" valeur={euros(soldes[survol])} />
          {jours[survol].echeances.map((e, k) => (
            <LigneBulle key={k} libelle={nomEcheance(e)} valeur={`${e.estime ? "≈ " : ""}${e.montant > 0 ? "+" : ""}${euros(e.montant)}`} />
          ))}
        </Bulle>
      )}
    </div>
  );
}
