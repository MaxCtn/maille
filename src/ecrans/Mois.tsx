// Ce mois : ce qu'il reste jusqu'à la paie, chaque jour en barres, où l'argent est parti, ce qui arrive. Un mois passé se
// choisit en haut, dans les barres de l'année (ou avec les flèches du clavier) : tout l'écran suit.
import { useEffect, useMemo, useState } from "react";
import type { Aller } from "../App";
import { Anneau } from "../components/Anneau";
import { Barres, Moyenne } from "../components/Barres";
import { LigneBulle, TitreBulle } from "../components/Bulle";
import { Carte, Fait, GrosMontant, Jauge, Rangee, Rien } from "../components/Carte";
import { Courbe, nomEcheance } from "../components/Courbe";
import { Icone } from "../components/Icone";
import type { NomIcone } from "../components/icones";
import { Rond } from "../components/Rond";
import { moisFlous, parJour } from "../lib/analyse";
import { A_CLASSER, fiabilite, moisCourant, moisPrecedents, moyenneCategorie, plusGrossesSorties, projection, rythme, VIEUX } from "../lib/calculs";
import { CARTE_SANS_DETAIL, couleur, nomCourt, teintes } from "../lib/categories";
import { compter, dans, dateCourte, dateLongue, decalerMois, euros, eurosRonds, jourMois, majuscule, moisCourt, moisDe, nomMois, titre } from "../lib/format";
import { useTaille } from "../lib/useTaille";
import type { MoisStats, OperationVue, Payload } from "../types";

const LIGNES = 7;
const AUTRES = "Autres";

/** Nom lisible d'une opération. */
const nomDe = (o: OperationVue) => titre(o.marchand === "?" ? o.libelle : o.marchand);

export function Mois({ p, choisi, aller }: { p: Payload; choisi?: string; aller: Aller }) {
  const enCours = moisCourant(p);
  const premier = p.mois[0]?.mois ?? enCours;
  const [mois, setMois] = useState(choisi ?? enCours);
  const flous = useMemo(() => moisFlous(p), [p]);
  const estCourant = mois === enCours;

  const changer = (n: number) => {
    const cible = decalerMois(mois, n);
    if (cible >= premier && cible <= enCours) setMois(cible);
  };
  useEffect(() => {
    function touche(e: KeyboardEvent) {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement || e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key === "ArrowLeft") changer(-1);
      if (e.key === "ArrowRight") changer(1);
    }
    window.addEventListener("keydown", touche);
    return () => window.removeEventListener("keydown", touche);
  });

  const stats = p.mois.find((m) => m.mois === mois) ?? { mois, entrees: 0, sorties: 0, epargne: 0, categories: [] };
  const precedents = useMemo(() => moisPrecedents(p.mois, mois), [p, mois]);

  return (
    <div className="ecran">
      <header className="flex flex-wrap items-end justify-between gap-x-10">
        <div className="flex items-center gap-0.5 @3xl:pb-6">
          <h1 className="mr-2">{majuscule(nomMois(mois))}</h1>
          <Fleche icone="chevron-left" nom="Mois précédent" touche="←" disabled={mois <= premier} onClick={() => changer(-1)} />
          <Fleche icone="chevron-right" nom="Mois suivant" touche="→" disabled={estCourant} onClick={() => changer(1)} />
        </div>
        <Annee p={p} mois={mois} enCours={enCours} premier={premier} choisir={setMois} />
      </header>

      <div className="mt-3 grid grid-cols-1 gap-4 @4xl:grid-cols-13 @8xl:grid-cols-18">
        {estCourant ? <Reste p={p} aller={aller} /> : <Bilan stats={stats} />}
        <Jours p={p} mois={mois} flou={flous.has(mois)} aller={aller} />
        <Parti p={p} stats={stats} precedents={precedents} estCourant={estCourant} voirMois={setMois} aller={aller} />
        {estCourant && <Bientot p={p} aller={aller} />}
        <GrosAchats p={p} mois={mois} seul={!estCourant} />
      </div>
    </div>
  );
}

function Fleche({ icone, nom, touche, ...reste }: { icone: NomIcone; nom: string; touche: string; disabled: boolean; onClick: () => void }) {
  return (
    <button {...reste} aria-label={nom} title={`${nom} (${touche})`} className="grid size-9 place-items-center rounded-full text-muted transition-colors enabled:hover:bg-carte enabled:hover:text-ink disabled:opacity-30">
      <Icone nom={icone} taille={15} />
    </button>
  );
}

