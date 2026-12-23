// Le rond d'une dépense : le logo du commerçant s'il est connu, sinon l'icône de sa catégorie sur sa couleur.
import { couleur, iconeDe, type Teinte, teinteDe } from "../lib/categories";
import { plier } from "../lib/format";
import { Icone } from "./Icone";
import type { NomIcone } from "./icones";
import { type Logo, LOGOS } from "./logos";

const connus = new Map<string, Logo | null>();
function logoDe(nom: string) {
  let l = connus.get(nom);
  if (l === undefined) {
    const n = plier(nom);
    l = LOGOS.find((x) => x.motif.test(n)) ?? null;
    connus.set(nom, l);
  }
  return l;
}

interface Props {
  categorie?: string;
  /** À la place de l'icône de la catégorie. */
  icone?: NomIcone;
  /** Commerçant ou abonnement, pour son logo. */
  nom?: string;
  /** Couleur imposée, quand plusieurs catégories sont montrées ensemble. */
  teinte?: Teinte;
  taille?: number;
  className?: string;
}

export function Rond({ categorie = "", icone = iconeDe(categorie), nom, teinte = teinteDe(categorie), taille = 36, className = "" }: Props) {
  const logo = nom ? logoDe(nom) : null;
  const cote = { width: taille, height: taille };
  if (logo) {
    const dessin = taille * (logo.large ? 0.7 : 0.52);
    return (
      <span aria-hidden className={`rond ${className}`} style={{ ...cote, background: logo.fond ?? "var(--ink)", color: logo.fond ? (logo.clair ? "#111113" : "#fff") : "var(--page)" }}>
        <svg width={dessin} height={dessin} viewBox="0 0 24 24" fill="currentColor">
          <path d={logo.trace} />
        </svg>
      </span>
    );
  }
  return (
    <span aria-hidden className={`rond ${className}`} style={{ ...cote, background: couleur(teinte), color: `var(--i-${teinte})` }}>
      <Icone nom={icone} taille={Math.round(taille * 0.5)} />
    </span>
  );
}
