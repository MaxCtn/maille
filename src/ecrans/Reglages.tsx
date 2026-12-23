// Réglages : l'apparence, tes données (les ouvrir, les emporter, les effacer), ce qui sort de l'ordinateur, la version.
import { useEffect, useState } from "react";
import { Carte, Rangee } from "../components/Carte";
import { Feuille } from "../components/Feuille";
import { Icone } from "../components/Icone";
import type { NomIcone } from "../components/icones";
import { Rond } from "../components/Rond";
import { DEPOT } from "../lib/banques";
import { dansTauri, messageErreur } from "../lib/donnees";
import { emporter, infos, type Infos, ouvrirDossier, toutEffacer, verifierVersion } from "../lib/reglages";
import { useTheme } from "../lib/theme";
import type { Payload } from "../types";
import { Erreur } from "./RelierBanque";

const SORTIES: { qui: string; ou: string; quand: string; icone?: NomIcone }[] = [
  { qui: "Enable Banking", ou: "api.enablebanking.com", quand: "Quand tu relies ta banque ou cliques sur « Mettre à jour »", icone: "pillar" },
  { qui: "Claude", ou: "api.anthropic.com", quand: "Quand tu lui poses une question : des totaux, jamais la liste de tes opérations" },
  { qui: "GitHub", ou: "api.github.com, maxctn.github.io", quand: "Quand tu cherches une mise à jour, et au retour de ta banque" },
];

export function Reglages({ p, recharger }: { p: Payload; recharger: () => Promise<unknown> }) {
  const [theme, setTheme] = useTheme();
  const [ici, setIci] = useState<Infos | null>(null);
  const [mot, setMot] = useState<{ texte: string; lien?: string } | null>(null);
  const [erreur, setErreur] = useState<string | null>(null);
  const [effacer, setEffacer] = useState(false);
  const [cherche, setCherche] = useState(false);
  useEffect(() => {
    void infos().then(setIci, (e) => setErreur(messageErreur(e)));
  }, []);
  const faire = async (f: () => Promise<{ texte: string; lien?: string } | null>) => {
    setErreur(null);
    setMot(null);
    try {
      setMot(await f());
    } catch (e) {
      setErreur(messageErreur(e));
    }
  };

  return (
    <div className="ecran">
      <h1>Réglages</h1>
      <div className="mt-5 gap-4 @4xl:columns-2 [&>.carte]:mb-4 [&>.carte]:break-inside-avoid">
        <Carte titre="Apparence">
          <div className="mt-4 grid grid-cols-3 gap-2.5" role="group" aria-label="Apparence">
            {APPARENCES.map(([id, nom, icone, titre]) => (
              <button key={id} aria-pressed={theme === id} onClick={() => setTheme(id)} title={titre} className="choix flex flex-col items-center gap-2 px-2 py-4 font-medium">
                <Icone nom={icone} taille={22} />
                {nom}
              </button>
            ))}
          </div>
        </Carte>

        <Carte titre="Ce qui sort de ton ordinateur">
          <ul className="mt-2">
            {SORTIES.map((s) => (
              <Rangee key={s.ou} rond={<Rond nom={s.icone ? undefined : s.qui} icone={s.icone} teinte="gris" taille={38} />} nom={s.qui} sous={s.quand} aide={s.ou} />
            ))}
          </ul>
          <p className="mt-3 flex items-center gap-2.5 text-[14.5px] font-medium">
            <Icone nom="lock" taille={15} className="shrink-0" />
            Rien d'autre : ni compte, ni statistiques, ni serveur.
          </p>
        </Carte>

        <Carte titre="Tes données">
          <ul className="mt-2">
            {dansTauri && <Rangee rond={<Rond icone="folder" teinte="encre" taille={38} />} nom="Ouvrir le dossier" sous={<span className="break-all">{ici?.dossier ?? ""}</span>} ouvrir={() => void faire(async () => (await ouvrirDossier(), null))} />}
            <Rangee rond={<Rond icone="download" teinte="encre" taille={38} />} nom="Exporter mes opérations" sous="Un fichier CSV" ouvrir={() => void faire(async () => ({ texte: await emporter(p) }))} />
            {dansTauri && (
              <Rangee
                rond={
                  <span aria-hidden className="rond size-[38px] bg-framboise text-carte">
                    <Icone nom="trash" taille={18} />
                  </span>
                }
                nom="Effacer toutes mes données"
                ouvrir={() => setEffacer(true)}
              />
            )}
          </ul>
        </Carte>

        <Carte titre={`Maille ${ici?.version ?? ""}`}>
          <div className="mt-4 flex flex-wrap items-center gap-2.5">
            {dansTauri && (
              <button
                disabled={cherche}
                onClick={async () => {
                  setCherche(true);
                  await faire(async () => {
                    const v = await verifierVersion();
                    return v.nouvelle ? { texte: `La version ${v.derniere} est sortie.`, lien: v.url } : { texte: "Tu as la dernière version." };
                  });
                  setCherche(false);
                }}
                className="bouton"
              >
                {cherche ? "Recherche" : "Chercher une mise à jour"}
              </button>
            )}
            <a href={DEPOT} target="_blank" rel="noopener noreferrer" className="bouton-creux">
              Voir le code
              <Icone nom="external-link" taille={12} />
            </a>
          </div>
          <p className="mt-4 text-[14px] text-muted">
            Gratuit, à{" "}
            <a href={`${DEPOT}/blob/main/LICENSE`} target="_blank" rel="noopener noreferrer" className="lien">
              usage non commercial
            </a>
            , avec{" "}
            <a href={`${DEPOT}/blob/main/LICENCES-TIERCES.txt`} target="_blank" rel="noopener noreferrer" className="lien">
              le travail d'autres personnes
            </a>
            . Created by Nuvix.
          </p>
        </Carte>
      </div>

      <div aria-live="polite" className="mt-4 min-h-6 px-1">
        {mot && (
          <p className="font-medium">
            {mot.texte}{" "}
            {mot.lien && (
              <a href={mot.lien} target="_blank" rel="noopener noreferrer" className="lien">
                La télécharger
              </a>
            )}
          </p>
        )}
        <Erreur message={erreur} />
      </div>

      {effacer && <Effacer fermer={() => setEffacer(false)} fini={recharger} />}
    </div>
  );
}

const APPARENCES: ["auto" | "clair" | "sombre", string, NomIcone, string][] = [
  ["auto", "Auto", "screen-sharing", "Comme l'ordinateur"],
  ["clair", "Blanc", "sun", "Toujours blanc"],
  ["sombre", "Noir", "moon", "Toujours noir"],
];

function Effacer({ fermer, fini }: { fermer: () => void; fini: () => Promise<unknown> }) {
  const [occupe, setOccupe] = useState(false);
  const [erreur, setErreur] = useState<string | null>(null);
  return (
    <Feuille titre="Effacer toutes tes données ?" fermer={fermer}>
      <p className="leading-relaxed">
        Opérations, catégories, abonnements, comptes, accès à ta banque, assistant : tout part, sans retour possible.
      </p>
      <Erreur message={erreur} />
      <div className="mt-6 flex flex-wrap gap-3">
        <button
          disabled={occupe}
          onClick={async () => {
            setOccupe(true);
            try {
              await toutEffacer();
              await fini();
              fermer();
            } catch (e) {
              setErreur(messageErreur(e));
              setOccupe(false);
            }
          }}
          className="bouton danger"
        >
          {occupe ? "Effacement" : "Effacer toutes mes données"}
        </button>
        <button onClick={fermer} className="bouton-creux">
          Tout garder
        </button>
      </div>
    </Feuille>
  );
}
