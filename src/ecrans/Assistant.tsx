// Assistant : à droite, ce que Maille trouve seule (de l'argent à récupérer, deux repères) ; à gauche, une discussion avec
// Claude, qui ne reçoit que des totaux. Deux façons d'avoir Claude : le sien (Maille s'y ajoute) ou une clé API ici.
// États de la discussion : chargement, sans accès, illisible, vide, réponse en cours, échec, arrêt (la question revient).
import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Aller } from "../App";
import { Carte, GrosMontant } from "../components/Carte";
import { Copier } from "../components/Copier";
import { Feuille } from "../components/Feuille";
import { Icone } from "../components/Icone";
import type { NomIcone } from "../components/icones";
import { Markdown, ouvrirLien } from "../components/Markdown";
import { Rond } from "../components/Rond";
import { Attente } from "../components/Symbole";
import { type Abonnement, lireAbonnements } from "../lib/abonnements";
import {
  ajouterAClaude,
  arreter,
  type ClaudeLocal,
  claudeLocal,
  demander,
  type Element,
  enregistrerCle,
  envoi,
  type EtatConseiller,
  nouvelle,
  oublierCle,
  oublierEchec,
  ouvrir,
  rafraichir,
  setBrouillon,
  setVue,
  type Source,
  type Store,
  trancherMemoire,
  useConseiller,
} from "../lib/conseiller";
import { matelas, pistes, surDix } from "../lib/conseils";
import type { Teinte } from "../lib/categories";
import { chargerAbonnements, messageErreur, useExemple } from "../lib/donnees";
import { eurosRonds, jourMois } from "../lib/format";
import { siteSur } from "../lib/liens";
import type { Payload } from "../types";
import { Erreur } from "./RelierBanque";

const QUESTIONS: { court: string; question: string; icone: NomIcone; teinte: Teinte }[] = [
  { court: "Combien mettre de côté ?", question: "Combien je peux mettre de côté chaque mois ?", icone: "piggy-bank", teinte: "violet" },
  { court: "Quoi réduire en premier ?", question: "Quelles dépenses réduire en premier ?", icone: "arrow-down", teinte: "orange" },
  { court: "Combien pour les imprévus ?", question: "Combien garder pour les imprévus, et où ?", icone: "lock", teinte: "bleu" },
  { court: "Le bilan de mon mois", question: "Fais le bilan de mon mois", icone: "pie", teinte: "jaune" },
];
const CLES = "https://platform.claude.com/settings/keys";

const fmtDollars = new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const dollars = (x: number) => (x > 0 && x < 0.005 ? "moins de 0,01 $" : `${fmtDollars.format(x)} $`);

export function Assistant({ p, aller }: { p: Payload; aller: Aller }) {
  const s = useConseiller();
  const ex = useExemple();
  useEffect(() => {
    void rafraichir();
    // Claude a pu proposer de retenir quelque chose depuis son app
    const retour = () => void rafraichir();
    window.addEventListener("focus", retour);
    return () => window.removeEventListener("focus", retour);
  }, [ex]);
  return (
    <div className="ecran flex min-h-[calc(100%-24px)] flex-col pb-0!">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1>Assistant</h1>
        <div className="seg @4xl:hidden" role="group" aria-label="Affichage">
          {(
            [
              ["discussion", "Discussion"],
              ["pistes", "Pistes"],
            ] as const
          ).map(([id, nom]) => (
            <button key={id} onClick={() => setVue(id)} aria-pressed={s.vue === id} className="seg-btn">
              {nom}
            </button>
          ))}
        </div>
      </div>
      <div className="mt-5 grid grid-cols-1 flex-1 gap-4 @4xl:grid-cols-13">
        <section aria-label="Discussion avec Claude" className={`min-w-0 flex-col @4xl:col-span-8 @4xl:flex ${s.vue === "discussion" ? "flex" : "hidden"}`}>
          <Discussion s={s} />
        </section>
        <aside aria-label="Ce que Maille a trouvé" className={`min-w-0 pb-7 @4xl:col-span-5 @4xl:block ${s.vue === "pistes" ? "" : "hidden"}`}>
          <Trouvailles p={p} aller={aller} />
        </aside>
      </div>
    </div>
  );
}

