// Opérations : ce qui reste à ranger, un nom à la fois, puis toutes les lignes groupées par jour, avec recherche et
// filtres. Ranger un nom une fois suffit : la règle s'applique au passé comme au futur.
import { useMemo, useState } from "react";
import { Rien } from "../components/Carte";
import { Icone } from "../components/Icone";
import { Rond } from "../components/Rond";
import { A_CLASSER, moisCourant } from "../lib/calculs";
import { CARTE_SANS_DETAIL, nomCourt } from "../lib/categories";
import { classer, messageErreur } from "../lib/donnees";
import { chiffres, compter, dateLongue, euros, jourMois, joursEntre, majuscule, moisDe, nomMois, plier, titre } from "../lib/format";
import type { Marchand, OperationVue, Payload } from "../types";

export interface Filtres {
  mois?: string;
  categorie?: string;
  /** Une seule date (clic sur une barre de « Ce mois »). */
  jour?: string;
  /** Ouvrir le rangement. */
  ranger?: boolean;
}

type Sens = "tout" | "sorties" | "entrees";
const SENS: { id: Sens; nom: string }[] = [
  { id: "tout", nom: "Tout" },
  { id: "sorties", nom: "Sorties" },
  { id: "entrees", nom: "Entrées" },
];
const PAGE = 150;
const MOYENS: Record<string, string> = {
  carte: "Carte",
  prelevement: "Prélèvement",
  virement: "Virement",
  retrait: "Retrait",
  releve_carte: "Relevé de carte",
  cheque: "Chèque",
  depot: "Dépôt",
  frais: "Frais",
  pret: "Prêt",
};

