// Abonnements : ce qui part chaque mois en un chiffre, posé sur un calendrier avec le logo de chacun ; ce qui cloche
// (prélevé alors qu'il est résilié, ou à un autre prix) ; puis les listes. La liste vit dans abonnements.csv, relu au
// retour dans l'app.
import { type KeyboardEvent, type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { aLaSouris, Bulle, LigneBulle, TitreBulle } from "../components/Bulle";
import { Carte, Fait, GrosMontant, Rangee, Rien } from "../components/Carte";
import { Champ } from "../components/Champ";
import { Feuille } from "../components/Feuille";
import { Icone } from "../components/Icone";
import { Attente } from "../components/Symbole";
import { Oubli, type Retrait } from "../components/Oubli";
import { Rond } from "../components/Rond";
import { Segments } from "../components/Segments";
import { type Abonnement, changerLigne, type Lecture, lireAbonnements, lireMontant, parMois, rapprocher, somme, statut } from "../lib/abonnements";
import { CARTE_SANS_DETAIL, couleur, estFlou, nomCourt, teintes } from "../lib/categories";
import { chargerAbonnements, enregistrerAbonnements, messageErreur } from "../lib/donnees";
import { compter, dateCourte, dateLongue, enPhrase, euros, eurosRonds, joursEntre, majuscule, nomMois } from "../lib/format";
import { useTaille } from "../lib/useTaille";
import type { Payload, Recurrent } from "../types";

/** Jours pendant lesquels un abonnement arrêté reste affiché. */
const RECENT = 92;
const NOMS_MOIS = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
const VIDE: Abonnement = { nom: "", montant: 0, rythme: "mois", jour: null, mois: null, categorie: "Abonnements", debut: null, fin: null, note: "" };

const parPrix = (x: Abonnement, y: Abonnement) => parMois(y) - parMois(x) || x.nom.localeCompare(y.nom, "fr");
const depuis = (r: Recurrent): Abonnement => ({ ...VIDE, nom: r.nom, montant: r.montant, jour: Number(r.dernier.slice(8, 10)), categorie: estFlou(r.categorie) ? "Abonnements" : r.categorie });

const CLE_IGNORES = "maille.recurrents-ignores";
const lireIgnores = (): string[] => {
  try {
    return JSON.parse(localStorage.getItem(CLE_IGNORES) ?? "[]");
  } catch {
    return [];
  }
};

type Etat = { statut: "chargement" } | { statut: "erreur"; message: string } | { statut: "pret"; lecture: Lecture };
/** `nom` null : une nouvelle ligne ; `a` null : la ligne est retirée. */
type Changer = (nom: string | null, a: Abonnement | null) => Promise<void>;

export function Abonnements({ p }: { p: Payload }) {
  const auj = p.aujourd_hui;
  const [etat, setEtat] = useState<Etat>({ statut: "chargement" });
  const [fiche, setFiche] = useState<{ nom: string | null; a: Abonnement } | null>(null);
  const [ignores, setIgnores] = useState(lireIgnores);
  const [oubli, setOubli] = useState<Retrait | null>(null);

  const relire = useCallback(async () => {
    try {
      setEtat({ statut: "pret", lecture: lireAbonnements((await chargerAbonnements()) ?? "") });
    } catch (e) {
      setEtat({ statut: "erreur", message: messageErreur(e) });
    }
  }, []);
  useEffect(() => {
    void relire();
    const retour = () => void relire();
    window.addEventListener("focus", retour);
    return () => window.removeEventListener("focus", retour);
  }, [relire]);

  // le fichier est relu juste avant d'écrire : il a pu changer ailleurs depuis l'affichage
  const changer: Changer = async (nom, a) => {
    const texte = changerLigne((await chargerAbonnements()) ?? "", nom, a);
    if (texte === null) throw new Error(`« ${nom} » n'est plus dans la liste. Ferme cette fiche et recommence.`);
    await enregistrerAbonnements(texte);
    const avant = etat.statut === "pret" ? etat.lecture.abonnements.find((x) => x.nom === nom) : undefined;
    const annuler = () => void changer(null, avant!).catch((e) => setOubli({ mot: messageErreur(e), annuler }));
    setOubli(a === null && avant ? { mot: `${avant.nom} est retiré de la liste.`, annuler } : null);
    setEtat({ statut: "pret", lecture: lireAbonnements(texte) });
  };

  if (etat.statut === "chargement") return <Attente className="ecran pt-24" />;

  const entete = (
    <header className="flex flex-wrap items-center justify-between gap-4">
      <h1>Abonnements</h1>
      {etat.statut === "pret" && (
        <button onClick={() => setFiche({ nom: null, a: VIDE })} aria-label="Ajouter un abonnement" className="bouton">
          <Icone nom="add" taille={16} />
          Ajouter
        </button>
      )}
    </header>
  );
  if (etat.statut === "erreur") {
    return (
      <div className="ecran">
        {entete}
        <div role="alert" className="carte mt-5 grid min-h-72">
          <Rien icone="alert-circle">{etat.message}</Rien>
        </div>
      </div>
    );
  }

  const liste = etat.lecture.abonnements;
  const enCours = liste.filter((a) => statut(a, auj) === "en_cours").sort(parPrix);
  const mensuels = enCours.filter((a) => a.rythme === "mois");
  const annuels = enCours.filter((a) => a.rythme === "an");
  const bientot = liste.filter((a) => statut(a, auj) === "bientot").sort((x, y) => x.debut!.localeCompare(y.debut!));
  const arretes = liste.filter((a) => statut(a, auj) === "arrete" && joursEntre(a.fin!, auj) <= RECENT).sort((x, y) => y.fin!.localeCompare(x.fin!));
  const vus = p.recurrents.filter((r) => r.categorie !== CARTE_SANS_DETAIL);
  const { nouveaux, encorePreleves, prixChanges } = rapprocher(liste, vus, auj);
  const proposes = nouveaux.filter((r) => !ignores.includes(r.nom));

  async function ajouter(l: Recurrent[]) {
    let texte: string | null = (await chargerAbonnements()) ?? "";
    for (const r of l) texte = changerLigne(texte ?? "", null, depuis(r));
    await enregistrerAbonnements(texte ?? "");
    await relire();
  }

  function retenirIgnores(suite: string[]) {
    setIgnores(suite);
    localStorage.setItem(CLE_IGNORES, JSON.stringify(suite));
  }
  function ignorer(nom: string) {
    retenirIgnores([...ignores, nom]);
    setOubli({
      mot: `${nom} ne sera plus proposé.`,
      annuler: () => {
        retenirIgnores(ignores);
        setOubli(null);
      },
    });
  }

  const ouvrir = (a: Abonnement) => setFiche({ nom: a.nom, a });
  const liste1 = (a: Abonnement, className?: string) => <Ligne key={a.nom} a={a} auj={auj} ouvrir={() => ouvrir(a)} className={className} />;

  return (
    <div className="ecran">
      {entete}
      <Oubli quoi={oubli} />

      {liste.length === 0 && proposes.length === 0 && (
        <div className="carte mt-5 grid min-h-80">
          <Rien icone="calendar">Un prélèvement qui revient trois mois de suite apparaît ici tout seul.</Rien>
        </div>
      )}

      <div className="mt-5 grid grid-cols-1 items-start gap-4 @4xl:grid-cols-13">
        {enCours.length > 0 && (
          <div className="flex flex-col gap-4 self-stretch @4xl:col-span-5">
            <Total enCours={enCours} auj={auj} />
            {(encorePreleves.length > 0 || prixChanges.length > 0) && (
              <Carte titre="À regarder">
                <ul className="mt-2">
                  {encorePreleves.map(({ a, r }) => (
                    <Rangee
                      key={`e${a.nom}`}
                      rond={<Rond nom={a.nom} categorie={a.categorie} taille={38} />}
                      nom={a.nom}
                      sous={`${euros(r.montant)} malgré l'arrêt`}
                      aide={`Marqué résilié, mais prélevé le ${dateLongue(r.dernier)}`}
                      actions={
                        <button className="bouton-creux petit" onClick={() => void changer(a.nom, { ...a, fin: null })}>
                          Le garder
                        </button>
                      }
                    />
                  ))}
                  {prixChanges.map(({ a, r }) => (
                    <Rangee
                      key={`p${a.nom}`}
                      rond={<Rond nom={a.nom} categorie={a.categorie} taille={38} />}
                      nom={a.nom}
                      sous={`${euros(Math.abs(r.montant - a.montant))} de ${r.montant > a.montant ? "plus" : "moins"} par mois`}
                      aide={`${euros(a.montant)} avant, ${euros(r.montant)} maintenant`}
                      actions={
                        <button className="bouton-creux petit" onClick={() => void changer(a.nom, { ...a, montant: r.montant })}>
                          Noter {euros(r.montant)}
                        </button>
                      }
                    />
                  ))}
                </ul>
              </Carte>
            )}
          </div>
        )}
        {mensuels.some((a) => a.jour) && <Calendrier auj={auj} liste={enCours} ouvrir={ouvrir} />}

        {(mensuels.length > 0 || annuels.length > 0) && (
          <div className="flex flex-col gap-4 @4xl:col-span-8">
            {mensuels.length > 0 && (
              <Carte titre="Chaque mois" aide={<b className="text-[15.5px] font-bold text-ink">{euros(somme(mensuels))}</b>}>
                <ul className="mt-2 gap-x-10 @lg:columns-2">{mensuels.map((a) => liste1(a, "break-inside-avoid"))}</ul>
              </Carte>
            )}
            {annuels.length > 0 && (
              <Carte titre="Chaque année" aide={<b className="text-[15.5px] font-bold text-ink">{euros(annuels.reduce((s, a) => s + a.montant, 0))}</b>}>
                <ul className="mt-2 gap-x-10 @lg:columns-2">{annuels.map((a) => liste1(a, "break-inside-avoid"))}</ul>
              </Carte>
            )}
          </div>
        )}
        {(proposes.length > 0 || bientot.length > 0 || arretes.length > 0) && (
          <div className={`flex flex-col gap-4 ${liste.length ? "@4xl:col-span-5" : "@4xl:col-span-13"}`}>
            {proposes.length > 0 && (
              <Carte
                titre="Repérés"
                aide={
                  proposes.length > 1 && (
                    <button onClick={() => void ajouter(proposes)} className="lien">
                      Tout ajouter
                    </button>
                  )
                }
              >
                <ul className={`mt-2 gap-x-10 ${liste.length ? "" : "@lg:columns-2"}`}>
                  {proposes.map((r) => (
                    <Rangee
                      key={r.nom + r.montant}
                      className="break-inside-avoid"
                      rond={<Rond nom={r.nom} categorie={r.categorie} taille={38} />}
                      nom={r.nom}
                      sous={`Le ${leJour(Number(r.dernier.slice(8, 10)))}`}
                      actions={
                        <span className="flex gap-1">
                          <button onClick={() => void ajouter([r])} aria-label={`Ajouter ${r.nom}`} title="Ajouter" className="grid size-[34px] place-items-center rounded-full bg-creux transition-colors hover:bg-piste">
                            <Icone nom="add" taille={15} />
                          </button>
                          <button onClick={() => ignorer(r.nom)} aria-label={`Ignorer ${r.nom}`} title="Ignorer" className="grid size-[34px] place-items-center rounded-full text-muted transition-colors hover:bg-creux hover:text-ink">
                            <Icone nom="cross" taille={12} />
                          </button>
                        </span>
                      }
                    >
                      {euros(r.montant)}
                    </Rangee>
                  ))}
                </ul>
              </Carte>
            )}
            {bientot.length > 0 && (
              <Carte titre="Bientôt">
                <ul className="mt-2">{bientot.map((a) => liste1(a))}</ul>
              </Carte>
            )}
            {arretes.length > 0 && (
              <Carte titre="Arrêtés" aide={<b className="text-[15.5px] font-bold text-ink">{euros(-somme(arretes))}</b>}>
                <ul className="mt-2">{arretes.map((a) => liste1(a))}</ul>
              </Carte>
            )}
          </div>
        )}
      </div>

      {etat.lecture.ignorees.length > 0 && <p className="mt-4 text-[14px] text-framboise">Illisible dans abonnements.csv (prix ou rythme) : {enPhrase(etat.lecture.ignorees)}.</p>}

      {fiche && <Fiche nom={fiche.nom} depart={fiche.a} auj={auj} categories={p.categories} changer={changer} fermer={() => setFiche(null)} />}
    </div>
  );
}

const leJour = (n: number) => (n === 1 ? "1er" : String(n));
const dernierJour = (mois: string) => new Date(Number(mois.slice(0, 4)), Number(mois.slice(5, 7)), 0).getDate();

/** Le jour où il part dans un mois donné ; null s'il n'y part pas, ou si on ne sait pas. */
function jourDans(a: Abonnement, mois: string) {
  if (!a.jour || (a.rythme === "an" && a.mois !== Number(mois.slice(5, 7)))) return null;
  const jour = Math.min(a.jour, dernierJour(mois));
  const date = `${mois}-${String(jour).padStart(2, "0")}`;
  return a.montant === 0 || (a.debut && date < a.debut) || (a.fin && date >= a.fin) ? null : jour;
}

const PARTS = 4;

/** Le chiffre de l'écran, et de quoi il est fait. */
function Total({ enCours, auj }: { enCours: Abonnement[]; auj: string }) {
  const total = somme(enCours);
  const mois = auj.slice(0, 7);
  const aVenir = enCours.filter((a) => (jourDans(a, mois) ?? 0) > Number(auj.slice(8))).reduce((s, a) => s + a.montant, 0);
  const cats = [...enCours.reduce((m, a) => m.set(a.categorie, (m.get(a.categorie) ?? 0) + parMois(a)), new Map<string, number>())].sort((x, y) => y[1] - x[1]);
  const montrees = cats.length > PARTS ? cats.slice(0, PARTS - 1) : cats;
  const autres = cats.slice(montrees.length).reduce((s, [, v]) => s + v, 0);
  const t = teintes(montrees.map(([c]) => c));
  return (
    <section className="carte encre @container flex flex-1 flex-col" aria-label="Total des abonnements">
      <div className="text-[16px] font-medium text-muted">Par mois</div>
      <GrosMontant valeur={total} />
      <div className="mt-5 grid grid-cols-2 gap-2.5">
        <Fait valeur={eurosRonds(total * 12)} nom="par an" />
        <Fait valeur={eurosRonds(aVenir)} nom="encore ce mois" />
      </div>
      <Segments
        className="mt-auto pt-6"
        dire={cats.map(([c, v]) => `${c}, ${eurosRonds(v)}`).join(" ; ")}
        parts={[...montrees.map(([c, v]) => ({ nom: nomCourt(c), valeur: v, couleur: couleur(t.get(c)!) })), { nom: "Autres", valeur: autres, couleur: "var(--barre)" }]}
      />
    </section>
  );
}

/** Le mois en cours, chaque logo posé sur son jour. Un seul arrêt de tabulation, puis les flèches. */
function Calendrier({ auj, liste, ouvrir }: { auj: string; liste: Abonnement[]; ouvrir: (a: Abonnement) => void }) {
  const [ref, { largeur }] = useTaille<HTMLDivElement>();
  const [vue, setVue] = useState<{ jour: number; x: number; y: number } | null>(null);
  const [arret, setArret] = useState(0);
  const mois = auj.slice(0, 7);
  const cejour = Number(auj.slice(8));
  const vides = (new Date(`${mois}-01T12:00:00`).getDay() + 6) % 7;
  const parJour = new Map<number, Abonnement[]>();
  for (const a of liste) {
    const j = jourDans(a, mois);
    if (j) parJour.set(j, [...(parJour.get(j) ?? []), a]);
  }
  const ordre = [...parJour.entries()].sort((a, b) => a[0] - b[0]).flatMap(([, l]) => l.map((a) => a.nom));

  function touche(e: KeyboardEvent) {
    const i = { ArrowLeft: arret - 1, ArrowRight: arret + 1, Home: 0, End: ordre.length - 1 }[e.key];
    if (i === undefined) return;
    e.preventDefault();
    ref.current?.querySelectorAll<HTMLElement>("[data-logo]")[Math.min(Math.max(i, 0), ordre.length - 1)]?.focus();
  }
  const montrer = (jour: number, case_: HTMLElement) => setVue({ jour, x: case_.offsetLeft + case_.offsetWidth / 2, y: case_.offsetTop + case_.offsetHeight / 2 });

  return (
    <Carte titre={majuscule(nomMois(mois))} aide={compter(ordre.length, "prélèvement")} className="self-stretch @4xl:col-span-8">
      <div ref={ref} role="group" aria-label="Calendrier des prélèvements" className="relative mt-4 grid flex-1 auto-rows-[minmax(58px,1fr)] grid-cols-7 grid-rows-[auto] gap-1.5" onKeyDown={touche} onPointerLeave={aLaSouris(() => setVue(null))}>
        {["L", "M", "M", "J", "V", "S", "D"].map((j, i) => (
          <span key={i} aria-hidden className="pb-0.5 text-center text-[12.5px] font-medium text-muted">
            {j}
          </span>
        ))}
        {Array.from({ length: dernierJour(mois) }, (_, i) => {
          const jour = i + 1;
          const ici = parJour.get(jour) ?? [];
          const passe = jour < cejour;
          const montres = ici.length > 3 ? ici.slice(0, 2) : ici;
          return (
            <div
              key={jour}
              data-jour
              style={i === 0 ? { gridColumnStart: vides + 1 } : undefined}
              onPointerEnter={(e) => (ici.length ? montrer(jour, e.currentTarget) : setVue(null))}
              className={`flex min-w-0 flex-col items-center justify-between rounded-[14px] px-1 pt-1 pb-1.5 ${ici.length ? "bg-creux" : ""} ${jour === cejour ? "shadow-[inset_0_0_0_2px_var(--framboise)]" : ""}`}
            >
              <span aria-hidden className={`text-[12px] leading-4 ${jour === cejour ? "font-bold text-framboise" : ici.length ? "font-semibold" : "text-muted"} ${passe && ici.length ? "opacity-60" : ""}`}>
                {jour}
              </span>
              <span className={`flex max-w-full justify-center gap-[3px] ${passe ? "opacity-45" : ""}`}>
                {montres.map((a) => {
                  const k = ordre.indexOf(a.nom);
                  return (
                    <button
                      key={a.nom}
                      data-logo
                      tabIndex={k === arret ? 0 : -1}
                      onClick={() => ouvrir(a)}
                      onFocus={(e) => {
                        setArret(k);
                        if (e.currentTarget.matches(":focus-visible")) montrer(jour, e.currentTarget.closest<HTMLElement>("[data-jour]")!);
                      }}
                      onBlur={() => setVue(null)}
                      aria-label={`${a.nom}, ${euros(a.montant)}, le ${leJour(jour)}`}
                      className="flex min-w-0 rounded-full"
                    >
                      <Rond nom={a.nom} categorie={a.categorie} taille={montres.length > 1 ? (largeur > 480 ? 26 : 18) : 30} />
                    </button>
                  );
                })}
                {ici.length > montres.length && <span className="self-center text-[12px] font-semibold">+{ici.length - montres.length}</span>}
              </span>
            </div>
          );
        })}
        {vue && (
          <Bulle x={vue.x} y={vue.y} largeur={largeur} fermer={() => setVue(null)}>
            <TitreBulle>{dateLongue(`${mois}-${String(vue.jour).padStart(2, "0")}`)}</TitreBulle>
            {(parJour.get(vue.jour) ?? []).map((a) => (
              <LigneBulle key={a.nom} libelle={a.nom} valeur={euros(a.montant)} />
            ))}
          </Bulle>
        )}
      </div>
    </Carte>
  );
}

function Ligne({ a, auj, ouvrir, className }: { a: Abonnement; auj: string; ouvrir: () => void; className?: string }) {
  const s = statut(a, auj);
  const quand =
    s === "arrete"
      ? `depuis le ${dateCourte(a.fin!)}`
      : s === "bientot"
        ? `dès le ${dateCourte(a.debut!)}`
        : a.rythme === "an"
          ? a.mois
            ? `en ${NOMS_MOIS[a.mois - 1]}`
            : ""
          : a.jour
            ? `le ${leJour(a.jour)}`
            : "";
  const sous: ReactNode = [quand, s !== "arrete" && a.fin ? `jusqu'au ${dateCourte(a.fin)}` : "", a.note].filter(Boolean).join(", ") || "jour à préciser";
  return (
    <Rangee rond={<Rond nom={a.nom} categorie={a.categorie} taille={38} className={s === "arrete" ? "opacity-45" : ""} />} nom={a.nom} sous={<span className="block truncate first-letter:uppercase">{sous}</span>} aide={a.note || undefined} ouvrir={ouvrir} className={className}>
      <span className={s === "arrete" ? "font-medium text-muted line-through" : ""}>{a.montant === 0 ? "Gratuit" : euros(a.montant)}</span>
    </Rangee>
  );
}

function Fiche({ nom, depart, auj, categories, changer, fermer }: { nom: string | null; depart: Abonnement; auj: string; categories: string[]; changer: Changer; fermer: () => void }) {
  const [a, setA] = useState(depart);
  const [montant, setMontant] = useState(depart.nom ? String(depart.montant).replace(".", ",") : "");
  const [erreur, setErreur] = useState<string | null>(null);
  const [envoi, setEnvoi] = useState(false);
  const [essaye, setEssaye] = useState(false);
  const formulaire = useRef<HTMLFormElement>(null);
  const arrete = statut(depart, auj) === "arrete";
  const maj = (x: Partial<Abonnement>) => setA({ ...a, ...x });
  const valeur = lireMontant(montant);
  const manques = { nom: a.nom.trim() === "" ? "Donne-lui un nom." : null, prix: Number.isFinite(valeur) && valeur >= 0 ? null : "Écris le prix en chiffres : 9,99." };

  async function envoyer(suite: Abonnement | null) {
    if (suite && (manques.nom || manques.prix)) {
      setEssaye(true);
      formulaire.current?.querySelector<HTMLInputElement>(manques.nom ? "[name=nom]" : "[name=prix]")?.focus();
      return;
    }
    setEnvoi(true);
    setErreur(null);
    try {
      await changer(nom, suite);
      fermer();
    } catch (e) {
      setErreur(messageErreur(e));
      setEnvoi(false);
    }
  }
  const saisi = { ...a, nom: a.nom.trim(), montant: valeur };

  return (
    <Feuille titre={nom ?? "Ajouter un abonnement"} fermer={fermer}>
      <form
        ref={formulaire}
        noValidate
        className="flex flex-col gap-5"
        onSubmit={(e) => {
          e.preventDefault();
          void envoyer(saisi);
        }}
      >
        <div className="grid grid-cols-2 gap-x-3 gap-y-4 @lg:grid-cols-6">
          <Champ nom="Nom" large="col-span-2 @lg:col-span-4" manque={essaye ? manques.nom : null}>
            <input name="nom" autoFocus={!nom} required aria-invalid={essaye && !!manques.nom} value={a.nom} onChange={(e) => maj({ nom: e.target.value })} placeholder="Musique, salle de sport…" className="champ" />
          </Champ>
          <Champ nom="Prix" large="col-span-1 @lg:col-span-2" manque={essaye ? manques.prix : null}>
            <input name="prix" required aria-invalid={essaye && !!manques.prix} inputMode="decimal" value={montant} onChange={(e) => setMontant(e.target.value)} placeholder="9,99" className="champ" />
          </Champ>
          <Champ nom="Payé" large="col-span-1 @lg:col-span-2">
            <select value={a.rythme} onChange={(e) => maj({ rythme: e.target.value as Abonnement["rythme"] })} className="champ">
              <option value="mois">Chaque mois</option>
              <option value="an">Chaque année</option>
            </select>
          </Champ>
          <Champ nom="Le" large={a.rythme === "an" ? "col-span-1 @lg:col-span-2" : "col-span-1 @lg:col-span-4"}>
            <select value={a.jour ?? ""} onChange={(e) => maj({ jour: Number(e.target.value) || null })} className="champ">
              <option value="">Je ne sais pas</option>
              {Array.from({ length: 31 }, (_, i) => (
                <option key={i} value={i + 1}>
                  {i === 0 ? "1er" : i + 1}
                </option>
              ))}
            </select>
          </Champ>
          {a.rythme === "an" && (
            <Champ nom="En" large="col-span-1 @lg:col-span-2">
              <select value={a.mois ?? ""} onChange={(e) => maj({ mois: Number(e.target.value) || null })} className="champ">
                <option value="">Je ne sais pas</option>
                {NOMS_MOIS.map((m, i) => (
                  <option key={m} value={i + 1}>
                    {majuscule(m)}
                  </option>
                ))}
              </select>
            </Champ>
          )}
          <Champ nom="Catégorie" large="col-span-2 @lg:col-span-6">
            <select value={a.categorie} onChange={(e) => maj({ categorie: e.target.value })} className="champ">
              {[...new Set([a.categorie, ...categories])].map((c) => (
                <option key={c}>{c}</option>
              ))}
            </select>
          </Champ>
          <Champ nom="Note" large="col-span-2 @lg:col-span-6">
            <input value={a.note} onChange={(e) => maj({ note: e.target.value })} placeholder="Fin d'essai, à résilier…" className="champ" />
          </Champ>
        </div>
        {erreur && (
          <p role="alert" className="text-[14.5px] text-framboise">
            {erreur}
          </p>
        )}
        <div className="flex flex-wrap items-center gap-x-5 gap-y-3">
          <button type="submit" disabled={envoi} className="bouton">
            {nom ? "Enregistrer" : "Ajouter"}
          </button>
          {nom && (
            <>
              <button type="button" disabled={envoi} onClick={() => void envoyer({ ...saisi, fin: arrete ? null : auj })} className="bouton-creux">
                {arrete ? "Réactiver" : "Marquer résilié"}
              </button>
              <button type="button" disabled={envoi} onClick={() => void envoyer(null)} className="lien ml-auto text-[14.5px]">
                Retirer de la liste
              </button>
            </>
          )}
        </div>
        {nom && !arrete && <p className="-mt-1 text-[14px] text-muted">Résilie d'abord chez eux : Maille te dira s'ils prélèvent encore.</p>}
      </form>
    </Feuille>
  );
}
