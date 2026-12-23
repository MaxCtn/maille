// Montant animé : les chiffres roulent jusqu'à la valeur (NumberFlow, MIT). À l'ouverture, ils partent de 0.
// Signe moins typographique en préfixe, pour garder « − » au lieu du tiret de l'Intl.
import NumberFlow from "@number-flow/react";
import { useEffect, useState } from "react";

const FORMAT = { style: "currency", currency: "EUR" } as const;
const FORMAT_ROND = { style: "currency", currency: "EUR", maximumFractionDigits: 0 } as const;

interface Props {
  valeur: number;
  /** Affiche « + » devant un montant positif. */
  signe?: boolean;
  ronds?: boolean;
  /** Au clavier : la valeur change sans rouler. */
  immediat?: boolean;
  className?: string;
}

export function Montant({ valeur, signe = false, ronds = false, immediat = false, className }: Props) {
  const [affichee, setAffichee] = useState(immediat ? valeur : 0);
  useEffect(() => setAffichee(valeur), [valeur]);
  const v = Math.abs(affichee) < 0.005 ? 0 : affichee;
  const prefixe = v < 0 ? "−" : signe && v > 0 ? "+" : "";
  return (
    <NumberFlow
      value={Math.abs(v)}
      prefix={prefixe}
      locales="fr-FR"
      format={ronds ? FORMAT_ROND : FORMAT}
      animated={!immediat}
      transformTiming={{ duration: 900, easing: "cubic-bezier(0.23, 1, 0.32, 1)" }}
      spinTiming={{ duration: 900, easing: "cubic-bezier(0.23, 1, 0.32, 1)" }}
      className={className}
      style={{ "--number-flow-mask-height": "0.08em" } as React.CSSProperties}
      aria-label={`${prefixe}${Math.abs(valeur).toLocaleString("fr-FR", { maximumFractionDigits: ronds ? 0 : 2 })} euros`}
    />
  );
}
