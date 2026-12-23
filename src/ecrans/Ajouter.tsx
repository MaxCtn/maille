// Les trois façons d'ajouter un compte : relier sa banque, importer un fichier, le noter à la main.
import type { MiseAJour } from "../lib/banques";
import type { Compte } from "../types";
import { CompteALaMain } from "./CompteALaMain";
import { ImporterFichier } from "./ImporterFichier";
import { RelierBanque } from "./RelierBanque";

export type Ajout = "banque" | "fichier" | "manuel";

interface Props {
  quoi: Ajout;
  comptes: Compte[];
  maj: MiseAJour;
  changer: (a: Ajout) => void;
  fermer: () => void;
  /** Relit les comptes. */
  relire: () => Promise<unknown>;
  /** Ferme et montre le mois. */
  voir: () => void;
}

export function Ajouter({ quoi, comptes, maj, changer, fermer, relire, voir }: Props) {
  if (quoi === "banque") return <RelierBanque maj={maj} fermer={fermer} voir={voir} fichier={() => changer("fichier")} />;
  if (quoi === "fichier") return <ImporterFichier comptes={comptes} fermer={fermer} relire={relire} voir={voir} />;
  return <CompteALaMain fermer={fermer} relire={relire} />;
}