// ---------- sans IA ----------

function Trouvailles({ p, aller }: { p: Payload; aller: Aller }) {
  const [liste, setListe] = useState<Abonnement[]>([]);
  useEffect(() => {
    let ici = true;
    chargerAbonnements().then(
      (t) => ici && setListe(lireAbonnements(t ?? "").abonnements),
      () => {}, // la liste illisible est déjà signalée dans Abonnements
    );
    return () => {
      ici = false;
    };
  }, [p]);
  const { pistes: l, total } = useMemo(() => pistes(p, liste), [p, liste]);
  const [tout, setTout] = useState(false);
  const vues = tout || l.length <= 5 ? l : l.slice(0, 4);
  return (
    <div className="flex flex-col gap-4">
      <section className="carte encre @container">
        <div className="text-[16px] font-medium text-muted">{total > 0 ? "À récupérer, par an" : "Rien à récupérer"}</div>
        {total > 0 && <GrosMontant valeur={total} />}
        {l.length > 0 && (
          <ul className="mt-5 -mb-1.5">
            {vues.map((x) => (
              <li key={x.id}>
                <button onClick={() => aller(x.ou)} className="rangee -mx-2.5 flex w-[calc(100%+20px)] items-center gap-3 px-2.5 py-2 text-left">
                  <Rond {...x.rond} taille={36} />
                  <span className="min-w-0 flex-1 leading-tight">
                    <span className="block font-medium">{x.titre}</span>
                    <span className="text-[13.5px] text-muted">{x.pourquoi}</span>
                  </span>
                  {x.gain !== null && <span className="font-bold">{eurosRonds(x.gain)}</span>}
                </button>
              </li>
            ))}
            {vues.length < l.length && (
              <li>
                <button onClick={() => setTout(true)} className="lien mt-2 mb-1.5 text-[14px]">
                  Voir les {l.length - vues.length} autres
                </button>
              </li>
            )}
          </ul>
        )}
      </section>
      <SurDix p={p} />
      <Matelas p={p} />
      <p className="flex items-center gap-2.5 px-1 text-[13.5px] text-muted">
        <Icone nom="lock" taille={14} />
        Calculé sur ton ordinateur, sans IA
      </p>
    </div>
  );
}

/** Dix pièces d'un euro : ce qui part d'office, ce qui se dépense, ce qui reste. */
function SurDix({ p }: { p: Payload }) {
  const r = useMemo(() => surDix(p), [p]);
  if (!r) return null;
  const parts = [
    { nom: "Fixe", n: r.fixes, fond: "var(--ink)", encre: "var(--carte)" },
    { nom: "Variable", n: r.courant, fond: "var(--framboise)", encre: "var(--carte)" },
    { nom: "Gardé", n: r.garde, fond: "var(--barre)", encre: "var(--ink)" },
  ].filter((x) => x.n > 0);
  return (
    <Carte titre="Sur 10 € gagnés">
      <div role="img" aria-label={parts.map((x) => `${x.nom}, ${x.n} €`).join(" ; ")} className="mt-4 flex flex-wrap gap-1.5">
        {parts.flatMap((x) =>
          Array.from({ length: x.n }, (_, i) => (
            <span key={x.nom + i} className="grid aspect-square min-w-0 flex-[0_1_calc(10%-6px)] place-items-center rounded-full text-[14px] font-bold" style={{ background: x.fond, color: x.encre }}>
              €
            </span>
          )),
        )}
      </div>
      <ul className="mt-3.5 flex flex-wrap gap-x-5 gap-y-1">
        {parts.map((x) => (
          <li key={x.nom} className="flex items-center gap-2">
            <span className="size-2.5 rounded-full" style={{ background: x.fond }} />
            <span className="text-muted">{x.nom}</span>
            <b className="font-semibold">{x.n} €</b>
          </li>
        ))}
      </ul>
      {r.trop > 0 && <p className="mt-2.5 font-medium text-framboise">{r.trop} € de plus que ce que tu gagnes</p>}
    </Carte>
  );
}