/** Une barre par mois : on voit les mois chers, on clique pour y aller. */
function Annee({ p, mois, enCours, premier, choisir }: { p: Payload; mois: string; enCours: string; premier: string; choisir: (m: string) => void }) {
  const fin = mois < decalerMois(enCours, -11) ? decalerMois(mois, 11) : enCours;
  const liste = Array.from({ length: 12 }, (_, i) => decalerMois(fin, i - 11)).filter((m) => m >= premier);
  const sorties = (m: string) => p.mois.find((x) => x.mois === m)?.sorties ?? 0;
  if (liste.length < 2) return null;
  return (
    <div className="w-full @3xl:w-auto @3xl:flex-[0_1_600px]">
      <Barres
        key={fin}
        nom="Dépenses de chaque mois"
        hauteur={54}
        large={18}
        barres={liste.map((m) => ({
          cle: m,
          parts: [{ valeur: sorties(m), couleur: m === mois ? "var(--framboise)" : "var(--barre)" }],
          libelle: moisCourt(m).replace(".", ""),
          forte: m === mois,
          chiffree: m === mois,
          choisie: m === mois,
          dire: `${majuscule(nomMois(m))}, ${eurosRonds(sorties(m))}`,
        }))}
        bulle={(m) => (
          <>
            <TitreBulle>{nomMois(m)}</TitreBulle>
            <LigneBulle libelle="Dépensé" valeur={eurosRonds(sorties(m))} />
          </>
        )}
        choisir={choisir}
      />
    </div>
  );
}

/** Le chiffre de l'écran : ce qu'on peut dépenser d'ici la paie, et d'où il sort. */
function Reste({ p, aller }: { p: Payload; aller: Aller }) {
  const { libre } = p;
  const { au, age, sansSolde } = useMemo(() => fiabilite(p), [p]);
  const depense = useMemo(() => rythme(p).courant, [p]);
  const jours = useMemo(() => projection(p), [p]);
  const perime = libre !== null && au !== null && age >= VIEUX;
  const manque = libre !== null && libre.montant < 0;
  const montant = libre ? Math.abs(libre.montant) : depense;
  const intitule = !libre ? "Dépensé ce mois" : perime ? (manque ? "Il allait te manquer" : "Il te restait") : manque ? "Il va te manquer" : "Il te reste";

  return (
    <section className="carte encre @container flex flex-col p-0! @4xl:col-span-5" aria-label={intitule}>
      <div className="px-6 pt-6">
        <div className="flex items-baseline justify-between gap-3 text-[16px] font-medium text-muted">
          {intitule}
          {libre && au !== null && age >= 2 && <span className="text-[13.5px]">solde du {dateCourte(au)}</span>}
        </div>
        <GrosMontant valeur={montant} className={perime ? "text-muted" : manque ? "text-framboise" : ""} />
        {!libre || perime ? (
          <button onClick={() => aller("comptes")} className="bouton-envers petit mt-5">
            {libre ? "Mettre à jour" : "Ajouter mon solde"}
          </button>
        ) : (
          <div className="mt-5 grid grid-cols-2 gap-2.5">
            {!manque && <Fait valeur={eurosRonds(Math.floor(libre.montant / libre.jours))} nom="par jour" />}
            <Fait valeur={compter(libre.jours, "jour")} nom={libre.paie ? "avant la paie" : "à tenir"} />
          </div>
        )}
        {libre && !perime && sansSolde.length > 0 && (
          <button onClick={() => aller("comptes")} className="lien mt-3.5 text-left text-[13.5px]">
            {sansSolde.map((c) => c.nom).join(", ")} : ajouter le solde
          </button>
        )}
      </div>
      <div className="mt-auto pt-3">{libre && !perime && jours.length > 0 && p.resume.echeances.length > 0 ? <Courbe jours={jours} hauteur={132} /> : <div className="h-6" />}</div>
    </section>
  );
}

