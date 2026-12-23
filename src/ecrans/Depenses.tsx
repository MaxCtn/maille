// Dépenses : douze mois en barres (en couleur, ceux de la période choisie), puis où l'argent part et chez qui. Un clic
// sur un mois l'ouvre ; un clic sur une catégorie montre ses mois et ses commerçants.
import { useMemo, useState } from "react";
import type { Aller } from "../App";
import { Anneau } from "../components/Anneau";
import { Barres } from "../components/Barres";
import { LigneBulle, TitreBulle } from "../components/Bulle";
import { Carte, Jauge, Rangee, Rien } from "../components/Carte";
import { Feuille } from "../components/Feuille";
import { Icone } from "../components/Icone";
import { Montant } from "../components/Montant";
import { Rond } from "../components/Rond";
import { PERIODES, type Periode, type StatCategorie, estFixe, fenetre, moisFlous, parCategorie, parMarchand, sortiesDe } from "../lib/analyse";
import { estSortie, moisCourant } from "../lib/calculs";
import { couleur, nomCourt, type Teinte, teintes } from "../lib/categories";
import { compter, decalerMois, enPhrase, euros, eurosRonds, majuscule, moisCourt, moisDe, nomMois, titre } from "../lib/format";
import type { OperationVue, Payload } from "../types";

const LIGNES = 7;
const AUTRES = "Autres";
const pourcent = (v: number) => (v < 0.01 ? "< 1 %" : `${Math.round(v * 100)} %`);
const fois = (n: number) => `${n} fois`;

export function Depenses({ p, aller }: { p: Payload; aller: Aller }) {
  const [periode, setPeriode] = useState<Periode>("6");
  const [ouverte, setOuverte] = useState<string | null>(null);
  const { mois, ecartes } = useMemo(() => fenetre(p, periode), [p, periode]);
  const ops = useMemo(() => sortiesDe(p, mois), [p, mois]);
  const cats = useMemo(() => parCategorie(ops, mois), [ops, mois]);
  const marchands = useMemo(
    () =>
      parMarchand(ops.filter((o) => !estFixe(o)), mois)
        .sort((a, b) => b.nb - a.nb || b.total - a.total)
        .slice(0, 7),
    [ops, mois],
  );
  const couleurs = useMemo(() => teintes(cats.slice(0, LIGNES).map((c) => c.nom)), [cats]);
  const n = mois.length;
  const choix = cats.find((c) => c.nom === ouverte);

  return (
    <div className="ecran">
      <header className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
        <h1>Dépenses</h1>
        <div className="seg" role="group" aria-label="Période">
          {PERIODES.map((x) => (
            <button key={x.id} onClick={() => setPeriode(x.id)} aria-pressed={periode === x.id} className="seg-btn">
              {x.nom}
            </button>
          ))}
        </div>
      </header>

      {n === 0 ? (
        <div className="carte mt-5 grid min-h-80">
          <Rien icone={ecartes.length ? "card" : "calendar"}>{ecartes.length > 0 ? "Ta banque n'a donné que le total de la carte sur cette période. Essaie une période plus longue." : "Rendez-vous à la fin de ton premier mois."}</Rien>
        </div>
      ) : (
        <div className="mt-5 grid grid-cols-1 gap-4 @4xl:grid-cols-13">
          <ParMois p={p} mois={mois} ops={ops} aller={aller} />
          <ParCategorie cats={cats} couleurs={couleurs} ouvrir={setOuverte} />
          {marchands.length > 0 && (
            <Carte titre="Là où tu vas le plus" className="@4xl:col-span-5">
              <ul className="mt-2.5 flex flex-1 flex-col justify-between">
                {marchands.map((m) => (
                  <Rangee key={m.marchand} rond={<Rond nom={m.marchand} categorie={m.categorie} taille={38} />} nom={titre(m.marchand)} sous={fois(m.nb)} aide={`${euros(m.ticket)} à chaque fois`}>
                    {eurosRonds(m.total)}
                  </Rangee>
                ))}
              </ul>
            </Carte>
          )}
        </div>
      )}
      {n > 0 && ecartes.length > 0 && (
        <p className="mt-4 text-[13.5px] text-muted">
          Sans {enPhrase(ecartes.map((m) => nomMois(m).split(" ")[0]))} : ta banque n'a donné que le total de la carte.
        </p>
      )}
      {choix && <Detail c={choix} teinte={couleurs.get(choix.nom)} mois={mois} ops={ops} voir={() => aller("operations", { categorie: choix.nom })} fermer={() => setOuverte(null)} />}
    </div>
  );
}

const FIXE = "var(--ink)";
const COURANT = "var(--framboise)";

