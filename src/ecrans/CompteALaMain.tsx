// Un compte noté à la main (livret, PEA, assurance-vie, liquide) : seul son solde compte. Sert aussi à le corriger, et à
// renommer un compte de la banque.
import { useRef, useState } from "react";
import { Champ } from "../components/Champ";
import { Feuille } from "../components/Feuille";
import { lireMontant } from "../lib/abonnements";
import { enregistrerCompte, renommerCompte, retirerCompte, TYPES } from "../lib/banques";
import { messageErreur } from "../lib/donnees";
import { isoJour } from "../lib/format";
import type { Compte } from "../types";
import { Erreur } from "./RelierBanque";

interface Props {
  /** Absent : un nouveau compte. */
  compte?: Compte;
  fermer: () => void;
  relire: () => Promise<unknown>;
  /** Le compte vient d'être retiré. */
  retire?: (c: Compte) => void;
}

export function CompteALaMain({ compte, fermer, relire, retire }: Props) {
  const deLaBanque = compte !== undefined && !compte.manuel;
  const [nom, setNom] = useState(compte?.nom ?? "");
  const [banque, setBanque] = useState(compte?.banque ?? "");
  const [type, setType] = useState(compte?.type_compte ?? "SAVINGS");
  const [solde, setSolde] = useState(compte?.solde != null ? String(compte.solde).replace(".", ",") : "");
  const [le, setLe] = useState(isoJour(new Date()));
  const [erreur, setErreur] = useState<string | null>(null);
  const [occupe, setOccupe] = useState(false);
  const [essaye, setEssaye] = useState(false);
  const formulaire = useRef<HTMLFormElement>(null);
  const montant = lireMontant(solde);
  const manques = {
    nom: nom.trim() ? null : "Donne-lui un nom.",
    solde: Number.isFinite(montant) ? null : "Écris le montant en chiffres : 4 650.",
    le: le ? null : "Choisis un jour.",
  };
  const manque = Object.entries(manques).find(([, m]) => m)?.[0];

  async function faire(f: () => Promise<void>) {
    setOccupe(true);
    setErreur(null);
    try {
      await f();
      await relire();
      fermer();
    } catch (e) {
      setErreur(messageErreur(e));
      setOccupe(false);
    }
  }

  return (
    <Feuille titre={compte ? (deLaBanque ? "Renommer ce compte" : `Mettre ${compte.nom} à jour`) : "Noter un compte à la main"} fermer={fermer}>
      <form
        ref={formulaire}
        noValidate
        className="flex flex-col gap-4"
        onSubmit={(e) => {
          e.preventDefault();
          if (!deLaBanque && manque) {
            setEssaye(true);
            formulaire.current?.querySelector<HTMLInputElement>(`[name=${manque}]`)?.focus();
            return;
          }
          void faire(() => (deLaBanque ? renommerCompte(compte.id, nom.trim()) : enregistrerCompte({ id: compte?.id ?? "", nom, banque, type_compte: type, solde: montant, solde_au: le })));
        }}
      >
        <Champ nom="Nom" manque={essaye && !deLaBanque ? manques.nom : null}>
          <input name="nom" autoFocus={deLaBanque || !compte} aria-invalid={essaye && !deLaBanque && !!manques.nom} value={nom} onChange={(e) => setNom(e.target.value)} placeholder="Livret A, PEA, assurance-vie, liquide…" className="champ" />
          {deLaBanque && <span className="text-[14px] text-muted">Vide : le nom donné par ta banque revient.</span>}
        </Champ>
        {!deLaBanque && (
          <div className="grid grid-cols-1 gap-x-3 gap-y-4 @lg:grid-cols-2">
            <Champ nom="Type">
              <select value={type} onChange={(e) => setType(e.target.value)} className="champ">
                {TYPES.filter((t) => t.id !== "CARD").map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.nom}
                  </option>
                ))}
              </select>
            </Champ>
            <Champ nom="Banque">
              <input value={banque} onChange={(e) => setBanque(e.target.value)} placeholder="Facultatif" className="champ" />
            </Champ>
            <Champ nom={type === "LOAN" ? "Il reste à rembourser" : "Il y a dessus"} manque={essaye ? manques.solde : null}>
              <input name="solde" autoFocus={compte !== undefined} aria-invalid={essaye && !!manques.solde} inputMode="decimal" value={solde} onChange={(e) => setSolde(e.target.value)} placeholder="4 650" className="champ" />
            </Champ>
            <Champ nom="Vu le" manque={essaye ? manques.le : null}>
              <input name="le" type="date" aria-invalid={essaye && !!manques.le} value={le} max={isoJour(new Date())} onChange={(e) => setLe(e.target.value)} className="champ" />
            </Champ>
          </div>
        )}
        <Erreur message={erreur} />
        <div className="mt-1 flex flex-wrap items-center gap-4">
          <button type="submit" disabled={occupe} className="bouton">
            {compte ? "Enregistrer" : "Ajouter le compte"}
          </button>
          {compte?.manuel && (
            <button type="button" disabled={occupe} onClick={() => void faire(() => retirerCompte(compte.id).then(() => retire?.(compte)))} className="lien ml-auto text-[14.5px]">
              Retirer {compte.nom}
            </button>
          )}
        </div>
      </form>
    </Feuille>
  );
}
