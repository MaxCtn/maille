// Markdown simple rendu en éléments React, jamais en HTML injecté : titres, paragraphes, listes, tableaux, citations,
// filets, blocs de code ; en ligne, gras, italique, code et liens (ouverts dans le navigateur, vers les sites sûrs seulement).
// Tolère le texte incomplet d'une réponse en train de s'écrire.
import { openUrl } from "@tauri-apps/plugin-opener";
import type { ReactNode } from "react";
import { siteSur } from "../lib/liens";

/** Ouvre un lien dans le navigateur par défaut. */
export const ouvrirLien = (url: string) => void openUrl(url).catch(() => window.open(url, "_blank"));

type Align = "l" | "c" | "r";
type Bloc =
  | { t: "titre"; niveau: number; texte: string }
  | { t: "para"; texte: string }
  | { t: "liste"; ordonnee: boolean; debut: number; items: string[] }
  | { t: "table"; entete: string[]; lignes: string[][]; align: Align[] }
  | { t: "citation"; texte: string }
  | { t: "code"; texte: string }
  | { t: "filet" };

const ITEM = /^\s*([-*+•]|\d+[.)])\s+(.*)$/;
const FILET = /^\s*([-*_])(\s*\1){2,}\s*$/;
const DEBUT_BLOC = /^(#{1,6}\s|\s*([-*+•]|\d+[.)])\s|\s*>|\s*\||\s*```)/;

const cellules = (s: string) =>
  s
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((c) => c.trim());

function blocs(md: string): Bloc[] {
  const lignes = md.replace(/\r/g, "").split("\n");
  const out: Bloc[] = [];
  let i = 0;
  while (i < lignes.length) {
    const l = lignes[i];
    if (!l.trim()) {
      i++;
      continue;
    }
    if (/^\s*```/.test(l)) {
      const corps: string[] = [];
      i++;
      while (i < lignes.length && !/^\s*```/.test(lignes[i])) corps.push(lignes[i++]);
      i++;
      out.push({ t: "code", texte: corps.join("\n") });
      continue;
    }
    const h = /^(#{1,6})\s+(.*)$/.exec(l);
    if (h) {
      out.push({ t: "titre", niveau: h[1].length, texte: h[2].replace(/\s+#+\s*$/, "") });
      i++;
      continue;
    }
    if (FILET.test(l)) {
      out.push({ t: "filet" });
      i++;
      continue;
    }
    if (/^\s*\|/.test(l) && /^\s*\|?\s*:?-{2,}/.test(lignes[i + 1] ?? "")) {
      const entete = cellules(l);
      const align = cellules(lignes[i + 1]).map((c): Align => (c.endsWith(":") ? (c.startsWith(":") ? "c" : "r") : "l"));
      const corps: string[][] = [];
      i += 2;
      while (i < lignes.length && /^\s*\|/.test(lignes[i])) corps.push(cellules(lignes[i++]));
      out.push({ t: "table", entete, lignes: corps, align });
      continue;
    }
    if (/^\s*>/.test(l)) {
      const corps: string[] = [];
      while (i < lignes.length && /^\s*>/.test(lignes[i])) corps.push(lignes[i++].replace(/^\s*>\s?/, ""));
      out.push({ t: "citation", texte: corps.join(" ") });
      continue;
    }
    const li = ITEM.exec(l);
    if (li) {
      const ordonnee = /\d/.test(li[1]);
      const items: string[] = [];
      while (i < lignes.length) {
        const m = ITEM.exec(lignes[i]);
        if (m && /\d/.test(m[1]) === ordonnee) {
          items.push(m[2]);
          i++;
        } else if (!m && items.length && /^\s{2,}\S/.test(lignes[i])) {
          items[items.length - 1] += ` ${lignes[i].trim()}`;
          i++;
        } else break;
      }
      out.push({ t: "liste", ordonnee, debut: ordonnee ? parseInt(li[1], 10) : 1, items });
      continue;
    }
    const corps = [l.trim()];
    i++;
    while (i < lignes.length && lignes[i].trim() && !DEBUT_BLOC.test(lignes[i]) && !FILET.test(lignes[i])) corps.push(lignes[i++].trim());
    out.push({ t: "para", texte: corps.join(" ") });
  }
  return out;
}

const EN_LIGNE = /\*\*(.+?)\*\*|\*([^\s*](?:[^*]*?[^\s*])?)\*|`([^`]+)`|\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g;

function enLigne(texte: string): ReactNode[] {
  const out: ReactNode[] = [];
  const re = new RegExp(EN_LIGNE.source, "g");
  let fin = 0;
  for (let m = re.exec(texte); m; m = re.exec(texte)) {
    if (m.index > fin) out.push(texte.slice(fin, m.index));
    const k = m.index;
    if (m[1] !== undefined) out.push(<strong key={k} className="font-semibold">{enLigne(m[1])}</strong>);
    else if (m[2] !== undefined) out.push(<em key={k} className="font-semibold not-italic">{enLigne(m[2])}</em>);
    else if (m[3] !== undefined)
      out.push(
        <code key={k} className="rounded-[5px] bg-creux px-1 py-px font-mono text-[0.86em]">
          {m[3]}
        </code>,
      );
    else {
      const url = m[5];
      out.push(
        siteSur(url) ? (
          <button key={k} type="button" onClick={() => ouvrirLien(url)} title={url} className="lien inline text-[length:inherit]">
            {enLigne(m[4])}
          </button>
        ) : (
          <span key={k}>{enLigne(m[4])}</span>
        ),
      );
    }
    fin = re.lastIndex;
  }
  if (fin < texte.length) out.push(texte.slice(fin));
  return out;
}

const ALIGN: Record<Align, string> = { l: "text-left", c: "text-center", r: "text-right" };

export function Markdown({ texte }: { texte: string }) {
  return (
    <div className="text-[16px] leading-[1.6] [text-wrap:pretty]">
      {blocs(texte).map((b, i) => {
        switch (b.t) {
          case "titre":
            return b.niveau <= 2 ? (
              <h3 key={i} className="mt-6 mb-1.5 text-[19px] font-semibold tracking-[-0.01em] first:mt-0">
                {enLigne(b.texte)}
              </h3>
            ) : (
              <h4 key={i} className="mt-4 mb-1 font-semibold first:mt-0">
                {enLigne(b.texte)}
              </h4>
            );
          case "para":
            return (
              <p key={i} className="my-2 first:mt-0 last:mb-0">
                {enLigne(b.texte)}
              </p>
            );
          case "liste": {
            const items = b.items.map((it, j) => (
              <li key={j} className="pl-1">
                {enLigne(it)}
              </li>
            ));
            return b.ordonnee ? (
              <ol key={i} start={b.debut} className="my-2 flex list-decimal flex-col gap-1 pl-5 marker:text-muted first:mt-0 last:mb-0">
                {items}
              </ol>
            ) : (
              <ul key={i} className="my-2 flex list-disc flex-col gap-1 pl-5 marker:text-muted first:mt-0 last:mb-0">
                {items}
              </ul>
            );
          }
          case "table":
            return (
              <div key={i} className="my-3 overflow-x-auto first:mt-0 last:mb-0">
                <table className="w-full border-collapse text-[14.5px]">
                  <thead>
                    <tr>
                      {b.entete.map((c, j) => {
                        const Case = c.trim() ? "th" : "td"; // un en-tête vide n'en est pas un
                        return (
                          <Case key={j} className={`border-b border-line py-1.5 pr-4 font-semibold text-muted last:pr-0 ${ALIGN[b.align[j] ?? "l"]}`}>
                            {enLigne(c)}
                          </Case>
                        );
                      })}
                    </tr>
                  </thead>
                  <tbody>
                    {b.lignes.map((l, j) => (
                      <tr key={j}>
                        {b.entete.map((_, k) => (
                          <td key={k} className={`border-b border-line py-1.5 pr-4 last:pr-0 ${ALIGN[b.align[k] ?? "l"]}`}>
                            {enLigne(l[k] ?? "")}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
          case "citation":
            return (
              <blockquote key={i} className="my-2 rounded-[12px] bg-creux px-4 py-3 first:mt-0 last:mb-0">
                {enLigne(b.texte)}
              </blockquote>
            );
          case "code":
            return (
              <pre key={i} tabIndex={0} className="my-2 overflow-x-auto rounded-[10px] bg-creux p-3 font-mono text-[13px] leading-normal first:mt-0 last:mb-0">
                {b.texte}
              </pre>
            );
          case "filet":
            return <hr key={i} className="my-4 border-line" />;
        }
      })}
    </div>
  );
}