function ParMois({ p, mois, ops, aller }: { p: Payload; mois: string[]; ops: OperationVue[]; aller: Aller }) {
  const colonnes = useMemo(() => {
    const flous = moisFlous(p);
    const fin = decalerMois(moisCourant(p), -1);
    const connus = new Set(p.mois.map((m) => m.mois));
    const fixes = new Map<string, number>();
    for (const o of p.operations) if (estSortie(o) && estFixe(o)) fixes.set(moisDe(o.depense), (fixes.get(moisDe(o.depense)) ?? 0) - o.montant);
    return Array.from({ length: 12 }, (_, i) => decalerMois(fin, i - 11))
      .filter((m) => connus.has(m))
      .map((m) => ({ mois: m, total: p.mois.find((x) => x.mois === m)?.sorties ?? 0, fixe: fixes.get(m) ?? 0, flou: flous.has(m) }));
  }, [p]);
  const n = mois.length;
  const total = ops.reduce((s, o) => s - o.montant, 0) / n;
  const fixe = ops.filter(estFixe).reduce((s, o) => s - o.montant, 0) / n;
  const dans = new Set(mois);

  return (
    <section className="carte grid grid-cols-1 gap-x-12 gap-y-4 @3xl:grid-cols-[240px_minmax(0,1fr)] @4xl:col-span-13" aria-label="Dépenses par mois">
      <div className="flex flex-col">
        <h2>Par mois</h2>
        <Montant valeur={total} ronds className="mt-2 block text-[clamp(44px,12cqw,60px)] leading-none font-bold tracking-[-0.05em]" />
        <dl className="mt-auto flex flex-col gap-3 pt-6">
          <Legende couleur={FIXE} nom="Fixe" valeur={fixe} part={fixe / total} aide="Logement, assurances, télécom, abonnements et prélèvements" />
          <Legende couleur={COURANT} nom="Variable" valeur={total - fixe} part={(total - fixe) / total} aide="Courses, sorties, achats, transports" />
        </dl>
      </div>
      <Barres
        nom="Dépenses de chaque mois"
        hauteur={206}
        large={34}
        moyenne={total}
        barres={colonnes.map((c) => ({
          cle: c.mois,
          parts: [
            { valeur: c.fixe, couleur: dans.has(c.mois) ? FIXE : "var(--barre)" },
            { valeur: Math.max(c.total - c.fixe, 0), couleur: dans.has(c.mois) ? COURANT : "var(--piste)" },
          ],
          libelle: moisCourt(c.mois).replace(".", ""),
          forte: dans.has(c.mois),
          dire: `${majuscule(nomMois(c.mois))}, ${eurosRonds(c.total)}`,
        }))}
        bulle={(m) => {
          const c = colonnes.find((x) => x.mois === m)!;
          return (
            <>
              <TitreBulle>{nomMois(m)}</TitreBulle>
              <LigneBulle libelle="Dépensé" valeur={eurosRonds(c.total)} />
              {c.flou ? (
                <div className="mt-0.5 opacity-70">Carte sans détail</div>
              ) : (
                <>
                  <LigneBulle libelle="Fixe" valeur={eurosRonds(c.fixe)} />
                  <LigneBulle libelle="Variable" valeur={eurosRonds(c.total - c.fixe)} />
                </>
              )}
            </>
          );
        }}
        choisir={(m) => aller("mois", { mois: m })}
      />
    </section>
  );
}

function Legende({ couleur, nom, valeur, part, aide }: { couleur: string; nom: string; valeur: number; part: number; aide: string }) {
  return (
    <div className="flex items-center gap-2.5" title={aide}>
      <dt className="flex flex-1 items-center gap-2.5">
        <span className="size-3 rounded-full" style={{ background: couleur }} />
        {nom}
      </dt>
      <dd className="font-bold">{eurosRonds(valeur)}</dd>
      <dd className="w-10 text-right text-[14px] text-muted">{pourcent(part)}</dd>
    </div>
  );
}

