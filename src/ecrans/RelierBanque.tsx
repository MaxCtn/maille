// Relier sa banque sans Terminal. La personne crée une fois son accès (gratuit) chez Enable Banking, le service agréé qui
// parle aux banques ; Maille lui donne chaque réponse à coller. Ensuite, une banque se relie en deux clics : elle s'ouvre
// dans le navigateur, et la page de retour rouvre l'app.
import { useCallback, useEffect, useRef, useState } from "react";
import { Copier } from "../components/Copier";
import { Depot } from "../components/Depot";
import { Feuille } from "../components/Feuille";
import { Icone } from "../components/Icone";
import type { NomIcone } from "../components/icones";
import { Rond } from "../components/Rond";
import { Attente } from "../components/Symbole";
import {
  type Banque,
  type Demande,
  demanderAccord,
  DEPOT,
  enregistrerApplication,
  etatBanques,
  listeBanques,
  type MiseAJour,
  RETOUR,
  surRetour,
  terminerAccord,
  verifierApplication,
} from "../lib/banques";
import { enExemple, messageErreur } from "../lib/donnees";

type Etape = "chargement" | "pourquoi" | "acces" | "activer" | "choix" | "accord" | "import" | "fini";
const CONSOLE = "https://enablebanking.com/cp/applications";
const PAYS = [
  ["FR", "France"],
  ["BE", "Belgique"],
  ["LU", "Luxembourg"],
  ["DE", "Allemagne"],
  ["ES", "Espagne"],
  ["IT", "Italie"],
  ["NL", "Pays-Bas"],
  ["PT", "Portugal"],
];
/** Les champs de leur formulaire, sous leur nom à l'écran (en anglais), et quoi y mettre. */
const REPONSES: [string, string | null][] = [
  ["Application name", "Maille"],
  ["Allowed redirect URLs", RETOUR],
  ["Application description", "Mes comptes, sur mon ordinateur"],
  ["Email for data protection matters", null],
  ["Privacy URL of the application", `${DEPOT}/blob/main/CONFIDENTIALITE.md`],
  ["Terms URL of the application", `${DEPOT}/blob/main/LICENSE`],
];

const sansAccent = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

interface Props {
  maj: MiseAJour;
  fermer: () => void;
  voir: () => void;
  fichier: () => void;
}

