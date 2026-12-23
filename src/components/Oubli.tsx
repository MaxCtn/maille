/** Ce qu'on vient d'enlever de l'écran, et comment le remettre. */
export interface Retrait {
  mot: string;
  annuler: () => void;
}

/** Reste sous les yeux quand la page défile : on retire souvent depuis le bas d'une liste. */
export function Oubli({ quoi }: { quoi: Retrait | null }) {
  return (
    <div role="status" className="sticky top-3 z-10">
      {quoi && (
        <p className="bulle mt-4 flex w-fit max-w-full items-center gap-4 py-2 pr-2 pl-4 text-[15px]">
          {quoi.mot}
          <button onClick={quoi.annuler} className="bouton-envers petit">
            Annuler
          </button>
        </p>
      )}
    </div>
  );
}
