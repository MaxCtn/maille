// Comptes : ce que tu as en tout, d'où ça vient, puis chaque banque et ses comptes. Et les trois façons d'en ajouter un.
import { useState } from "react";
import { Carte, Fait, GrosMontant, Rangee } from "../components/Carte";
import { Feuille } from "../components/Feuille";
import { Icone } from "../components/Icone";
import type { NomIcone } from "../components/icones";
import { Oubli, type Retrait } from "../components/Oubli";
import { Rond } from "../components/Rond";
import { Segments } from "../components/Segments";
import { avoir, type Connexion, enregistrerCompte, type MiseAJour, retirerBanque } from "../lib/banques";
import { couleur, type Teinte } from "../lib/categories";
import { messageErreur } from "../lib/donnees";
import { euros, eurosRonds, jourMois, joursEntre } from "../lib/format";
import type { Compte, Payload } from "../types";
import type { Ajout } from "./Ajouter";
import { CompteALaMain } from "./CompteALaMain";
import { Erreur } from "./RelierBanque";

/** En dessous, l'accord de la banque est à refaire bientôt. */
const BIENTOT = 14;
const GENRES: Record<string, { nom: string; teinte: Teinte; icone: NomIcone }> = {
  CHECKING: { nom: "Courant", teinte: "bleu", icone: "card" },
  SAVINGS: { nom: "Épargne", teinte: "violet", icone: "piggy-bank" },
  MARKET: { nom: "Placements", teinte: "jaune", icone: "trending" },
  LOAN: { nom: "Crédit", teinte: "brun", icone: "home" },
  CARD: { nom: "Carte", teinte: "gris", icone: "card" },
};
const genre = (c: Compte) => GENRES[c.type_compte] ?? GENRES.CHECKING;

interface Props {
  p: Payload;
  maj: MiseAJour;
  ajouter: (a: Ajout) => void;
  recharger: () => Promise<unknown>;
}