export function RelierBanque({ maj, fermer, voir, fichier }: Props) {
  const [etape, setEtape] = useState<Etape>("chargement");
  const [erreur, setErreur] = useState<string | null>(null);
  const [occupe, setOccupe] = useState(false);
  const [demande, setDemande] = useState<Demande | null>(null);
  const encours = useRef(false);

  /** Une action à la fois ; son erreur s'affiche dans l'étape. */
  const faire = useCallback(async (f: () => Promise<void>) => {
    if (encours.current) return;
    encours.current = true;
    setOccupe(true);
    setErreur(null);
    try {
      await f();
    } catch (e) {
      setErreur(messageErreur(e));
    }
    encours.current = false;
    setOccupe(false);
  }, []);

  useEffect(() => {
    void etatBanques().then(
      (e) => setEtape(e.application ? "choix" : "pourquoi"),
      (e) => {
        setErreur(messageErreur(e));
        setEtape("pourquoi");
      },
    );
  }, []);

  const verifier = useCallback(
    (parClic: boolean) =>
      faire(async () => {
        const a = await verifierApplication();
        if (a.active) setEtape("choix");
        else if (parClic) throw new Error("Enable Banking ne voit pas encore de compte relié. Va au bout de « Activate by linking accounts », puis réessaie.");
      }),
    [faire],
  );
  // la personne revient de leur site : on regarde tout seul si c'est fait
  useEffect(() => {
    if (etape !== "activer") return;
    const retour = () => void verifier(false);
    window.addEventListener("focus", retour);
    return () => window.removeEventListener("focus", retour);
  }, [etape, verifier]);

  const terminer = useCallback(
    (adresse: string) =>
      faire(async () => {
        await terminerAccord(adresse);
        setEtape("import");
        await maj.lancer();
        setEtape("fini");
      }),
    [faire, maj],
  );
  useEffect(() => {
    if (etape !== "accord") return;
    if (enExemple()) {
      const t = setTimeout(() => void terminer(demande?.banque ?? ""), 2600);
      return () => clearTimeout(t);
    }
    return surRetour((adresse) => void terminer(adresse));
  }, [etape, terminer, demande]);

  const titre = {
    chargement: "Relier ta banque",
    pourquoi: "Relier ta banque",
    acces: "Crée ton accès, une seule fois",
    activer: "Dis quels comptes Maille peut lire",
    choix: "Quelle banque ?",
    accord: `Connecte-toi à ${demande?.banque ?? "ta banque"}`,
    import: `${demande?.banque ?? "Ta banque"} a dit oui`,
    fini: `${demande?.banque ?? "Ta banque"} est reliée`,
  }[etape];
  const retour = { acces: "pourquoi", activer: "acces", accord: "choix" }[etape as string] as Etape | undefined;

  return (
    <Feuille titre={titre} fermer={fermer} retour={retour && !occupe ? () => setEtape(retour) : undefined}>
      {etape === "chargement" && <Attente />}

      {etape === "pourquoi" && (
        <>
          <Trajet />
          <ul className="mt-6 flex flex-col gap-3">
            <Fait icone="lock">Tes codes restent chez ta banque</Fait>
            <Fait icone="eye">Lecture seule, aucun virement possible</Fait>
            <Fait icone="check-circle">Enable Banking est agréé, et gratuit pour tes comptes</Fait>
          </ul>
          <Erreur message={erreur} />
          <div className="mt-7 flex flex-wrap items-center gap-x-5 gap-y-3">
            <button onClick={() => setEtape("acces")} className="bouton">
              Créer mon accès
            </button>
            <span className="text-[14px] text-muted">5 minutes, une seule fois</span>
            <button onClick={fichier} className="lien ml-auto text-[14.5px]">
              Importer un fichier plutôt
            </button>
          </div>
        </>
      )}

      {etape === "acces" && (
        <ol className="flex flex-col gap-7">
          <Pas n={1} titre="Entre ton e-mail, puis clique sur le lien reçu">
            <a href={CONSOLE} target="_blank" rel="noopener noreferrer" className="bouton petit">
              Ouvrir Enable Banking
              <Icone nom="external-link" taille={13} />
            </a>
          </Pas>
          <Pas n={2} titre="Dans « API applications », choisis Production et colle">
            <dl className="flex flex-col">
              {REPONSES.map(([nom, valeur]) => (
                <div key={nom} className="flex items-center gap-3 border-t border-line py-1.5 leading-tight first:border-0">
                  <div className="min-w-0 flex-1">
                    <dt className="text-[13.5px] text-muted">{nom}</dt>
                    <dd className="truncate font-medium" title={valeur ?? undefined}>
                      {valeur ?? "Ton e-mail"}
                    </dd>
                  </div>
                  {valeur && <Copier texte={valeur} nom={nom} />}
                </div>
              ))}
            </dl>
          </Pas>
          <Pas n={3} titre="Clique sur Register, puis dépose le fichier reçu">
            <Depot
              bas
              accepte=".pem"
              attente={occupe ? "Vérification de ta clé" : null}
              titre="Dépose le fichier .pem ici"
              recevoir={(f) =>
                void faire(async () => {
                  const a = await enregistrerApplication(f.name, await f.text());
                  setEtape(a.active ? "choix" : "activer");
                })
              }
            >
              C'est ta clé : garde-la pour toi.
            </Depot>
            <Erreur message={erreur} />
          </Pas>
        </ol>
      )}

      {etape === "activer" && (
        <>
          <p className="leading-relaxed">
            Clique sur <b className="font-semibold">Activate by linking accounts</b>, puis choisis ta banque et tes comptes.
          </p>
          <Erreur message={erreur} />
          <div className="mt-6 flex flex-wrap items-center gap-3">
            <a href={CONSOLE} target="_blank" rel="noopener noreferrer" className="bouton">
              Ouvrir Enable Banking
              <Icone nom="external-link" taille={13} />
            </a>
            <button onClick={() => void verifier(true)} disabled={occupe} className="bouton-creux">
              {occupe ? "Vérification" : "C'est fait"}
            </button>
          </div>
        </>
      )}

      {etape === "choix" && (
        <Choix
          occupe={occupe}
          erreur={erreur}
          choisir={(b) =>
            void faire(async () => {
              setDemande({ banque: b.nom, url: "" });
              setDemande(await demanderAccord(b.nom, b.pays));
              setEtape("accord");
            })
          }
        />
      )}

      {etape === "accord" && (
        <>
          <p className="leading-relaxed">Donne ton accord dans ton navigateur, puis reviens ici.</p>
          <div className="my-7">
            <Attente>{occupe ? "Accord reçu" : `En attente de ${demande?.banque}`}</Attente>
          </div>
          <Erreur message={erreur} />
          <Coller valider={terminer} occupe={occupe} />
          {demande?.url && (
            <a href={demande.url} target="_blank" rel="noopener noreferrer" className="lien mt-5 inline-block text-[14.5px]">
              Rouvrir la page de la banque
            </a>
          )}
        </>
      )}

      {etape === "import" && <Attente className="py-6">Maille va chercher tes opérations</Attente>}

      {etape === "fini" && (
        <>
          {maj.problemes.length > 0 ? (
            <Erreur message={maj.problemes.map((x) => x.message).join(" ")} />
          ) : (
            <p className="flex items-center gap-3 text-[18px]"><Icone nom="check-circle" taille={26} />{maj.message ?? "Tes comptes sont à jour"}</p>
          )}
          <div className="mt-7 flex flex-wrap gap-3">
            <button onClick={voir} className="bouton">
              Voir mon mois
            </button>
            <button onClick={() => setEtape("choix")} className="bouton-creux">
              Relier une autre banque
            </button>
          </div>
        </>
      )}
    </Feuille>
  );
}