/** Un mois fini : ce qui est entré, sorti, mis de côté, et ce qu'il en est resté. */
function Bilan({ stats }: { stats: MoisStats }) {
  const reste = stats.entrees - stats.sorties - stats.epargne;
  const max = Math.max(stats.entrees, stats.sorties, stats.epargne, 1);
  const lignes: { nom: string; valeur: number; icone: NomIcone }[] = [
    { nom: "Reçu", valeur: stats.entrees, icone: "arrow-down-box" },
    { nom: "Dépensé", valeur: stats.sorties, icone: "arrow-up-box" },
    { nom: "Mis de côté", valeur: stats.epargne, icone: "piggy-bank" },
  ];
  return (
    <section className="carte encre @container flex flex-col @4xl:col-span-5" aria-label="Bilan du mois">
      <div className="text-[16px] font-medium text-muted">{reste < 0 ? "Il a manqué" : "Il est resté"}</div>
      <GrosMontant valeur={Math.abs(reste)} className={reste < 0 ? "text-framboise" : ""} />
      <ul className="mt-auto flex flex-col gap-4 pt-7">
        {lignes
          .filter((l) => l.valeur > 0)
          .map((l, i) => (
            <li key={l.nom}>
              <div className="flex items-center gap-2.5">
                <Icone nom={l.icone} taille={17} className="text-muted" />
                <span className="flex-1">{l.nom}</span>
                <b className="font-bold">{eurosRonds(l.valeur)}</b>
              </div>
              <span className="mt-1.5 block h-2 rounded-full bg-piste">
                <span className="pousse-large block h-full rounded-full bg-current" style={{ width: `${(l.valeur / max) * 100}%`, "--i": i * 80 } as React.CSSProperties} />
              </span>
            </li>
          ))}
      </ul>
    </section>
  );
}

/** Chaque jour du mois en barre. Les prélèvements n'y sont pas : ils écraseraient tout le reste. */
function Jours({ p, mois, flou, aller }: { p: Payload; mois: string; flou: boolean; aller: Aller }) {
  const [ref, { hauteur }] = useTaille<HTMLDivElement>();
  const jours = useMemo(() => parJour(p), [p]);
  const auj = p.aujourd_hui;
  const n = new Date(Number(mois.slice(0, 4)), Number(mois.slice(5, 7)), 0).getDate();
  const dates = Array.from({ length: n }, (_, i) => `${mois}-${String(i + 1).padStart(2, "0")}`);
  const passes = dates.filter((d) => d <= auj);
  const total = passes.reduce((s, d) => s + (jours.get(d)?.montant ?? 0), 0);
  const plusCher = passes.reduce((m, d) => ((jours.get(d)?.montant ?? 0) > (jours.get(m)?.montant ?? 0) ? d : m), passes[0] ?? "");
  const cejour = moisDe(auj) === mois ? Number(auj.slice(8)) : 0;
  return (
    <Carte titre="Achats par jour" className="@4xl:col-span-8" aide={total > 0 && !flou ? <Moyenne valeur={total / passes.length} /> : undefined}>
      {flou ? (
        <Rien icone="card">Ta banque n'a donné que le total de la carte.</Rien>
      ) : total === 0 ? (
        <Rien icone="calendar">Rien dépensé pour l'instant.</Rien>
      ) : (
        <div ref={ref} className="relative mt-3 min-h-[212px] flex-1">
          <Barres
            key={mois}
            className="absolute inset-x-0 bottom-0"
            nom="Achats de chaque jour"
            hauteur={Math.max(hauteur - 50, 100)}
            moyenne={total / passes.length}
            barres={dates.map((d, i) => {
              const j = jours.get(d);
              const x = i + 1;
              const repere = x === 1 || (x % 5 === 0 && x !== n - 1);
              return {
                cle: d,
                parts: [{ valeur: j?.montant ?? 0, couleur: x === cejour ? "var(--framboise)" : "var(--ink)" }],
                libelle: x === cejour || (repere && (cejour === 0 || Math.abs(x - cejour) > 1)) ? String(x) : undefined,
                forte: x === cejour,
                chiffree: d === plusCher,
                creuse: d > auj,
                dire: `${dateLongue(d)}, ${j ? euros(j.montant) : d > auj ? "à venir" : "rien dépensé"}`,
              };
            })}
            bulle={(d) => {
              const j = jours.get(d);
              return (
                <>
                  <TitreBulle>{dateLongue(d)}</TitreBulle>
                  {j ? (
                    <>
                      {j.ops.length > 1 && <LigneBulle libelle={compter(j.ops.length, "achat")} valeur={euros(j.montant)} />}
                      {[...j.ops]
                        .sort((a, b) => a.montant - b.montant)
                        .slice(0, 4)
                        .map((o) => (
                          <LigneBulle key={o.id} libelle={nomDe(o)} valeur={euros(-o.montant)} />
                        ))}
                    </>
                  ) : (
                    <div className="mt-0.5 opacity-70">{d > auj ? "À venir" : "Rien dépensé"}</div>
                  )}
                </>
              );
            }}
            choisir={(jour) => aller("operations", { jour })}
          />
        </div>
      )}
    </Carte>
  );
}

