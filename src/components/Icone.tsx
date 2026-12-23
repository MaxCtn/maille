// Une icône Papicons, pleine, en currentColor. Décorative par défaut (aria-hidden).
import { createElement } from "react";
import { ICONES, type NomIcone } from "./icones";

export function Icone({ nom, taille = 18, className = "" }: { nom: NomIcone; taille?: number; className?: string }) {
  const { v, e } = ICONES[nom];
  return (
    <svg width={taille} height={taille} viewBox={v} fill="currentColor" aria-hidden className={`shrink-0 ${className}`}>
      {e.map(([tag, attrs], i) => createElement(tag, { key: i, ...attrs }))}
    </svg>
  );
}