/** Le chemin des données. */
function Trajet() {
  const lieux: [string, NomIcone, string][] = [
    ["Ta banque", "pillar", "bg-[var(--c-bleu)] text-white"],
    ["Enable Banking", "link", "bg-creux"],
    ["Ton ordinateur", "screen-sharing", "bg-ink text-carte"],
  ];
  return (
    <div className="relative grid grid-cols-3 pt-1 text-center" role="img" aria-label="Tes opérations vont de ta banque à ton ordinateur, en passant par Enable Banking.">
      <span aria-hidden className="absolute inset-x-[16.6%] top-[33px] border-t-2 border-dashed border-[var(--barre)]" />
      {lieux.map(([nom, icone, fond]) => (
        <div key={nom} className="relative flex flex-col items-center gap-2.5">
          <span className="rounded-full bg-carte px-2">
            <span className={`rond size-[60px] ${fond}`}>
              <Icone nom={icone} taille={26} />
            </span>
          </span>
          <span className="text-[14.5px] font-medium">{nom}</span>
        </div>
      ))}
    </div>
  );
}

function Fait({ icone, children }: { icone: NomIcone; children: string }) {
  return (
    <li className="flex items-center gap-3.5">
      <span aria-hidden className="rond size-9 bg-creux">
        <Icone nom={icone} taille={17} />
      </span>
      <span className="font-medium">{children}</span>
    </li>
  );
}

export function Pas({ n, titre, children }: { n: number; titre: string; children?: React.ReactNode }) {
  return (
    <li className="grid grid-cols-[30px_minmax(0,1fr)] gap-x-3.5">
      <span className="rond size-[30px] bg-ink text-[15px] font-bold text-carte" aria-hidden>
        {n}
      </span>
      <div className="min-w-0">
        <h3 className="pt-1 font-semibold">{titre}</h3>
        {children && <div className="mt-3">{children}</div>}
      </div>
    </li>
  );
}

