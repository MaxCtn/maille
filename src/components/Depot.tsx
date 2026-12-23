import { type ReactNode, useRef, useState } from "react";
import { enExemple } from "../lib/donnees";
import { Icone } from "./Icone";
import { Attente } from "./Symbole";

interface Props {
  accepte: string;
  recevoir: (f: File) => void;
  /** Ce qui se passe pendant la lecture ; null : rien en cours. */
  attente: string | null;
  titre: string;
  /** Sur une seule ligne, quand la place manque. */
  bas?: boolean;
  children: ReactNode;
}

/** Zone où déposer un fichier, ou cliquer pour le choisir. Dans l'exemple, un clic suffit : aucun vrai fichier n'est lu. */
export function Depot({ accepte, recevoir, attente, titre, bas = false, children }: Props) {
  const enCours = attente !== null;
  const exemple = enExemple();
  const champ = useRef<HTMLInputElement>(null);
  const [dessus, setDessus] = useState(false);
  return (
    <div
      onDragOver={(e) => {
        e.preventDefault();
        setDessus(true);
      }}
      onDragLeave={() => setDessus(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDessus(false);
        const f = e.dataTransfer.files[0];
        if (f && !enCours) recevoir(exemple ? new File([""], "exemple") : f);
      }}
    >
      <button type="button" disabled={enCours} onClick={() => (exemple ? recevoir(new File([""], "exemple")) : champ.current?.click())} className={`depot ${bas ? "bas" : ""} ${dessus ? "dessus" : ""}`}>
        {attente !== null ? (
          <Attente>{attente}</Attente>
        ) : (
          <>
            <span aria-hidden className={`rond bg-ink text-carte ${bas ? "size-10" : "mb-1.5 size-14"}`}>
              <Icone nom="upload" taille={bas ? 18 : 25} />
            </span>
            <span className="flex min-w-0 flex-col gap-0.5">
              <span className={`font-semibold ${bas ? "text-[15px]" : "text-[16px]"}`}>{exemple ? "Essaie avec un fichier inventé" : titre}</span>
              <span className="text-[14px] text-muted">{children}</span>
            </span>
          </>
        )}
      </button>
      <input
        ref={champ}
        type="file"
        accept={accepte}
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = ""; // le même fichier peut être rechoisi
          if (f) recevoir(f);
        }}
      />
    </div>
  );
}