const MOIS_VISES = 3;
/** Une case par mois que l'épargne peut payer, jusqu'au repère des trois mois au moins. */
function Matelas({ p }: { p: Payload }) {
  const m = useMemo(() => matelas(p), [p]);
  if (!m) return null;
  const n = Math.min(Math.max(Math.floor(m.mois), MOIS_VISES), 12);
  const tient = m.mois < 1 ? "moins d'un mois" : m.mois > 12 ? "plus d'un an" : `${Math.floor(m.mois)} mois`;
  return (
    <Carte titre="Ton épargne tient" aide={m.mois < MOIS_VISES ? "vise 3 mois" : `${eurosRonds(m.epargne)} de côté`}>
      <div className="mt-1 text-[34px] leading-tight font-bold tracking-[-0.04em]">{tient}</div>
      <div aria-hidden className="mt-2.5 flex gap-1.5">
        {Array.from({ length: n }, (_, i) => (
          <span key={i} className="h-3.5 flex-1 overflow-hidden rounded-full bg-piste">
            <span className="pousse-large block h-full rounded-full bg-[var(--c-violet)]" style={{ width: `${Math.min(Math.max(m.mois - i, 0), 1) * 100}%`, "--i": i * 90 } as React.CSSProperties} />
          </span>
        ))}
      </div>
    </Carte>
  );
}

// ---------- discussion ----------