export function Erreur({ message }: { message: string | null }) {
  if (!message) return null;
  return (
    <p role="alert" className="mt-4 flex gap-2.5 rounded-[14px] bg-creux px-4 py-3 text-[14.5px] break-words">
      <Icone nom="alert-circle" taille={18} className="mt-px shrink-0 text-framboise" />
      <span className="min-w-0">{message}</span>
    </p>
  );
}

function Choix({ occupe, erreur, choisir }: { occupe: boolean; erreur: string | null; choisir: (b: Banque) => void }) {
  const [pays, setPays] = useState("FR");
  const [banques, setBanques] = useState<Banque[] | null>(null);
  const [echec, setEchec] = useState<string | null>(null);
  const [cherche, setCherche] = useState("");
  const [choisie, setChoisie] = useState<string | null>(null);
  useEffect(() => {
    let ici = true;
    setBanques(null);
    setEchec(null);
    listeBanques(pays).then(
      (l) => ici && setBanques(l),
      (e) => ici && setEchec(messageErreur(e)),
    );
    return () => {
      ici = false;
    };
  }, [pays]);
  const vues = (banques ?? []).filter((b) => sansAccent(b.nom).includes(sansAccent(cherche.trim())));
  return (
    <>
      <div className="flex gap-2.5">
        <input autoFocus value={cherche} onChange={(e) => setCherche(e.target.value)} placeholder="Nom de ta banque" aria-label="Nom de ta banque" className="champ min-w-0 flex-1" />
        <select value={pays} onChange={(e) => setPays(e.target.value)} aria-label="Pays" className="champ w-36">
          {PAYS.map(([id, nom]) => (
            <option key={id} value={id}>
              {nom}
            </option>
          ))}
        </select>
      </div>
      <Erreur message={erreur ?? echec} />
      <div className="mt-3 h-[290px] overflow-y-auto">
        {!banques && !echec && <Attente className="pt-8" />}
        {banques && vues.length === 0 && <p className="pt-6 text-muted">Pas trouvée. Importe un fichier : ça marche avec toutes.</p>}
        <ul className="-mx-2.5">
          {vues.map((b) => (
            <li key={b.nom}>
              <button
                disabled={occupe}
                onClick={() => {
                  setChoisie(b.nom);
                  choisir(b);
                }}
                className="rangee flex w-full items-center gap-3 px-2.5 py-1.5 text-left font-medium"
              >
                <Rond nom={b.nom} icone="pillar" teinte="gris" taille={34} />
                <span className="flex-1">{b.nom}</span>
                {b.beta && <span className="text-[13.5px] font-normal text-muted">à l'essai</span>}
                {occupe && choisie === b.nom ? <span className="text-[14px] text-muted">Ouverture</span> : <Icone nom="chevron-right" taille={13} className="text-muted" />}
              </button>
            </li>
          ))}
        </ul>
      </div>
    </>
  );
}

function Coller({ valider, occupe }: { valider: (adresse: string) => Promise<void>; occupe: boolean }) {
  const [adresse, setAdresse] = useState("");
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        void valider(adresse.trim());
      }}
    >
      <label className="text-[14.5px] text-muted" htmlFor="adresse-retour">
        Rien ne bouge ? Colle ici l'adresse de la dernière page :
      </label>
      <div className="mt-2 flex gap-2.5">
        <input id="adresse-retour" value={adresse} onChange={(e) => setAdresse(e.target.value)} placeholder="https://…" autoComplete="off" spellCheck={false} className="champ min-w-0 flex-1" />
        <button type="submit" disabled={occupe || !adresse.trim()} className="bouton-creux">
          Valider
        </button>
      </div>
    </form>
  );
}