interface PropsParti {
  p: Payload;
  stats: MoisStats;
  precedents: MoisStats[];
  estCourant: boolean;
  voirMois: (mois: string) => void;
  aller: Aller;
}

function Parti({ p, stats, precedents, estCourant, voirMois, aller }: PropsParti) {
  const [vue, setVue] = useState<string | null>(null);
  const mois = stats.mois;
  const depuis = p.categories_depuis;
  const comparables = depuis ? precedents.filter((m) => m.mois >= depuis) : precedents;
  const ry = useMemo(() => rythme(p), [p]);
  const total = estCourant ? ry.courant : stats.sorties;
  const habituel = estCourant ? ry.habituel : precedents.length ? precedents.reduce((s, m) => s + m.sorties, 0) / precedents.length : null;
  const ecart = habituel ? Math.round(total - habituel) : 0;

  const toutes = stats.categories.filter((c) => c.montant > 0).map((c) => ({ ...c, habituel: moyenneCategorie(comparables, c.nom) }));
  const lignes = toutes.length > LIGNES ? toutes.slice(0, LIGNES - 1) : toutes;
  const autres = toutes.slice(lignes.length).reduce((s, c) => s + c.montant, 0);
  const t = teintes(lignes.map((c) => c.nom));
  const max = Math.max(1, ...lignes.map((c) => Math.max(c.montant, c.habituel)));
  const ouvrir = (c: string) => (c === A_CLASSER ? aller("operations", { ranger: true }) : aller("operations", { mois, categorie: c }));
  const dernier = p.operations.reduce((f, o) => (o.depense > f && o.depense <= p.aujourd_hui ? o.depense : f), "");

  if (!toutes.length) {
    return (
      <Carte titre="Où c'est parti" className="@4xl:col-span-8 @8xl:col-span-13">
        <Rien icone="pie">
          {dernier && moisDe(dernier) < mois ? (
            <>
              Tes comptes s'arrêtent au {jourMois(dernier)}.{" "}
              <button onClick={() => voirMois(moisDe(dernier))} className="lien text-ink">
                Voir {nomMois(moisDe(dernier)).split(" ")[0]}
              </button>
            </>
          ) : (
            "Aucune dépense ce mois-là."
          )}
        </Rien>
      </Carte>
    );
  }
  const parts = [...lignes.map((c) => ({ nom: c.nom, valeur: c.montant, couleur: couleur(t.get(c.nom)!) })), ...(autres > 0 ? [{ nom: AUTRES, valeur: autres, couleur: "var(--barre)" }] : [])];
  return (
    <Carte titre="Où c'est parti" className="@4xl:col-span-8 @8xl:col-span-13" aide={comparables.length > 0 ? <Repere /> : undefined}>
      <div className="mt-4 flex flex-col items-center gap-x-8 gap-y-6 @lg:flex-row" onPointerLeave={() => setVue(null)}>
        <Anneau parts={parts} taille={212} vue={vue} survoler={setVue} dire={`Dépensé : ${parts.map((x) => `${x.nom} ${eurosRonds(x.valeur)}`).join(", ")}`}>
          <div>
            <div className="text-[29px] leading-none font-bold tracking-[-0.035em]">{eurosRonds(vue ? (parts.find((x) => x.nom === vue)?.valeur ?? total) : total)}</div>
            <div className={`mt-1.5 text-[13.5px] font-medium ${!vue && habituel && ecart > 0.1 * habituel ? "text-framboise" : "text-muted"}`}>
              {vue ? nomCourt(vue) : ecart === 0 ? "dépensés" : `${eurosRonds(Math.abs(ecart))} de ${ecart > 0 ? "plus" : "moins"}`}
            </div>
          </div>
        </Anneau>
        <ul className="-my-1 w-full min-w-0 flex-1">
          {lignes.map((c, i) => (
            <li key={c.nom}>
              <button
                onClick={() => ouvrir(c.nom)}
                onPointerEnter={() => setVue(c.nom)}
                className="rangee -mx-2.5 flex w-[calc(100%+20px)] items-center gap-3 px-2.5 py-[5px] text-left"
                title={c.habituel > 0 ? `${c.nom} : ${eurosRonds(c.habituel)} d'habitude` : c.nom}
              >
                <Rond categorie={c.nom} teinte={t.get(c.nom)} taille={34} />
                <span className="min-w-0 flex-1">
                  <span className="flex items-baseline justify-between gap-3">
                    <span className="truncate font-medium">{nomCourt(c.nom)}</span>
                    <b className="font-bold">{eurosRonds(c.montant)}</b>
                  </span>
                  <Jauge valeur={c.montant} habituel={c.habituel} max={max} couleur={couleur(t.get(c.nom)!)} retard={i * 45} />
                </span>
              </button>
            </li>
          ))}
          {autres > 0 && (
            <li>
              <button onClick={() => aller("depenses")} onPointerEnter={() => setVue(AUTRES)} className="rangee -mx-2.5 flex w-[calc(100%+20px)] items-center gap-3 px-2.5 py-[5px] text-left text-muted">
                <span className="rond size-[34px] bg-piste">
                  <Icone nom="grid" taille={15} />
                </span>
                <span className="flex-1">{compter(toutes.length - lignes.length, "autre")}</span>
                <span className="font-semibold">{eurosRonds(autres)}</span>
              </button>
            </li>
          )}
        </ul>
      </div>
      {depuis && mois < depuis && <p className="mt-4 text-[13.5px] text-muted">Le détail de la carte commence en {nomMois(depuis)}.</p>}
    </Carte>
  );
}

