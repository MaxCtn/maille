// Premier lancement : à quoi ressemble Maille, et trois façons de commencer.
import { Anneau } from "../components/Anneau";
import { Icone } from "../components/Icone";
import type { NomIcone } from "../components/icones";
import { Rond } from "../components/Rond";
import { Symbole } from "../components/Symbole";
import { DEPOT } from "../lib/banques";
import type { Ajout } from "./Ajouter";

export function Accueil({ ajouter, exemple, barreMac }: { ajouter: (a: Ajout) => void; exemple: () => void; barreMac: boolean }) {
  return (
    <main className="defile relative h-full @container">
      {barreMac && <div data-tauri-drag-region className="absolute inset-x-0 top-0 h-[52px]" />}
      <div className="mx-auto grid min-h-full w-full max-w-[1280px] grid-cols-1 content-center items-center gap-x-16 gap-y-10 px-5 pt-14 pb-8 @4xl:grid-cols-[minmax(0,1fr)_minmax(0,1.08fr)] @4xl:px-12">
        <div>
          <div className="flex items-center gap-2.5 text-[24px] font-bold tracking-[-0.03em]">
            <Symbole />
            Maille
          </div>
          <h1 className="mt-7 text-[clamp(34px,10.5cqw,60px)] @4xl:text-[clamp(40px,5cqw,62px)] leading-[1.02] tracking-[-0.045em]">Tes comptes, maille après maille.</h1>
          <div className="mt-8 flex flex-col gap-2.5">
            <Porte icone="link" titre="Relier ma banque" temps="5 min" onClick={() => ajouter("banque")} fort />
            <Porte icone="upload" titre="Importer un fichier" temps="1 min" onClick={() => ajouter("fichier")} />
            <Porte icone="eye" titre="Voir un exemple" onClick={exemple} />
          </div>
          <p className="mt-6 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[14.5px] text-muted">
            <Icone nom="lock" taille={15} className="text-ink" />
            Tout reste sur ton ordinateur.
            <a href={`${DEPOT}/blob/main/CONFIDENTIALITE.md`} target="_blank" rel="noopener noreferrer" className="lien text-ink">
              Ce qui sort, et quand
            </a>
          </p>
        </div>
        <Vitrine />
      </div>
    </main>
  );
}

function Porte({ icone, titre, temps, onClick, fort = false }: { icone: NomIcone; titre: string; temps?: string; onClick: () => void; fort?: boolean }) {
  return (
    <button onClick={onClick} className={`carte flex items-center gap-4 rounded-[20px]! px-4! py-3.5! ${fort ? "encre" : ""}`}>
      <span aria-hidden className={`rond size-11 ${fort ? "bg-framboise text-ink" : "bg-creux"}`}>
        <Icone nom={icone} taille={20} />
      </span>
      <span className="flex-1 text-[18px] font-semibold">{titre}</span>
      {temps && <span className="text-[14.5px] text-muted">{temps}</span>}
      <Icone nom="chevron-right" taille={13} className="text-muted" />
    </button>
  );
}

const MOIS = [62, 70, 58, 81, 66, 74, 60, 92, 71, 64, 83, 55];
const PARTS = [
  { nom: "Logement", valeur: 41, couleur: "var(--c-bleu)" },
  { nom: "Courses", valeur: 24, couleur: "var(--c-orange)" },
  { nom: "Restaurants", valeur: 14, couleur: "var(--c-rose)" },
  { nom: "Shopping", valeur: 12, couleur: "var(--c-violet)" },
  { nom: "Transports", valeur: 9, couleur: "var(--c-jaune)" },
];

/** Un aperçu de l'app, chiffres inventés. */
function Vitrine() {
  return (
    <div aria-hidden className="grid grid-cols-2 gap-3 @2xl:gap-4">
      <div className="carte encre flex flex-col overflow-hidden px-5! pb-0!">
        <span className="text-[15px] font-medium text-muted">Il te reste</span>
        <span className="mt-1 text-[clamp(32px,4.6cqw,54px)] leading-none font-bold tracking-[-0.05em]">1 284 €</span>
        <svg viewBox="0 0 240 96" className="-mx-5 mt-auto w-[calc(100%+40px)] max-w-none pt-5" fill="none">
          <path d="M0 74H52V18H76V40H120V58H172V66H240V96H0Z" fill="currentColor" opacity="0.13" />
          <path d="M0 74H46Q52 74 52 68V24Q52 18 58 18H70Q76 18 76 24V34Q76 40 82 40H114Q120 40 120 46V52Q120 58 126 58H166Q172 58 172 62Q172 66 178 66H240" stroke="currentColor" strokeWidth="3" strokeLinecap="round" />
          <circle cx="22" cy="74" r="6" fill="var(--framboise)" stroke="var(--ink)" strokeWidth="3" />
        </svg>
      </div>
      <div className="carte flex items-center justify-center px-4!">
        <Anneau parts={PARTS} taille={176} vue={null} survoler={() => {}} dire="">
          <div>
            <div className="text-[25px] leading-none font-bold tracking-[-0.035em]">1 807 €</div>
            <div className="mt-1 text-[13px] text-muted">ce mois</div>
          </div>
        </Anneau>
      </div>
      <div className="carte col-span-2 flex items-end gap-[3.5%] pt-7!">
        {MOIS.map((h, i) => (
          <span key={i} className="pousse flex-1 rounded-[7px]" style={{ height: h * 1.25, background: i === 7 ? "var(--framboise)" : "var(--barre)", "--i": 120 + i * 35 } as React.CSSProperties} />
        ))}
      </div>
      <div className="carte col-span-2 flex items-center justify-between gap-2 py-4!">
        {["Netflix", "Crunchyroll", "Deezer", "Duolingo", "Dropbox", "Strava"].map((n, i) => (
          <Rond key={n} nom={n} taille={46} className={i > 4 ? "max-[420px]:hidden!" : ""} />
        ))}
        <span className="text-[19px] font-bold tracking-[-0.02em] whitespace-nowrap">46 €</span>
      </div>
    </div>
  );
}
