import { useLayoutEffect, useRef, useState } from "react";

/** Largeur et hauteur d'un élément, mises à jour au redimensionnement (graphiques SVG). */
export function useTaille<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [taille, setTaille] = useState({ largeur: 0, hauteur: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const obs = new ResizeObserver(([e]) =>
      setTaille({ largeur: Math.round(e.contentRect.width), hauteur: Math.round(e.contentRect.height) }),
    );
    obs.observe(el);
    return () => obs.disconnect();
  }, []);
  return [ref, taille] as const;
}