const Repere = () => (
  <span className="flex items-center gap-2">
    <span className="h-3.5 w-[3px] rounded-full bg-ink" />
    d'habitude
  </span>
);

function Bientot({ p, aller }: { p: Payload; aller: Aller }) {
  const { echeances } = p.resume;
  return (
    <Carte
      titre="Bientôt"
      className="@4xl:col-span-5 @8xl:col-start-14 @8xl:row-start-1"
      aide={
        echeances.length > 0 && (
          <button onClick={() => aller("abonnements")} className="lien">
            Tout voir
          </button>
        )
      }
    >
      {echeances.length === 0 ? (
        <Rien icone="clock">Un prélèvement ou une paie apparaît ici après trois mois de suite.</Rien>
      ) : (
        <ul className="mt-2.5 flex flex-1 flex-col justify-between">
          {echeances.slice(0, 6).map((e, i) => (
            <Rangee key={i} rond={<Rond nom={e.libelle} categorie={e.categorie} taille={38} />} nom={nomEcheance(e)} sous={e.jours <= 14 ? dans(e.jours) : dateCourte(e.date)} aide={dateLongue(e.date)}>
              <span title={e.estime ? "Estimé d'après les trois derniers mois" : `${e.categorie === CARTE_SANS_DETAIL ? "Achats déjà faits : " : ""}${euros(e.montant)}`}>
                {e.estime ? "≈ " : ""}
                {e.montant > 0 ? "+" : ""}
                {eurosRonds(e.montant)}
              </span>
            </Rangee>
          ))}
        </ul>
      )}
    </Carte>
  );
}

/** À côté de « Bientôt » si l'écran est assez large ; seul pour un mois passé. */
function GrosAchats({ p, mois, seul }: { p: Payload; mois: string; seul: boolean }) {
  const achats = plusGrossesSorties(p, mois, 6);
  if (!achats.length) return null;
  return (
    <Carte titre="Le plus cher" className={`@4xl:col-span-5 ${seul ? "" : "@4xl:hidden @8xl:flex"}`}>
      <ul className="mt-2.5 flex flex-1 flex-col justify-between">
        {achats.map((o) => (
          <Rangee key={o.id} rond={<Rond nom={o.marchand} categorie={o.categorie} taille={38} />} nom={nomDe(o)} sous={dateCourte(o.depense)} aide={o.libelle}>
            {eurosRonds(-o.montant)}
          </Rangee>
        ))}
      </ul>
    </Carte>
  );
}
