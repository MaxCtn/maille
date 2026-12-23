// Cadre de Maille : les écrans à gauche (en bas sur un téléphone), l'état des comptes et « Mettre à jour » sous la
// main. États : chargement, erreur, premier lancement (Accueil), données d'exemple.
import { useCallback, useEffect, useRef, useState } from "react";
import { Icone } from "./components/Icone";
import type { NomIcone } from "./components/icones";
import { Attente, Symbole } from "./components/Symbole";
import { Nuvix } from "./components/Nuvix";
import { Abonnements } from "./ecrans/Abonnements";
import { Accueil } from "./ecrans/Accueil";
import { Assistant } from "./ecrans/Assistant";
import { Comptes } from "./ecrans/Comptes";
import { Depenses } from "./ecrans/Depenses";
import { Mois } from "./ecrans/Mois";
import { Operations, type Filtres } from "./ecrans/Operations";
import { Reglages } from "./ecrans/Reglages";
import { Telecharger } from "./ecrans/Telecharger";
import { type Ajout, Ajouter } from "./ecrans/Ajouter";
import { type MiseAJour, useMiseAJour } from "./lib/banques";
import { fraicheur, VIEUX } from "./lib/calculs";
import { changerExemple, dansTauri, useDonnees, useExemple } from "./lib/donnees";
import { jourMois } from "./lib/format";
import type { Onglet, Payload } from "./types";

export type Aller = (onglet: Onglet, filtres?: Filtres) => void;

const ONGLETS: { id: Onglet; nom: string; court?: string; icone: NomIcone }[] = [
  { id: "mois", nom: "Ce mois", icone: "calendar" },
  { id: "depenses", nom: "Dépenses", icone: "pie" },
  { id: "abonnements", nom: "Abonnements", court: "Abos", icone: "play" },
  { id: "operations", nom: "Opérations", icone: "list" },
  { id: "comptes", nom: "Comptes", icone: "card" },
  { id: "assistant", nom: "Assistant", icone: "text-bubble" },
];
/** La signature du studio n'est jouée qu'au premier lancement. */
const CLE_SIGNATURE = "maille.signature";
/** Sur Mac, la barre de titre est fondue dans la fenêtre : on lui laisse sa place. */
const barreMac = dansTauri && /Mac/.test(navigator.userAgent);

