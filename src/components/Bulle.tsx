// Bulle des graphiques, à l'encre : apparaît sans délai (on survole des données), reste dans le cadre du graphique, et
// s'en va avec Échap ou un appui ailleurs.
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";

interface Props {
  x: number;
  y: number;
  /** Largeur du conteneur, que la bulle ne dépasse pas. */
  largeur: number;
  fermer: () => void;
  children: ReactNode;
}

const ECART = 12;

export function Bulle({ x, y, largeur, fermer, children }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const [{ l, h }, setTaille] = useState({ l: 0, h: 0 });
  useLayoutEffect(() => {
    const { offsetWidth, offsetHeight } = ref.current!;
    setTaille((t) => (t.l === offsetWidth && t.h === offsetHeight ? t : { l: offsetWidth, h: offsetHeight }));
  });
  useEffect(() => {
    const appui = (e: PointerEvent) => {
      if (!ref.current?.parentElement?.contains(e.target as Node)) fermer();
    };
    const touche = (e: KeyboardEvent) => {
      if (e.key === "Escape") fermer();
    };
    window.addEventListener("pointerdown", appui);
    window.addEventListener("keydown", touche);
    return () => {
      window.removeEventListener("pointerdown", appui);
      window.removeEventListener("keydown", touche);
    };
  });

  // à droite du point, sinon à gauche ; sur un téléphone, ni l'un ni l'autre ne tient : au-dessus
  let [gauche, haut] = [x + ECART, y - h / 2];
  if (gauche + l > largeur) gauche = x - ECART - l;
  if (gauche < 0) [gauche, haut] = [Math.max(0, Math.min(x - l / 2, largeur - l)), y - h - 2 * ECART];
  return (
    <div ref={ref} className="bulle pointer-events-none absolute z-20 w-max max-w-72 min-w-44 px-3.5 py-2.5 text-[13.5px]" style={{ left: gauche, top: haut }}>
      {children}
    </div>
  );
}

/** Au doigt, lever le doigt ne doit pas effacer ce qu'on vient de montrer. */
export const aLaSouris = (f: () => void) => (e: React.PointerEvent) => {
  if (e.pointerType === "mouse") f();
};

export function TitreBulle({ children }: { children: ReactNode }) {
  return <div className="text-[14.5px] font-semibold first-letter:uppercase">{children}</div>;
}

export function LigneBulle({ libelle, valeur }: { libelle: string; valeur: string }) {
  return (
    <div className="mt-0.5 flex items-baseline justify-between gap-5">
      <span className="min-w-0 truncate opacity-70">{libelle}</span>
      <span className="font-semibold whitespace-nowrap">{valeur}</span>
    </div>
  );
}