function ParCategorie({ cats, couleurs, ouvrir }: { cats: StatCategorie[]; couleurs: Map<string, Teinte>; ouvrir: (c: string) => void }) {
  const [vue, setVue] = useState<string | null>(null);
  const [tout, setTout] = useState(false);
  const montrees = cats.length > LIGNES + 1 ? cats.slice(0, LIGNES) : cats;
  const autres = cats.slice(montrees.length);
  const reste = autres.reduce((s, c) => s + c.parMois, 0);
  const total = cats.reduce((s, c) => s + c.parMois, 0);
  const max = Math.max(...cats.map((c) => c.parMois), 1);
  const teinte = (nom: string) => couleurs.get(nom) ?? "gris";
  const parts = [...montrees.map((c) => ({ nom: c.nom, valeur: c.parMois, couleur: couleur(teinte(c.nom)) })), ...(reste > 0 ? [{ nom: AUTRES, valeur: reste, couleur: "var(--barre)" }] : [])];
  const mise = parts.find((x) => x.nom === vue) ?? parts[0];
  return (
    <Carte titre="Par catégorie" aide="chaque mois" className="@4xl:col-span-8">
      <div className="mt-4 flex flex-col items-center gap-x-8 gap-y-6 @lg:flex-row @lg:items-start" onPointerLeave={() => setVue(null)}>
        <div className="@lg:sticky @lg:top-4 @lg:py-6">
          <Anneau parts={parts} taille={212} vue={vue} survoler={setVue} dire={`Chaque mois : ${parts.map((x) => `${x.nom} ${eurosRonds(x.valeur)}`).join(", ")}`}>
            <div>
              <div className="text-[29px] leading-none font-bold tracking-[-0.035em]">{pourcent(mise.valeur / total)}</div>
              <div className="mt-1.5 text-[13.5px] font-medium text-muted">{nomCourt(mise.nom)}</div>
            </div>
          </Anneau>
        </div>
        <ul className="-my-1 w-full min-w-0 flex-1">
          {(tout ? cats : montrees).map((c, i) => (
            <li key={c.nom}>
              <button onClick={() => ouvrir(c.nom)} onPointerEnter={() => setVue(couleurs.has(c.nom) ? c.nom : AUTRES)} title={c.nom} className="rangee -mx-2.5 flex w-[calc(100%+20px)] items-center gap-3 px-2.5 py-[5px] text-left">
                <Rond categorie={c.nom} teinte={couleurs.get(c.nom)} taille={34} />
                <span className="min-w-0 flex-1">
                  <span className="flex items-baseline justify-between gap-3">
                    <span className="truncate font-medium">{nomCourt(c.nom)}</span>
                    <b className="font-bold">{eurosRonds(c.parMois)}</b>
                  </span>
                  <Jauge valeur={c.parMois} max={max} couleur={couleur(teinte(c.nom))} retard={i * 40} />
                </span>
              </button>
            </li>
          ))}
          {reste > 0 && !tout && (
            <li>
              <button onClick={() => setTout(true)} onPointerEnter={() => setVue(AUTRES)} className="rangee -mx-2.5 flex w-[calc(100%+20px)] items-center gap-3 px-2.5 py-[5px] text-left text-muted">
                <span className="rond size-[34px] bg-piste">
                  <Icone nom="chevron-down" taille={14} />
                </span>
                <span className="flex-1">{compter(autres.length, "autre")}</span>
                <span className="font-semibold">{eurosRonds(reste)}</span>
              </button>
            </li>
          )}
        </ul>
      </div>
    </Carte>
  );
}

interface PropsDetail {
  c: StatCategorie;
  teinte?: Teinte;
  mois: string[];
  ops: OperationVue[];
  voir: () => void;
  fermer: () => void;
}

function Detail({ c, teinte, mois, ops, voir, fermer }: PropsDetail) {
  const marchands = parMarchand(ops.filter((o) => o.categorie === c.nom), mois).slice(0, 5);
  return (
    <Feuille titre={c.nom} avant={<Rond categorie={c.nom} teinte={teinte} taille={44} />} fermer={fermer}>
      <div className="flex items-baseline gap-2.5">
        <b className="text-[42px] leading-none font-bold tracking-[-0.045em]">{eurosRonds(c.parMois)}</b>
        <span className="text-muted">par mois, {fois(c.nb)}</span>
      </div>
      {mois.length > 1 && (
        <div className="mt-2">
          <Barres
            nom={`${c.nom}, mois par mois`}
            hauteur={110}
            large={30}
            moyenne={c.parMois}
            barres={mois.map((m, i) => ({ cle: m, parts: [{ valeur: c.serie[i], couleur: couleur(teinte ?? "gris") }], libelle: moisCourt(m).replace(".", ""), dire: `${majuscule(nomMois(m))}, ${eurosRonds(c.serie[i])}` }))}
            bulle={(m) => (
              <>
                <TitreBulle>{nomMois(m)}</TitreBulle>
                <LigneBulle libelle="Dépensé" valeur={euros(c.serie[mois.indexOf(m)])} />
              </>
            )}
          />
        </div>
      )}
      <ul className="mt-4">
        {marchands.map((m) => (
          <Rangee key={m.marchand} rond={<Rond nom={m.marchand} categorie={c.nom} teinte={teinte} />} nom={titre(m.marchand)} sous={fois(m.nb)}>
            {eurosRonds(m.total)}
          </Rangee>
        ))}
      </ul>
      <button onClick={voir} className="bouton mt-5 w-full">
        Voir les opérations
      </button>
    </Feuille>
  );
}