export function Comptes({ p, maj, ajouter, recharger }: Props) {
  const [ouvert, setOuvert] = useState<Compte | null>(null);
  const [retrait, setRetrait] = useState<Connexion | null>(null);
  const [oubli, setOubli] = useState<Retrait | null>(null);
  const total = p.comptes.reduce((s, c) => s + avoir(c), 0);
  const dettes = p.comptes.filter((c) => c.type_compte === "LOAN").reduce((s, c) => s - avoir(c), 0);
  const connexions = maj.banques?.connexions ?? [];

  function retire(c: Compte) {
    const remettre = { id: "", nom: c.nom, banque: c.banque ?? "", type_compte: c.type_compte, solde: c.solde ?? 0, solde_au: c.solde_au ?? p.aujourd_hui };
    const annuler = () => {
      setOubli(null);
      enregistrerCompte(remettre).then(recharger, (e) => setOubli({ mot: messageErreur(e), annuler }));
    };
    setOubli({ mot: `${c.nom} est retiré.`, annuler });
  }

  // un groupe par banque, les banques reliées d'abord ; un compte sans banque va à la fin
  const groupes = new Map<string, Compte[]>(connexions.map((c) => [c.banque, []]));
  for (const c of p.comptes) {
    const b = c.banque ?? "";
    groupes.set(b, [...(groupes.get(b) ?? []), c]);
  }
  const ordre = [...groupes].sort(([a], [b]) => Number(a === "") - Number(b === ""));

  const parts = Object.entries(GENRES)
    .slice(0, 3)
    .map(([type, g]) => ({ nom: g.nom, couleur: couleur(g.teinte), valeur: p.comptes.filter((c) => c.type_compte === type).reduce((s, c) => s + Math.max(c.solde ?? 0, 0), 0) }));

  return (
    <div className="ecran">
      <h1>Comptes</h1>
      <Oubli quoi={oubli} />

      {maj.problemes.map((x) => (
        <div key={x.banque + x.message} role="alert" className="carte mt-4 flex flex-wrap items-center gap-x-4 gap-y-3 py-4! first-of-type:mt-5">
          <span aria-hidden className="rond size-9 bg-framboise text-carte">
            <Icone nom="alert-circle" taille={18} />
          </span>
          <span className="min-w-0 flex-1 basis-64 leading-snug">
            <b className="block font-semibold">{x.banque || "Mise à jour"}</b>
            <span className="text-[14.5px] text-muted">{x.message}</span>
          </span>
          {(x.expire || x.incomplet) && (
            <button onClick={() => ajouter("banque")} className="bouton petit">
              Refaire l'accord
            </button>
          )}
        </div>
      ))}

      <div className="mt-5 grid grid-cols-1 items-start gap-4 @4xl:grid-cols-13 @4xl:grid-rows-[auto_1fr]">
        <section className="carte encre @container flex min-h-[260px] flex-col @4xl:col-span-5" aria-label="Total de tes comptes">
          <div className="text-[16px] font-medium text-muted">En tout</div>
          <GrosMontant valeur={total} />
          {dettes > 0 && (
            <div className="mt-5">
              <Fait valeur={eurosRonds(dettes)} nom="de crédit, déjà retirés" />
            </div>
          )}
          <Segments className="mt-auto pt-7" parts={parts} dire={parts.map((g) => `${g.nom}, ${euros(g.valeur)}`).join(" ; ")} />
        </section>

        <div className="flex flex-col gap-6 @4xl:col-span-8 @4xl:row-span-2">
          {ordre.map(([banque, comptes]) => {
            const lien = connexions.find((c) => c.banque === banque);
            return (
              <section key={banque || "-"} className="min-w-0">
                <div className="mb-2.5 flex min-h-6 flex-wrap items-baseline justify-between gap-x-5 gap-y-0.5 px-1">
                  <h2>{banque || "Sans banque"}</h2>
                  {lien ? (
                    <Accord c={lien} auj={p.aujourd_hui} coupe={maj.problemes.some((x) => x.expire && x.banque === banque)} refaire={() => ajouter("banque")} retirer={() => setRetrait(lien)} />
                  ) : (
                    <span className="text-[13.5px] text-muted">{comptes.every((c) => c.manuel) ? "à la main" : "par fichier"}</span>
                  )}
                </div>
                {comptes.length === 0 ? (
                  <p className="carte text-muted">Clique sur « Mettre à jour » pour voir ses comptes.</p>
                ) : (
                  <ul className="grid grid-cols-2 gap-3 @2xl:gap-4">
                    {comptes.map((c) => (
                      <li key={c.id} className="min-w-0 last:odd:col-span-2">
                        <button onClick={() => setOuvert(c)} className="carte flex w-full flex-col px-5! py-5!">
                          <Rond icone={genre(c).icone} teinte={genre(c).teinte} taille={38} />
                          <span className="mt-5 block truncate text-muted" title={c.nom}>
                            {c.nom}
                          </span>
                          <span className="block text-[clamp(19px,2.9cqw,25px)] leading-tight font-bold tracking-[-0.03em]">{c.solde === null ? "Solde inconnu" : euros(c.type_compte === "LOAN" ? -Math.abs(c.solde) : c.solde)}</span>
                          <span className="mt-1 block text-[13px] text-muted">{age(c, p.aujourd_hui)}</span>
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </section>
            );
          })}
        </div>

        <Carte titre="Ajouter un compte" className="@4xl:col-span-5 @4xl:row-start-2">
          <ul className="mt-2">
            <Rangee rond={<Rond icone="link" teinte="encre" taille={40} />} nom="Relier une banque" sous="Puis un clic suffit" ouvrir={() => ajouter("banque")} />
            <Rangee rond={<Rond icone="upload" teinte="encre" taille={40} />} nom="Importer un fichier" sous="Toutes les banques" ouvrir={() => ajouter("fichier")} />
            <Rangee rond={<Rond icone="pen" teinte="encre" taille={40} />} nom="Noter à la main" sous="Livret, PEA, liquide" ouvrir={() => ajouter("manuel")} />
          </ul>
        </Carte>
      </div>

      {ouvert && <CompteALaMain compte={ouvert} fermer={() => setOuvert(null)} relire={recharger} retire={retire} />}
      {retrait && <Retirer c={retrait} fermer={() => setRetrait(null)} fini={maj.relire} />}
    </div>
  );
}

function age(c: Compte, auj: string) {
  if (!c.solde_au) return "date inconnue";
  return joursEntre(c.solde_au, auj) <= 0 ? "à jour" : `au ${jourMois(c.solde_au)}`;
}

interface PropsAccord {
  c: Connexion;
  auj: string;
  /** La banque a mis fin à l'accord, même avant sa date : l'alerte au-dessus propose déjà de le refaire. */
  coupe: boolean;
  refaire: () => void;
  retirer: () => void;
}

function Accord({ c, auj, coupe, refaire, retirer }: PropsAccord) {
  const proche = coupe || c.jours <= BIENTOT;
  return (
    <span className="flex flex-wrap items-baseline gap-x-4 text-[13.5px]">
      <span className={proche ? "font-semibold text-framboise" : "text-muted"}>
        {coupe || c.jours <= 0 ? "Accord terminé" : `reliée jusqu'au ${jourMois(c.valide_jusqu_au)}${c.valide_jusqu_au.slice(0, 4) !== auj.slice(0, 4) ? ` ${c.valide_jusqu_au.slice(0, 4)}` : ""}`}
      </span>
      {proche && !coupe && (
        <button onClick={refaire} className="lien">
          Refaire l'accord
        </button>
      )}
      <button onClick={retirer} aria-label={`Retirer ${c.banque}`} className="lien font-normal text-muted">
        Retirer
      </button>
    </span>
  );
}

function Retirer({ c, fermer, fini }: { c: Connexion; fermer: () => void; fini: () => Promise<void> }) {
  const [erreur, setErreur] = useState<string | null>(null);
  const [occupe, setOccupe] = useState(false);
  return (
    <Feuille titre={`Retirer ${c.banque} ?`} fermer={fermer}>
      <p className="leading-relaxed">L'accord prend fin et Maille ne peut plus lire ces comptes. Les opérations déjà importées restent ici.</p>
      <Erreur message={erreur} />
      <div className="mt-6 flex flex-wrap gap-3">
        <button
          disabled={occupe}
          onClick={async () => {
            setOccupe(true);
            try {
              await retirerBanque(c.id);
              await fini();
              fermer();
            } catch (e) {
              setErreur(messageErreur(e));
              setOccupe(false);
            }
          }}
          className="bouton danger"
        >
          Retirer {c.banque}
        </button>
        <button onClick={fermer} className="bouton-creux">
          Garder
        </button>
      </div>
    </Feuille>
  );
}