export default function App() {
  const { etat, recharger, remplacer } = useDonnees();
  const exemple = useExemple();
  const [onglet, setOnglet] = useState<Onglet>("mois");
  const [filtres, setFiltres] = useState<Filtres>({});
  const [ajout, setAjout] = useState<Ajout | null>(null);
  const [telecharger, setTelecharger] = useState(false);
  const maj = useMiseAJour(recharger);
  const zone = useRef<HTMLElement>(null);
  const [signee, setSignee] = useState(() => localStorage.getItem(CLE_SIGNATURE) !== null);

  const aller = useCallback<Aller>((o, f = {}) => {
    setFiltres(f);
    setOnglet(o);
    zone.current?.scrollTo({ top: 0 });
    // un lien cliqué dans l'écran disparaît avec lui : le clavier repart du haut du nouvel écran
    if (zone.current?.contains(document.activeElement)) zone.current.focus({ preventScroll: true });
  }, []);
  useEffect(() => {
    document.title = `${onglet === "reglages" ? "Réglages" : ONGLETS.find((x) => x.id === onglet)?.nom} | Maille`;
  }, [onglet]);

  // ⌘1 à ⌘6 (Ctrl ailleurs) : changer d'écran
  useEffect(() => {
    function touche(e: KeyboardEvent) {
      const i = Number(e.key) - 1;
      if ((e.metaKey || e.ctrlKey) && i >= 0 && i < ONGLETS.length) {
        e.preventDefault();
        aller(ONGLETS[i].id);
      }
    }
    window.addEventListener("keydown", touche);
    return () => window.removeEventListener("keydown", touche);
  }, [aller]);

  const p = etat.statut === "pret" ? etat.payload : null;
  const vide = p !== null && p.operations.length === 0 && p.comptes.length === 0;
  const feuille = ajout && (
    <Ajouter
      quoi={ajout}
      comptes={p?.comptes ?? []}
      maj={maj}
      changer={setAjout}
      fermer={() => setAjout(null)}
      relire={recharger}
      voir={() => {
        setAjout(null);
        aller("mois");
      }}
    />
  );

  const ouverture = !signee && etat.statut !== "chargement" && (
    <Nuvix
      fin={() => {
        localStorage.setItem(CLE_SIGNATURE, "1");
        setSignee(true);
      }}
    />
  );

  const comptes = p && <Etat p={p} maj={maj} exemple={exemple} ajouter={() => setAjout("banque")} voir={() => aller("comptes")} telecharger={() => setTelecharger(true)} />;
  const cadre = (
    <div className="flex h-full flex-col @container/app sm:flex-row">
      <aside className="lateral hidden w-[216px] shrink-0 flex-col border-r border-line px-3 pb-3.5 sm:flex">
        <div data-tauri-drag-region className={barreMac ? "h-[52px] shrink-0" : "h-6 shrink-0"} />
        <div data-tauri-drag-region className="flex items-center gap-2.5 px-2.5 pb-6 text-[23px] font-bold tracking-[-0.03em]">
          <Symbole />
          Maille
        </div>
        {p && (
          <nav className="flex flex-col gap-0.5" aria-label="Écrans">
            {ONGLETS.map((o, i) => (
              <button key={o.id} onClick={() => aller(o.id)} title={`${o.nom} (${barreMac ? "⌘" : "Ctrl "}${i + 1})`} aria-current={onglet === o.id ? "page" : undefined} className="nav-item">
                <Icone nom={o.icone} taille={17} />
                <span className="flex-1">{o.nom}</span>
                {o.id === "operations" && p.a_classer.length > 0 && (
                  <span title={`${p.a_classer.length} à ranger`} className="grid h-5 min-w-5 place-items-center rounded-full bg-framboise px-1.5 text-[12px] font-bold text-page">
                    {p.a_classer.length}
                    <span className="sr-only"> à ranger</span>
                  </span>
                )}
              </button>
            ))}
          </nav>
        )}
        <div className="mt-auto flex flex-col gap-2">
          {p && (
            <button onClick={() => aller("reglages")} aria-current={onglet === "reglages" ? "page" : undefined} className="nav-item">
              <Icone nom="gears" taille={17} />
              Réglages
            </button>
          )}
          {comptes}
        </div>
      </aside>

      <header data-tauri-drag-region className={`lateral flex h-14 shrink-0 items-center gap-2 border-b border-line px-4 text-[20px] font-bold tracking-[-0.03em] sm:hidden ${barreMac ? "pl-[92px]" : ""}`}>
        <Symbole taille={30} />
        Maille
        {!dansTauri && (
          <button onClick={() => setTelecharger(true)} className="bouton petit ml-auto">
            Télécharger
          </button>
        )}
        <button onClick={() => aller("reglages")} aria-label="Réglages" className={`grid size-10 place-items-center ${dansTauri ? "ml-auto" : ""}`}>
          <Icone nom="gears" taille={20} />
        </button>
      </header>

      <main ref={zone} tabIndex={-1} className="defile relative min-w-0 flex-1 outline-none @container">
        <div data-tauri-drag-region className={barreMac ? "h-4 sm:h-[52px]" : "h-4 sm:h-6"} />
        {etat.statut === "chargement" && (
          <div className="grid h-[70%] place-items-center">
            <Attente className="text-center">Ouverture de tes comptes</Attente>
          </div>
        )}
        {etat.statut === "erreur" && <Erreur message={etat.message} reessayer={() => void recharger()} />}
        {p && (
          <>
            {onglet === "mois" && <Mois key={filtres.mois ?? ""} p={p} choisi={filtres.mois} aller={aller} />}
            {onglet === "depenses" && <Depenses p={p} aller={aller} />}
            {onglet === "abonnements" && <Abonnements p={p} />}
            {onglet === "operations" && <Operations key={JSON.stringify(filtres)} p={p} filtres={filtres} remplacer={remplacer} />}
            {onglet === "comptes" && <Comptes p={p} maj={maj} ajouter={setAjout} recharger={recharger} />}
            {onglet === "assistant" && <Assistant p={p} aller={aller} />}
            {onglet === "reglages" && <Reglages p={p} recharger={recharger} />}
          </>
        )}
      </main>

      {dansTauri && comptes && <div className="lateral shrink-0 border-t border-line px-4 py-2.5 sm:hidden">{comptes}</div>}
      {p && (
        <nav className="lateral grid shrink-0 grid-cols-6 border-t border-line pb-[env(safe-area-inset-bottom)] sm:hidden" aria-label="Écrans">
          {ONGLETS.map((o) => (
            <button key={o.id} onClick={() => aller(o.id)} aria-current={onglet === o.id ? "page" : undefined} className="flex h-14 flex-col items-center justify-center gap-1 text-[11.5px] font-medium text-muted max-[359px]:tracking-[-0.04em] aria-[current]:font-semibold aria-[current]:text-ink">
              <Icone nom={o.icone} taille={20} />
              {o.court ?? o.nom}
            </button>
          ))}
        </nav>
      )}
    </div>
  );

  // la feuille garde sa place quand le premier import fait passer de l'accueil aux écrans : elle a encore à dire
  return (
    <>
      {vide ? <Accueil ajouter={setAjout} exemple={() => changerExemple(true)} barreMac={barreMac} /> : cadre}
      {feuille}
      {telecharger && <Telecharger fermer={() => setTelecharger(false)} />}
      {ouverture}
    </>
  );
}