export function Operations({ p, filtres, remplacer }: { p: Payload; filtres: Filtres; remplacer: (p: Payload) => void }) {
  const enCours = moisCourant(p);
  const [texte, setTexte] = useState("");
  const [mois, setMois] = useState(filtres.mois ?? "");
  const [categorie, setCategorie] = useState(filtres.categorie ?? "");
  const [date, setDate] = useState(filtres.jour ?? "");
  const [sens, setSens] = useState<Sens>("tout");
  const [limite, setLimite] = useState(PAGE);
  const [rangement, setRangement] = useState(filtres.ranger ?? false);

  const listeMois = useMemo(() => [...p.mois].reverse().map((m) => m.mois), [p]);
  const listeCats = useMemo(() => [...new Set(p.operations.map((o) => o.categorie))].sort((a, b) => plier(a).localeCompare(plier(b))), [p]);

  const { lignes, sorties, entrees, remplaces } = useMemo(() => {
    const q = plier(texte.trim());
    const qChiffres = texte.replace(/[^\d,.]/g, "").replace(".", ",");
    let sorties = 0;
    let entrees = 0;
    let remplaces = 0;
    const lignes = p.operations.filter((o) => {
      if (date ? o.depense !== date : mois && moisDe(o.depense) !== mois) return false;
      if (categorie && o.categorie !== categorie) return false;
      if (sens === "sorties" && o.montant >= 0) return false;
      if (sens === "entrees" && o.montant <= 0) return false;
      if (q && !o.libelle.includes(q) && !o.marchand.includes(q) && !(qChiffres && chiffres(Math.abs(o.montant)).replace(/\s/g, "").includes(qChiffres))) return false;
      if (o.doublon) {
        remplaces++;
        return false;
      }
      if (!o.interne) {
        if (o.montant < 0) sorties -= o.montant;
        else entrees += o.montant;
      }
      return true;
    });
    return { lignes, sorties, entrees, remplaces };
  }, [p, texte, mois, categorie, date, sens]);

  const jours = useMemo(() => {
    const groupes: { date: string; ops: OperationVue[] }[] = [];
    for (const o of lignes.slice(0, limite)) {
      const g = groupes.at(-1);
      if (g?.date === o.depense) g.ops.push(o);
      else groupes.push({ date: o.depense, ops: [o] });
    }
    return groupes;
  }, [lignes, limite]);

  const filtre = Boolean(texte || mois || categorie || date || sens !== "tout");
  const changer = (f: () => void) => {
    f();
    setLimite(PAGE);
  };
  const effacer = () =>
    changer(() => {
      setTexte("");
      setMois("");
      setCategorie("");
      setDate("");
      setSens("tout");
    });

  return (
    <div className="ecran">
      <h1>Opérations</h1>
      {p.a_classer.length > 0 && <Ranger p={p} remplacer={remplacer} ouvert={rangement} ouvrir={setRangement} />}

      <div className="z-10 -mx-4 mt-2.5 flex flex-wrap items-center gap-2.5 bg-page px-4 py-2.5 @2xl:-mx-7 @2xl:px-7 @3xl:sticky @3xl:top-0">
        <label className="relative w-full @2xl:w-auto @2xl:min-w-44 @2xl:flex-[1_1_180px] @3xl:max-w-72">
          <Icone nom="search" taille={16} className="pointer-events-none absolute top-1/2 left-3.5 -translate-y-1/2 text-muted" />
          <input type="search" value={texte} onChange={(e) => changer(() => setTexte(e.target.value))} placeholder="Commerçant ou montant" aria-label="Chercher" className="champ w-full pl-10" />
        </label>
        {date ? (
          <button onClick={() => changer(() => setDate(""))} className="bouton-creux pose" title="Revenir à toutes les dates">
            {jourMois(date)}
            <Icone nom="cross" taille={13} />
          </button>
        ) : (
          <select value={mois} onChange={(e) => changer(() => setMois(e.target.value))} aria-label="Mois" className="champ min-w-0 flex-[1_1_40%] @2xl:flex-none">
            <option value="">Tous les mois</option>
            {listeMois.map((m) => (
              <option key={m} value={m}>
                {majuscule(nomMois(m))}
                {m === enCours ? " (en cours)" : ""}
              </option>
            ))}
          </select>
        )}
        <select value={categorie} onChange={(e) => changer(() => setCategorie(e.target.value))} aria-label="Catégorie" className="champ min-w-0 flex-[1_1_40%] @2xl:max-w-60 @2xl:flex-none">
          <option value="">Toutes les catégories</option>
          {listeCats.map((c) => (
            <option key={c} value={c}>
              {c === A_CLASSER ? "À ranger" : c}
            </option>
          ))}
        </select>
        <div className="seg w-full @2xl:w-auto *:flex-1 @2xl:*:flex-none" role="group" aria-label="Sens">
          {SENS.map((s) => (
            <button key={s.id} onClick={() => changer(() => setSens(s.id))} aria-pressed={sens === s.id} className="seg-btn">
              {s.nom}
            </button>
          ))}
        </div>
        {filtre && (
          <button onClick={effacer} aria-label="Effacer les filtres" title="Effacer les filtres" className="grid size-10 place-items-center rounded-full text-muted transition-colors hover:bg-carte hover:text-ink">
            <Icone nom="cross" taille={14} />
          </button>
        )}
      </div>

      {jours.length === 0 ? (
        <div className="carte mt-2 grid min-h-72">
          <Rien icone="search">
            Rien ne correspond.
            {filtre && (
              <button onClick={effacer} className="bouton-creux petit mx-auto mt-4">
                Effacer les filtres
              </button>
            )}
          </Rien>
        </div>
      ) : (
        <>
          <p className="mt-1.5 flex flex-wrap items-center gap-x-5 gap-y-1 text-[14.5px] text-muted">
            {compter(lignes.length, "opération")}
            {sorties > 0 && <Somme icone="arrow-up-box" nom="dépensés" valeur={sorties} />}
            {entrees > 0 && <Somme icone="arrow-down-box" nom="reçus" valeur={entrees} />}
          </p>
          {jours.map((j) => (
            <Jour key={j.date} date={j.date} ops={j.ops} auj={p.aujourd_hui} />
          ))}
        </>
      )}

      {lignes.length > limite && (
        <div className="pt-6 text-center">
          <button onClick={() => setLimite((l) => l + PAGE)} className="bouton-creux pose">
            Voir la suite
          </button>
        </div>
      )}
      {remplaces > 0 && <p className="mt-6 text-[14px] text-muted">{remplaces > 1 ? `${remplaces} relevés de carte masqués` : "1 relevé de carte masqué"} : leurs achats sont déjà dans la liste.</p>}
    </div>
  );
}

