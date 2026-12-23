import type { ReactNode } from "react";

/** Un champ sous son nom, et ce qui manque pour qu'il soit accepté. */
export function Champ({ nom, large = "", manque, children }: { nom: string; large?: string; manque?: string | null; children: ReactNode }) {
  return (
    <label className={`flex min-w-0 flex-col gap-1.5 [&>.champ]:w-full ${large}`}>
      <span className="text-[14px] font-medium">{nom}</span>
      {children}
      {manque && <span className="text-[13.5px] text-framboise">{manque}</span>}
    </label>
  );
}
