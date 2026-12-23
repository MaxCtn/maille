import { useEffect, useState } from "react";
import { Icone } from "./Icone";

/** Copie `texte` ; dit « Copié » un instant. */
export function Copier({ texte, nom, className = "bouton-creux petit" }: { texte: string; nom?: string; className?: string }) {
  const [etat, setEtat] = useState<"" | "ok" | "non">("");
  useEffect(() => {
    if (!etat) return;
    const t = setTimeout(() => setEtat(""), 1600);
    return () => clearTimeout(t);
  }, [etat]);
  return (
    <button
      type="button"
      aria-label={nom && !etat ? `Copier ${nom}` : undefined}
      onClick={() =>
        navigator.clipboard.writeText(texte).then(
          () => setEtat("ok"),
          () => setEtat("non"),
        )
      }
      className={`${className} min-w-[92px]`}
    >
      <Icone nom={etat === "ok" ? "check" : "copy"} taille={14} />
      <span aria-live="polite">{etat === "ok" ? "Copié" : etat === "non" ? "Refusé" : "Copier"}</span>
    </button>
  );
}