const Somme = ({ icone, nom, valeur }: { icone: "arrow-up-box" | "arrow-down-box"; nom: string; valeur: number }) => (
  <span className="flex items-center gap-2" title={majuscule(nom)}>
    <Icone nom={icone} taille={15} />
    <b className="font-bold text-ink">{euros(valeur)}</b>
    <span className="sr-only">{nom}</span>
  </span>
);

const JOUR = new Intl.DateTimeFormat("fr-FR", { weekday: "long", day: "numeric", month: "long" });

/** Un jour : sa date, ce qu'il a coûté, et ses opérations dans une carte. */
function Jour({ date, ops, auj }: { date: string; ops: OperationVue[]; auj: string }) {
  const net = ops.filter((o) => !o.interne).reduce((s, o) => s + o.montant, 0);
  const ecart = joursEntre(date, auj);
  const quand = ecart === 0 ? "Aujourd'hui" : ecart === 1 ? "Hier" : date.slice(0, 4) === auj.slice(0, 4) ? majuscule(JOUR.format(new Date(`${date}T12:00:00`))) : majuscule(dateLongue(date));
  return (
    <section className="mt-5">
      <div className="mb-2 flex items-baseline justify-between gap-4 px-1">
        <h2 className="text-[16px]!">{quand}</h2>
        {ops.length > 1 && net !== 0 && (
          <span className="text-[14px] text-muted">
            {net > 0 ? "+" : ""}
            {euros(net)}
          </span>
        )}
      </div>
      <ul className="carte py-2!">
        {ops.map((o) => (
          <Ligne key={o.id} o={o} />
        ))}
      </ul>
    </section>
  );
}

function Ligne({ o }: { o: OperationVue }) {
  const nom = titre(o.marchand === "?" || o.marchand === "RELEVE CARTE" ? o.libelle : o.marchand);
  const categorie = o.interne ? "Entre tes comptes" : o.categorie === A_CLASSER ? "À ranger" : o.categorie;
  const moyen = MOYENS[o.moyen] ?? "";
  return (
    <li className={`flex min-h-[54px] items-center gap-3.5 @5xl:grid @5xl:min-h-[50px] @5xl:grid-cols-[36px_minmax(0,1.3fr)_minmax(0,1fr)_130px_130px] ${o.interne ? "text-muted" : ""}`} title={o.libelle}>
      <Rond nom={o.interne ? undefined : o.marchand} categorie={o.categorie} teinte={o.interne ? "gris" : undefined} />
      <span className="min-w-0 flex-1 leading-tight">
        <span className="block truncate font-medium" title={nom}>
          {nom}
        </span>
        <span className="block truncate text-[13.5px] text-muted @5xl:hidden">
          {categorie}
          {moyen && `, ${moyen.toLowerCase()}`}
        </span>
      </span>
      {/* fenêtre large : des colonnes, pour que l'œil aille du nom au montant sans se perdre */}
      <span className="hidden truncate text-[14.5px] text-muted @5xl:block">{categorie}</span>
      <span className="hidden truncate text-[14.5px] text-muted @5xl:block">{moyen}</span>
      <span className={`shrink-0 text-right ${o.interne ? "font-medium" : "font-bold"}`}>
        {o.montant > 0 ? "+" : ""}
        {euros(o.montant)}
      </span>
    </li>
  );
}

