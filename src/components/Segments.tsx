// Un tout découpé en une seule ligne, et ses parts dessous : couleur, nom, montant.
import { eurosRonds } from "../lib/format";

export interface Part {
  nom: string;
  valeur: number;
  couleur: string;
  /** À la place du montant en euros. */
  texte?: string;
}

export function Segments({ parts, dire, className = "" }: { parts: Part[]; dire: string; className?: string }) {
  const vraies = parts.filter((p) => p.valeur > 0);
  if (!vraies.length) return null;
  return (
    <div className={className}>
      <div role="img" aria-label={dire} className="flex h-4 gap-[3px]">
        {vraies.map((p, i) => (
          <span key={p.nom} className="pousse-large min-w-1.5 rounded-[5px] first:rounded-l-full last:rounded-r-full" style={{ flex: `${p.valeur} 1 0`, background: p.couleur, "--i": i * 70 } as React.CSSProperties} />
        ))}
      </div>
      <ul className="mt-3 flex flex-wrap gap-x-6 gap-y-1.5">
        {vraies.map((p) => (
          <li key={p.nom} className="flex items-center gap-2">
            <span className="size-2.5 rounded-full" style={{ background: p.couleur }} />
            <span className="text-muted">{p.nom}</span>
            <b className="font-semibold">{p.texte ?? eurosRonds(p.valeur)}</b>
          </li>
        ))}
      </ul>
    </div>
  );
}