/** De quand datent les comptes, et le bouton pour les rafraîchir : sous la navigation, ou sur une ligne si la fenêtre est étroite. */
function Etat({ p, maj, exemple, ajouter, voir, telecharger }: { p: Payload; maj: MiseAJour; exemple: boolean; ajouter: () => void; voir: () => void; telecharger: () => void }) {
  if (exemple) {
    return (
      <div className="flex items-center justify-between gap-x-4 gap-y-2.5 rounded-[14px] bg-creux p-3 text-[13.5px] leading-snug sm:flex-col sm:items-stretch">
        <div>
          <b className="font-semibold">Données inventées</b>
          <p className="mt-0.5 text-muted">Clique partout, rien n'est vrai.</p>
        </div>
        <button onClick={dansTauri ? () => changerExemple(false) : telecharger} className="bouton petit shrink-0">
          {dansTauri ? "Mettre mes comptes" : "Télécharger Maille"}
        </button>
      </div>
    );
  }
  const f = fraicheur(p);
  const vieux = f !== null && f.age >= VIEUX;
  const quand = !f ? "Rien d'importé" : f.age <= 0 ? "À jour, aujourd'hui" : f.age === 1 ? "À jour hier" : vieux ? `Pas à jour depuis le ${jourMois(f.au)}` : `À jour le ${jourMois(f.au)}`;
  return (
    <div className="flex items-center justify-between gap-x-4 gap-y-2 sm:flex-col sm:items-stretch">
      <div className="text-[13.5px] leading-snug sm:px-2.5" role="status">
        {maj.enCours ? (
          <Attente>Ta banque répond</Attente>
        ) : maj.problemes.length > 0 ? (
          <>
            <span className="font-medium text-framboise">
              {maj.problemes.length > 1 ? `${maj.problemes.length} banques ne sont pas à jour` : maj.problemes[0].banque ? `${maj.problemes[0].banque} n'est pas à jour` : "La mise à jour a échoué"}.
            </span>{" "}
            <button onClick={voir} className="lien">
              Voir pourquoi
            </button>
          </>
        ) : maj.message ? (
          <span className="text-muted">{maj.message}</span>
        ) : (
          <span className={vieux ? "font-medium text-framboise" : "text-muted"}>{quand}</span>
        )}
      </div>
      <button onClick={() => (maj.possible ? void maj.lancer() : ajouter())} disabled={maj.enCours} className="bouton shrink-0">
        {maj.possible ? "Mettre à jour" : "Relier ma banque"}
      </button>
    </div>
  );
}

function Erreur({ message, reessayer }: { message: string; reessayer: () => void }) {
  return (
    <div className="grid h-[80%] place-items-center px-6" role="alert">
      <div className="carte max-w-lg">
        <span aria-hidden className="rond size-12 bg-framboise text-carte">
          <Icone nom="alert-circle" taille={24} />
        </span>
        <h1 className="mt-4 text-[26px]">Tes comptes sont illisibles</h1>
        <p className="mt-1.5 text-muted">Rien n'a été modifié.</p>
        <p className="mt-4 rounded-[14px] bg-creux px-4 py-3 text-[14px] leading-relaxed break-words">{message}</p>
        <button onClick={reessayer} className="bouton mt-5">
          Réessayer
        </button>
      </div>
    </div>
  );
}