/** Le rangement : un nom à la fois, les catégories autour. Un clic range et passe au suivant. */
function Ranger({ p, remplacer, ouvert, ouvrir }: { p: Payload; remplacer: (p: Payload) => void; ouvert: boolean; ouvrir: (oui: boolean) => void }) {
  const [passes, setPasses] = useState<string[]>([]);
  const [envoi, setEnvoi] = useState<string | null>(null);
  const [erreur, setErreur] = useState<string | null>(null);
  const [autre, setAutre] = useState("");
  const n = p.a_classer.length;
  const reste = p.a_classer.filter((m) => !passes.includes(m.marchand));
  const m: Marchand | undefined = reste[0] ?? p.a_classer[0];
  const choix = p.categories.filter((c) => c !== CARTE_SANS_DETAIL && c !== A_CLASSER);

  async function ranger(categorie: string) {
    if (!m || !categorie.trim()) return;
    setEnvoi(categorie);
    setErreur(null);
    try {
      remplacer(await classer(p, m.marchand, categorie.trim()));
      setAutre("");
    } catch (e) {
      setErreur(messageErreur(e));
    } finally {
      setEnvoi(null);
    }
  }

  if (!ouvert || !m) {
    return (
      <div className="carte mt-5 flex items-center gap-3.5 py-3.5!">
        <span aria-hidden className="rond size-9 bg-framboise text-[15px] font-bold text-carte">
          {n}
        </span>
        <span className="min-w-0 flex-1 font-semibold">
          <span className="sr-only">{n} </span>
          {n > 1 ? "noms" : "nom"} à ranger
        </span>
        <button onClick={() => ouvrir(true)} className="bouton petit">
          Ranger
        </button>
      </div>
    );
  }

  const virement = m.categorie !== A_CLASSER;
  return (
    <section className="mt-5 grid grid-cols-1 gap-4 @4xl:grid-cols-13" aria-label="Ranger">
      <div className="carte encre @container flex min-h-[196px] flex-col @4xl:col-span-4">
        <div className="text-[15px] font-medium text-muted">{n > 1 ? `Encore ${n} à ranger` : "Le dernier"}</div>
        <div className="mt-2 text-[28px] leading-[1.1] font-bold tracking-[-0.03em] break-words">{titre(m.marchand)}</div>
        <div className="mt-auto pt-6">
          <div className="text-[19px] font-bold tracking-[-0.02em]">{euros(m.montant)}</div>
          <div className="text-[13.5px] text-muted">
            {compter(m.nb, virement ? "virement" : "achat")}, le {jourMois(m.derniere)}
          </div>
        </div>
      </div>
      <div className="carte @4xl:col-span-9">
        <div className="-mx-2 grid grid-cols-[repeat(auto-fill,minmax(76px,1fr))] gap-y-1 @2xl:grid-cols-[repeat(auto-fill,minmax(92px,1fr))]" role="group" aria-label={`Catégorie pour ${titre(m.marchand)}`}>
          {choix.map((c) => (
            <button key={c} onClick={() => void ranger(c)} disabled={envoi !== null} title={c} className="rangee flex flex-col items-center gap-1.5 px-0.5 py-2 text-[13px] font-medium disabled:opacity-50 @2xl:text-[13.5px]">
              <Rond categorie={c} taille={42} />
              <span className="max-w-full truncate">{nomCourt(c)}</span>
            </button>
          ))}
        </div>
        <form
          className="mt-3 flex flex-wrap items-center gap-2.5"
          onSubmit={(e) => {
            e.preventDefault();
            void ranger(autre);
          }}
        >
          <input value={autre} onChange={(e) => setAutre(e.target.value)} placeholder="Ta propre catégorie" aria-label="Ta propre catégorie" maxLength={40} className="champ w-52" />
          {autre.trim() && (
            <button type="submit" disabled={envoi !== null} className="bouton">
              Ranger
            </button>
          )}
          <span className="ml-auto flex gap-2">
            {n > 1 && (
              <button type="button" onClick={() => setPasses(reste.length > 1 ? [...passes, m.marchand] : [])} className="bouton-creux petit">
                Passer
              </button>
            )}
            <button type="button" onClick={() => ouvrir(false)} className="bouton-creux petit">
              Fermer
            </button>
          </span>
        </form>
        {erreur && (
          <p role="alert" className="mt-3 text-[14.5px] text-framboise">
            Pas rangé : {erreur}
          </p>
        )}
      </div>
    </section>
  );
}