function Discussion({ s }: { s: Store }) {
  const { etat, enCours, echec } = s;
  const [acces, setAcces] = useState(false);
  const [recu, setRecu] = useState(false);
  const racine = useRef<HTMLDivElement>(null);
  const colle = useRef(true);
  const vide = !etat || (etat.fil.messages.length === 0 && !enCours && !echec);

  // suivre la réponse qui s'écrit, sauf si on est remonté lire plus haut
  useEffect(() => {
    const main = racine.current?.closest("main");
    if (!main) return;
    const suivre = () => (colle.current = main.scrollHeight - main.scrollTop - main.clientHeight < 120);
    main.addEventListener("scroll", suivre, { passive: true });
    return () => main.removeEventListener("scroll", suivre);
  }, [etat]);
  const ecrit = enCours ? enCours.elements.reduce((n, e) => n + (e.type === "texte" ? e.texte.length : 1), 1) : 0;
  const repere = `${etat?.fil.messages.length ?? 0}:${ecrit}:${echec ? 1 : 0}:${etat?.proposition ?? ""}`;
  useLayoutEffect(() => {
    const main = racine.current?.closest("main");
    if (main && colle.current && !vide) main.scrollTop = main.scrollHeight;
  }, [repere, vide]);

  if (!etat) {
    return s.erreurEtat ? (
      <div>
        <Erreur message={s.erreurEtat} />
        <button onClick={() => void rafraichir()} className="bouton-creux mt-4">
          Réessayer
        </button>
      </div>
    ) : (
      <Attente className="pt-4">Ouverture de l'assistant</Attente>
    );
  }
  const voirRecu = () => setRecu(true);
  return (
    <div ref={racine} className="flex w-full flex-1 flex-col">
      {etat.acces === null ? (
        <div className="flex flex-col gap-4">
          <Retenir etat={etat} />
          <Brancher voirRecu={voirRecu} />
        </div>
      ) : etat.erreur ? (
        <div className="carte">
          <h2>Discussion illisible</h2>
          <Erreur message={etat.erreur} />
          <button onClick={() => void nouvelle()} className="bouton mt-4">
            Commencer une nouvelle discussion
          </button>
        </div>
      ) : (
        <div className={`flex flex-1 flex-col ${vide ? "justify-center gap-5 pb-7" : ""}`}>
          {vide && <Retenir etat={etat} />}
          {vide ? <h2 className="text-center text-[26px]! leading-tight!">Demande à Claude</h2> : <Fil etat={etat} s={s} />}
          <Saisie brouillon={s.brouillon} enCours={!!enCours} enBas={!vide} avantEnvoi={() => (colle.current = true)}>
            <Outil icone="eye" nom="Ce qu'il voit" faire={voirRecu} />
            <Outil icone="archive" nom="Sa mémoire" titre="Ce que l'assistant retient d'une discussion à l'autre" faire={() => void ouvrir("memoire")} />
            <Outil icone="unlock" nom="Accès" faire={() => setAcces(true)} />
            {!vide && <Outil icone="add" nom="Nouvelle" titre="Nouvelle discussion : celle-ci est archivée, sa mémoire reste" bloque={!!enCours} faire={() => void nouvelle()} />}
            {etat.fil.cout > 0 && (
              <span className="ml-auto pr-2.5 text-muted" title="Payé sur ton compte Anthropic">
                {dollars(etat.fil.cout)}
              </span>
            )}
          </Saisie>
          {vide && (
            <div className="grid grid-cols-2 gap-3">
              {QUESTIONS.map((q) => (
                <button key={q.court} onClick={() => void demander(q.question)} className="carte flex flex-col items-start gap-3 rounded-[20px]! px-4! py-4! text-left @2xl:flex-row @2xl:items-center">
                  <Rond icone={q.icone} teinte={q.teinte} taille={38} />
                  <span className="leading-snug font-semibold">{q.court}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      )}
      {recu && <Recu etat={etat} fermer={() => setRecu(false)} />}
      {acces && (
        <Feuille titre="Accès à Claude" fermer={() => setAcces(false)}>
          <Acces etat={etat} fini={() => setAcces(false)} />
        </Feuille>
      )}
    </div>
  );
}

/** Personne n'a encore branché Claude : le sien d'abord, sans rien payer de plus ; ou une clé API pour discuter ici. */
function Brancher({ voirRecu }: { voirRecu: () => void }) {
  const [local, setLocal] = useState<ClaudeLocal | null>(null);
  const [etape, setEtape] = useState<"" | "ouvre" | "ouvert">("");
  const [erreur, setErreur] = useState<string | null>(null);
  const [cle, setCle] = useState(false);
  useEffect(() => {
    void claudeLocal().then(setLocal, () => setLocal({ desktop: false, code: false, commande: "", probleme: null }));
  }, []);
  return (
    <div className="flex flex-col gap-4 pb-7">
      <div className="carte @container">
        <h2 className="text-[24px]! leading-tight!">Parle de ton argent avec Claude</h2>
        <div className="mt-5 grid grid-cols-1 gap-3 @lg:grid-cols-2">
          <Voit titre="Il voit" icone="check-circle" liste={["Tes soldes et tes totaux", "Les enseignes où tu paies", "Tes abonnements"]} />
          <Voit titre="Jamais" icone="cross-circle" liste={["Ton nom", "La liste de tes opérations", "Tes numéros de compte"]} non />
        </div>
        <button onClick={voirRecu} aria-label="Voir ce qu'il reçoit" className="lien mt-4 text-[14.5px]">
          Voir ce qu'il reçoit
        </button>
      </div>

      <div className="carte encre">
        <div className="flex flex-wrap items-center gap-x-4 gap-y-4">
          <Rond nom="Claude" taille={48} />
          <span className="min-w-0 flex-1 basis-52">
            <h3 className="text-[19px] font-bold tracking-[-0.015em]">Avec ton abonnement Claude</h3>
            <span className="text-[14.5px] text-muted">{etape === "ouvert" ? "Accepte d'installer Maille dans Claude" : "Rien de plus à payer"}</span>
          </span>
          {etape !== "ouvert" &&
            (local && !local.desktop ? (
              <a href="https://claude.com/download" target="_blank" rel="noopener noreferrer" className="bouton-envers">
                Télécharger l'app Claude
              </a>
            ) : (
              <button
                disabled={!local || etape === "ouvre"}
                onClick={() => {
                  setEtape("ouvre");
                  setErreur(null);
                  ajouterAClaude().then(
                    () => setEtape("ouvert"),
                    (e) => {
                      setErreur(messageErreur(e));
                      setEtape("");
                    },
                  );
                }}
                className="bouton-envers"
              >
                {etape === "ouvre" ? "Ouverture de Claude" : "Ajouter Maille à Claude"}
              </button>
            ))}
        </div>
        {etape === "ouvert" && (
          <div className="mt-5 flex flex-wrap items-center gap-3 rounded-[16px] bg-creux py-3 pr-3 pl-4">
            <span className="min-w-0 flex-1 basis-52 font-medium">{ESSAI}</span>
            <Copier texte={ESSAI} nom="la question" className="bouton-envers petit" />
          </div>
        )}
      </div>
      <Erreur message={erreur ?? local?.probleme ?? null} />

      <div className="carte">
        <div className="flex flex-wrap items-center gap-x-4 gap-y-4">
          <span aria-hidden className="rond size-12 bg-creux">
            <Icone nom="unlock" taille={21} />
          </span>
          <span className="min-w-0 flex-1 basis-52">
            <h3 className="text-[19px] font-bold tracking-[-0.015em]">Ou ici, avec une clé API</h3>
            <span className="text-[14.5px] text-muted">Quelques centimes par question</span>
          </span>
          {!cle && (
            <button onClick={() => setCle(true)} className="bouton-creux">
              Entrer ma clé API
            </button>
          )}
        </div>
        {cle && (
          <div className="mt-4">
            <Cle />
          </div>
        )}
      </div>

      {local?.commande && (
        <div className="carte flex flex-wrap items-center gap-x-4 gap-y-2 py-4!">
          <span className="font-semibold">Claude Code</span>
          <code className="min-w-0 flex-1 basis-60 truncate font-mono text-[13px] text-muted" title={local.commande}>
            {local.commande}
          </code>
          <Copier texte={local.commande} nom="la commande" />
        </div>
      )}
    </div>
  );
}
const ESSAI = "Combien je peux mettre de côté ce mois-ci, d'après Maille ?";

/** Deux listes face à face : ce qui part, ce qui ne part jamais. */
const Voit = ({ titre, icone, liste, non = false }: { titre: string; icone: NomIcone; liste: string[]; non?: boolean }) => (
  <div className="rounded-[18px] bg-creux px-4 py-3.5">
    <h3 className="text-[14px] font-medium text-muted">{titre}</h3>
    <ul className="mt-2 flex flex-col gap-1.5">
      {liste.map((l) => (
        <li key={l} className="flex items-center gap-2.5 font-medium">
          <Icone nom={icone} taille={18} className={`shrink-0 ${non ? "text-framboise" : ""}`} />
          {l}
        </li>
      ))}
    </ul>
  </div>
);

const Outil = ({ icone, nom, titre, bloque = false, faire }: { icone: NomIcone; nom: string; titre?: string; bloque?: boolean; faire: () => void }) => (
  <button onClick={faire} disabled={bloque} title={titre} className="rangee flex min-h-8 items-center gap-2 px-2.5 text-[13.5px] font-medium text-muted hover:text-ink disabled:opacity-45">
    <Icone nom={icone} taille={14} />
    {nom}
  </button>
);

function Cle({ fini }: { fini?: () => void }) {
  const [cle, setCle] = useState("");
  const [occupe, setOccupe] = useState(false);
  const [erreur, setErreur] = useState<string | null>(null);
  const exemple = useExemple();
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        setOccupe(true);
        setErreur(null);
        enregistrerCle(cle.trim()).then(fini, (e) => {
          setErreur(messageErreur(e));
          setOccupe(false);
        });
      }}
    >
      <label htmlFor="cle-api" className="text-[14px] text-muted">
        {exemple ? "Écris n'importe quoi : rien n'est envoyé." : "Rangée dans le coffre de mots de passe de ton ordinateur."}{" "}
        <button type="button" onClick={() => ouvrirLien(CLES)} className="lien text-ink">
          Créer une clé
        </button>
      </label>
      <div className="mt-2 flex flex-wrap gap-2.5">
        <input id="cle-api" autoFocus type="password" value={cle} onChange={(e) => setCle(e.target.value)} placeholder="sk-ant-…" autoComplete="off" spellCheck={false} className="champ min-w-0 flex-1 font-mono" />
        <button type="submit" disabled={!cle.trim() || occupe} className="bouton">
          {occupe ? "Vérification" : "Enregistrer la clé"}
        </button>
      </div>
      <Erreur message={erreur} />
    </form>
  );
}

function Acces({ etat, fini }: { etat: EtatConseiller; fini: () => void }) {
  const [erreur, setErreur] = useState<string | null>(null);
  const par = { variable: "la variable ANTHROPIC_API_KEY de ton ordinateur", trousseau: "ta clé API", ant: "ta connexion à la console Anthropic (ant)" };
  return (
    <>
      <p className="mb-5 leading-relaxed">L'assistant passe par {etat.acces ? par[etat.acces] : "rien pour l'instant"}.</p>
      <Cle fini={fini} />
      {etat.acces === "trousseau" && (
        <button onClick={() => void oublierCle().then(fini, (e) => setErreur(messageErreur(e)))} className="lien mt-5 text-[14.5px]">
          Retirer ma clé de cet ordinateur
        </button>
      )}
      <Erreur message={erreur} />
    </>
  );
}

/** Ce que Claude peut lire, ce qui ne part jamais, et le résumé de ses comptes mot pour mot. */
function Recu({ etat, fermer }: { etat: EtatConseiller; fermer: () => void }) {
  const [texte, setTexte] = useState<string | null>(null);
  const [erreur, setErreur] = useState<string | null>(null);
  useEffect(() => {
    void envoi().then(setTexte, (e) => setErreur(messageErreur(e)));
  }, []);
  return (
    <Feuille titre="Ce que Claude reçoit" fermer={fermer}>
      <div className="grid grid-cols-1 gap-3 @lg:grid-cols-2">
        <Voit titre="Il peut lire" icone="check-circle" liste={["Tes soldes et tes totaux", "Les enseignes où tu paies", "Tes abonnements", "Tes prélèvements à venir", "Ce qu'il a retenu de toi"]} />
        <Voit titre="Jamais" icone="cross-circle" liste={["Ton nom, un IBAN", "La liste de tes opérations", "Le nom de tes proches", "Ta santé en détail", "Tes codes"]} non />
      </div>
      <h3 id="texte-exact" className="mt-6 font-semibold">
        Son résumé, mot pour mot
      </h3>
      <Erreur message={erreur} />
      {!texte && !erreur && <Attente className="mt-3" />}
      {texte && (
        <pre tabIndex={0} role="region" aria-labelledby="texte-exact" className="mt-2 max-h-[270px] overflow-auto overscroll-contain rounded-[12px] bg-creux p-4 font-mono text-[12.5px] leading-relaxed">
          {texte}
        </pre>
      )}
      <p className="mt-4 text-[14.5px] leading-relaxed text-muted">
        {etat.portefeuille ? `Et la répartition de tes placements Trade Republic, au ${jourMois(etat.portefeuille)}.` : "Trade Republic : dépose ton export, il verra la répartition, jamais le nom des titres."}{" "}
        <button onClick={() => void ouvrir("portefeuille")} className="lien text-ink">
          Ouvrir le dossier
        </button>
      </p>
    </Feuille>
  );
}

/** Ce que Claude voudrait retenir : rien n'est gardé sans toi (une page web lue en route pourrait le lui avoir soufflé). */
function Retenir({ etat }: { etat: EtatConseiller }) {
  const [erreur, setErreur] = useState<string | null>(null);
  const texte = etat.proposition;
  if (texte === null) return null;
  const puces = (t: string) => [...new Set(t.split("\n").map((l) => l.replace(/^\s*[-*]\s+/, "").replaceAll("**", "").trim()))].filter(Boolean);
  const [avant, apres] = [puces(etat.memoire), puces(texte)];
  const retirees = avant.filter((l) => !apres.includes(l));
  const neuves = apres.filter((l) => !avant.includes(l));
  const oubli = !neuves.length && retirees.length > 0;
  const choisir = (garder: boolean) =>
    void trancherMemoire(texte, garder).then(
      () => (document.querySelector<HTMLElement>(".saisie textarea") ?? document.querySelector("main"))?.focus(),
      (e) => setErreur(messageErreur(e)),
    );
  return (
    <section aria-labelledby="retenir" className="carte">
      <h2 id="retenir" className="flex items-center gap-3 text-[16px]!">
        <Rond nom="Claude" taille={30} />
        {oubli ? "Claude veut oublier" : "Claude veut retenir"}
      </h2>
      <ul className="mt-3.5 flex flex-col gap-2 leading-relaxed">
        {(oubli || neuves.length ? neuves : apres).map((l) => (
          <li key={l} className="flex gap-2.5">
            <Icone nom="add" className="mt-1.5 shrink-0" />
            <ins className="min-w-0 break-words no-underline">{l}</ins>
          </li>
        ))}
        {retirees.map((l) => (
          <li key={l} className="flex gap-2.5 text-muted">
            <Icone nom="cross" className="mt-1.5 shrink-0" />
            <del className="min-w-0 break-words">{l}</del>
          </li>
        ))}
      </ul>
      <Erreur message={erreur} />
      <div className="mt-4 flex flex-wrap gap-3">
        <button onClick={() => choisir(true)} className="bouton">
          {oubli ? "Oublier" : "Retenir"}
        </button>
        <button onClick={() => choisir(false)} className="bouton-creux">
          {oubli ? "Garder" : "Ignorer"}
        </button>
      </div>
    </section>
  );
}

function Fil({ etat, s }: { etat: EtatConseiller; s: Store }) {
  const { enCours, echec } = s;
  return (
    <div role="log" aria-busy={!!enCours} aria-label="Discussion" className="flex flex-1 flex-col gap-4 pb-4">
      {etat.fil.messages.map((m, i) =>
        m.role === "moi" ? <Question key={i} texte={m.elements.map((e) => (e.type === "texte" ? e.texte : "")).join("")} /> : <Reponse key={i} elements={m.elements} />,
      )}
      {enCours && (
        <>
          <Question texte={enCours.question} />
          <Reponse elements={enCours.elements} enCours />
        </>
      )}
      {echec && (
        <>
          <Question texte={echec.question} />
          <div role="alert" className="carte">
            <h3 className="font-semibold">Pas de réponse</h3>
            <p className="mt-1 leading-relaxed break-words text-muted">{echec.message}</p>
            <div className="mt-4 flex flex-wrap gap-3">
              <button onClick={() => void demander(echec.question)} className="bouton">
                Réessayer
              </button>
              <button
                onClick={() => {
                  setBrouillon(echec.question);
                  oublierEchec();
                }}
                className="bouton-creux"
              >
                Modifier ma question
              </button>
            </div>
          </div>
        </>
      )}
      {!enCours && <Retenir etat={etat} />}
    </div>
  );
}

/** Un titre : au lecteur d'écran, on saute d'une question à l'autre. */
function Question({ texte }: { texte: string }) {
  return (
    <div className="flex justify-end pl-14">
      <h2 className="rounded-[18px] rounded-br-[5px] bg-ink px-4 py-2.5 text-[16px]! leading-snug! font-normal! tracking-normal! break-words whitespace-pre-wrap text-page">{texte}</h2>
    </div>
  );
}

type Morceau = { type: "etapes"; libelles: string[] } | Exclude<Element, { type: "etape" }>;
/** Regroupe les étapes qui se suivent. */
function morceaux(elements: Element[]): Morceau[] {
  const out: Morceau[] = [];
  for (const e of elements) {
    const dernier = out[out.length - 1];
    if (e.type !== "etape") out.push(e);
    else if (dernier?.type === "etapes") dernier.libelles.push(e.libelle);
    else out.push({ type: "etapes", libelles: [e.libelle] });
  }
  return out;
}

function Reponse({ elements, enCours = false }: { elements: Element[]; enCours?: boolean }) {
  const ecrit = elements.some((e) => e.type === "texte" && e.texte.trim());
  return (
    <div className="carte">
      {morceaux(elements).map((m, i) => (
        <div key={i} className="mt-4 first:mt-0">
          {m.type === "texte" ? (
            <Markdown texte={m.texte} />
          ) : m.type === "etapes" ? (
            <ul className="flex flex-col gap-1">
              {m.libelles.map((l, k) => (
                <li key={k} className="flex items-center gap-2 text-[14px] text-muted">
                  <Icone nom={l.startsWith("Recherche") ? "search" : "check"} taille={12} />
                  <span className="min-w-0 truncate">{l}</span>
                </li>
              ))}
            </ul>
          ) : (
            <Sources sources={m.sources} />
          )}
        </div>
      ))}
      {enCours && !ecrit && <Attente className={elements.length ? "mt-4" : ""}>Claude regarde tes totaux</Attente>}
    </div>
  );
}

function Sources({ sources }: { sources: Source[] }) {
  return (
    <p className="flex flex-wrap gap-x-4 gap-y-1 text-[14px]">
      <span className="text-muted">Sources</span>
      {sources.map((s) =>
        siteSur(s.url) ? (
          <button key={s.url} onClick={() => ouvrirLien(s.url)} title={s.url} className="lien max-w-full truncate">
            {s.titre}
          </button>
        ) : (
          <span key={s.url}>{s.titre}</span>
        ),
      )}
    </p>
  );
}

function Saisie({ brouillon, enCours, enBas, avantEnvoi, children }: { brouillon: string; enCours: boolean; enBas: boolean; avantEnvoi: () => void; children: ReactNode }) {
  const champ = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const el = champ.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 168)}px`;
  }, [brouillon]);
  useEffect(() => champ.current?.focus({ preventScroll: true }), []);
  function envoyer() {
    if (enCours || !brouillon.trim()) return;
    avantEnvoi();
    void demander(brouillon);
  }
  return (
    <div className={enBas ? "sticky bottom-0 z-10 mt-auto bg-page pt-1 pb-3" : ""}>
      <div className="saisie flex items-end gap-2 rounded-[20px] bg-carte p-2 pl-4.5">
        <textarea
          ref={champ}
          rows={1}
          value={brouillon}
          onChange={(e) => setBrouillon(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              envoyer();
            } else if (e.key === "Escape" && enCours) {
              e.preventDefault();
              void arreter();
            }
          }}
          placeholder="Ta question"
          aria-label="Ta question à Claude"
          className="max-h-[168px] min-h-10 flex-1 resize-none bg-transparent py-2 text-[16px] leading-snug outline-none placeholder:text-muted"
        />
        {enCours ? (
          <button onClick={() => void arreter()} className="bouton-creux" title="Arrêter la réponse (Échap)">
            Arrêter
          </button>
        ) : (
          <button onClick={envoyer} disabled={!brouillon.trim()} className="bouton">
            Demander
          </button>
        )}
      </div>
      <div className="mt-1.5 flex flex-wrap items-center gap-x-1 px-1.5 text-[13.5px]">{children}</div>
      <p className="mt-1 px-4 text-[13px] text-muted">Tu parles à une IA : elle peut se tromper, et ne dit jamais quoi acheter ou vendre en Bourse.</p>
    </div>
  );
}
