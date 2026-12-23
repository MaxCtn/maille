// Feuille : une carte par-dessus l'écran (dialog natif). Se ferme avec Échap, la croix ou un clic à côté.
import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { Icone } from "./Icone";

interface Props {
  titre: string;
  /** Devant le titre : le rond de ce qu'on regarde. */
  avant?: ReactNode;
  fermer: () => void;
  /** Retour à l'étape d'avant, s'il y en a une. */
  retour?: () => void;
  children: ReactNode;
}

export function Feuille({ titre, avant, fermer, retour, children }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [ouvreur] = useState(() => document.activeElement);
  const id = useId();
  useEffect(() => {
    const d = ref.current!;
    if (!d.open) d.showModal();
    return () => {
      if (document.activeElement === document.body && ouvreur instanceof HTMLElement) ouvreur.focus({ preventScroll: true });
    };
  }, [ouvreur]);
  return (
    <dialog
      ref={ref}
      aria-labelledby={id}
      className="feuille"
      onClose={fermer}
      onMouseDown={(e) => {
        if (e.target === ref.current) ref.current?.close();
      }}
    >
      <div className="@container px-5 pt-5 pb-6 sm:px-8 sm:pt-7 sm:pb-8">
        <div className="mb-5 flex items-center gap-3">
          {retour && (
            <button type="button" onClick={retour} aria-label="Étape précédente" className="rangee -ml-2 grid size-9 shrink-0 place-items-center">
              <Icone nom="chevron-left" taille={16} />
            </button>
          )}
          {avant}
          <h2 id={id} className="min-w-0 flex-1 text-[23px] leading-tight font-bold tracking-[-0.025em] text-balance">
            {titre}
          </h2>
          <button type="button" onClick={() => ref.current?.close()} aria-label="Fermer" className="-mr-1 grid size-9 shrink-0 place-items-center self-start rounded-full bg-creux transition-colors hover:bg-piste">
            <Icone nom="cross" taille={13} />
          </button>
        </div>
        {children}
      </div>
    </dialog>
  );
}
