// Importer un relevé téléchargé sur le site de la banque : dépôt, aperçu tel que Maille l'a compris, compte d'arrivée.
// Ré-importer le même fichier ne crée pas de doublon. Un CSV inconnu : on montre ses colonnes, la personne les nomme.
import { useState } from "react";
import { Depot } from "../components/Depot";
import { Feuille } from "../components/Feuille";
import { lireMontant } from "../lib/abonnements";
import { type Apercu, apercu, type BilanFichier, type Cible, type Correspondance, importer, lireReleve, type Releve, TYPES } from "../lib/banques";
import { messageErreur } from "../lib/donnees";
import { compter, dateCourte, euros, isoJour } from "../lib/format";
import type { Compte } from "../types";
import { Erreur } from "./RelierBanque";

/** Pages d'aide officielles qui disent où cliquer. */
const AIDES: [string, string][] = [
  ["Banque Populaire", "https://www.banquepopulaire.fr/faq-particuliers/comptes-et-documents/operations/comment-exporter-mes-operations/"],
  ["BoursoBank", "https://www.boursobank.com/aide-en-ligne/banque/releves-et-documents-bancaires/question/comment-et-sous-quels-formats-puis-je-exporter-mes-mouvements-de-compte-et-de-carte-bancaire-26780"],
  ["Caisse d'Épargne", "https://www.caisse-epargne.fr/faq-particuliers/comptes-et-documents/operations/comment-exporter-mes-operations/"],
  ["La Banque Postale", "https://www.labanquepostale.fr/particulier/faq-centre-aide/comptes-et-cartes/comptes-bancaires/format-telechargement-detail-operations.html"],
  ["N26", "https://support.n26.com/en-eu/payments-transfers-and-withdrawals/balance-and-limits/how-to-get-bank-statement-n26"],
  ["Sumeria", "https://support.sumeria.eu/l/en/article/wrvjvyqk53-relev-s-de-compte"],
];

interface Props {
  comptes: Compte[];
  fermer: () => void;
  relire: () => Promise<unknown>;
  voir: () => void;
}

export function ImporterFichier({ comptes, fermer, relire, voir }: Props) {
  const [releve, setReleve] = useState<Releve | null>(null);
  const [vue, setVue] = useState<Apercu | null>(null);
  const [colonnes, setColonnes] = useState<Correspondance | null>(null);
  const [bilan, setBilan] = useState<BilanFichier | null>(null);
  const [erreur, setErreur] = useState<string | null>(null);
  const [occupe, setOccupe] = useState(false);

  async function faire(f: () => Promise<void>) {
    setOccupe(true);
    setErreur(null);
    try {
      await f();
    } catch (e) {
      setErreur(messageErreur(e));
    }
    setOccupe(false);
  }
  const recevoir = (f: File) =>
    void faire(async () => {
      if (f.size > 20 * 1024 * 1024) throw new Error("Ce fichier dépasse 20 Mo. Télécharge une période plus courte.");
      const r = await lireReleve(f);
      const v = await apercu(r, null);
      setReleve(r);
      setColonnes(v.correspondance);
      setVue(v);
    });
  const recommencer = () => {
    setReleve(null);
    setVue(null);
    setBilan(null);
    setErreur(null);
  };

  if (bilan) {
    return (
      <Feuille titre={bilan.ajoutees ? compter(bilan.ajoutees, "opération ajoutée", "opérations ajoutées") : "Tout était déjà là"} fermer={fermer}>
        <p className="leading-relaxed text-muted">
          {[
            bilan.deja_la > 0 && bilan.ajoutees > 0 && compter(bilan.deja_la, "était déjà là, rien n'est en double.", "étaient déjà là, rien n'est en double."),
            bilan.illisibles > 0 && compter(bilan.illisibles, "ligne n'a pas pu être lue.", "lignes n'ont pas pu être lues."),
            "Le mois prochain, dépose le nouveau fichier : seul ce qui manque est ajouté.",
          ]
            .filter(Boolean)
            .join(" ")}
        </p>
        <div className="mt-7 flex flex-wrap gap-3">
          <button onClick={voir} className="bouton">
            Voir mon mois
          </button>
          <button onClick={recommencer} className="bouton-creux">
            Importer un autre fichier
          </button>
        </div>
      </Feuille>
    );
  }

  if (!vue || !releve) {
    return (
      <Feuille titre="Importer un fichier de ta banque" fermer={fermer}>
        <Depot accepte=".csv,.ofx,.qfx,.qif,.txt,.tsv" attente={occupe ? "Lecture" : null} titre="Dépose ton relevé ici" recevoir={recevoir}>
          OFX, CSV ou QIF. Il reste sur ton ordinateur.
        </Depot>
        <Erreur message={erreur} />
        <h3 className="mt-7 font-semibold">Où le trouver</h3>
        <p className="mt-1 leading-relaxed text-muted">
          Sur le site de ta banque, « Télécharger » ou « Exporter » près de tes opérations. Prends la période la plus longue.
        </p>
        <p className="mt-3 flex flex-wrap gap-2">
          {AIDES.map(([nom, url]) => (
            <a key={nom} href={url} target="_blank" rel="noopener noreferrer" className="bouton-creux petit">
              {nom}
            </a>
          ))}
        </p>
      </Feuille>
    );
  }

  return (
    <Feuille titre={vue.nb ? compter(vue.nb, "opération") + periode(vue) : "Aide Maille à lire ce fichier"} fermer={fermer} retour={recommencer}>
      {vue.nb > 0 && (
        <ul>
          {vue.operations.slice(0, 5).map((o, i) => (
            <li key={i} className="grid grid-cols-[62px_minmax(0,1fr)_auto] gap-x-3 border-t border-line py-2 first:border-0">
              <span className="text-muted">{dateCourte(o.date)}</span>
              <span className="truncate" title={o.libelle}>
                {o.libelle}
              </span>
              <span className="font-semibold">{o.montant > 0 ? "+" : ""}{euros(o.montant)}</span>
            </li>
          ))}
        </ul>
      )}
      {vue.format === "csv" && (
        <Colonnes
          key={releve.nom}
          vue={vue}
          depart={colonnes}
          changer={(c) =>
            void faire(async () => {
              setColonnes(c);
              setVue(await apercu(releve, c));
            })
          }
        />
      )}
      <Erreur message={erreur} />
      {vue.nb > 0 && (
        <Arrivee
          vue={vue}
          comptes={comptes.filter((c) => !c.manuel)}
          occupe={occupe}
          envoyer={(cible) =>
            void faire(async () => {
              const b = await importer(releve, vue.format === "csv" ? colonnes : null, cible);
              await relire();
              setBilan(b);
            })
          }
        />
      )}
    </Feuille>
  );
}

const periode = ({ du, au }: Apercu) => (!du || !au ? "" : du === au ? `, le ${dateCourte(du)}` : `, du ${dateCourte(du)} au ${dateCourte(au)}`);

type Role = "" | "date" | "libelle" | "montant" | "debit" | "credit";
const ROLES: [Role, string][] = [
  ["", "Ignorer"],
  ["date", "Date"],
  ["libelle", "Libellé"],
  ["montant", "Montant"],
  ["debit", "Débit"],
  ["credit", "Crédit"],
];

/** Les colonnes du CSV et leur rôle : replié quand Maille a compris, ouvert sinon. */
function Colonnes({ vue, depart, changer }: { vue: Apercu; depart: Correspondance | null; changer: (c: Correspondance) => void }) {
  const [ouvert, setOuvert] = useState(!depart);
  const n = Math.max(vue.colonnes.length, ...vue.lignes.map((l) => l.length));
  const [roles, setRoles] = useState<Role[]>(() =>
    Array.from({ length: n }, (_, i) =>
      depart?.date === i ? "date" : depart?.libelle.includes(i) ? "libelle" : depart?.montant === i ? "montant" : depart?.debit === i ? "debit" : depart?.credit === i ? "credit" : "",
    ),
  );
  const de = (r: Role) => roles.flatMap((x, i) => (x === r ? [i] : []));
  function choisir(i: number, r: Role) {
    // une seule colonne par rôle, sauf le libellé qui peut en réunir plusieurs
    const suite = roles.map((x, k) => (k === i ? r : x === r && r !== "libelle" ? "" : x));
    setRoles(suite);
    const ou = (r: Role) => (suite.includes(r) ? suite.indexOf(r) : null);
    if (ou("date") === null || !suite.includes("libelle") || (ou("montant") === null && ou("debit") === null && ou("credit") === null)) return;
    changer({ date: ou("date")!, libelle: suite.flatMap((x, k) => (x === "libelle" ? [k] : [])), montant: ou("montant"), debit: ou("debit"), credit: ou("credit"), date_operation: null });
  }
  if (!ouvert) {
    return (
      <button onClick={() => setOuvert(true)} className="lien mt-3 text-[14.5px]">
        Ce n'est pas juste ? Choisir les colonnes
      </button>
    );
  }
  const manque = [!de("date").length && "la date", !de("libelle").length && "le libellé", !["montant", "debit", "credit"].some((r) => de(r as Role).length) && "le montant (ou débit et crédit)"].filter(Boolean);
  return (
    <div className="mt-3">
      <p className="mb-2.5 text-[14.5px] text-muted">{manque.length ? `Dis à quoi sert chaque colonne. Il manque ${manque.join(", ")}.` : "Dis à quoi sert chaque colonne."}</p>
      <div className="overflow-x-auto pb-2">
        <table className="border-separate border-spacing-x-1.5 text-[13.5px]">
          <thead>
            <tr>
              {roles.map((r, i) => (
                <th key={i} className="text-left font-normal">
                  <select value={r} onChange={(e) => choisir(i, e.target.value as Role)} aria-label={`Rôle de la colonne ${vue.colonnes[i] || i + 1}`} className={`champ !min-h-9 w-[124px] text-[13.5px] ${r ? "font-semibold" : "text-muted"}`}>
                    {ROLES.map(([id, nom]) => (
                      <option key={id} value={id}>
                        {nom}
                      </option>
                    ))}
                  </select>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {[...(vue.colonnes.length ? [vue.colonnes] : []), ...vue.lignes.slice(0, 4)].map((l, i) => (
              <tr key={i} className={i === 0 && vue.colonnes.length ? "text-muted" : ""}>
                {roles.map((_, k) => (
                  <td key={k} className="max-w-[124px] truncate px-3.5 py-1">
                    {l[k] ?? ""}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

/** Dans quel compte ranger ces opérations, et combien il y a dessus. */
function Arrivee({ vue, comptes, occupe, envoyer }: { vue: Apercu; comptes: Compte[]; occupe: boolean; envoyer: (c: Cible) => void }) {
  const [id, setId] = useState(comptes.find((c) => vue.banque && c.banque === vue.banque)?.id ?? comptes[0]?.id ?? "");
  const [nom, setNom] = useState("");
  const [banque, setBanque] = useState(vue.banque ?? "");
  const [type, setType] = useState(vue.type_compte ?? "CHECKING");
  const [solde, setSolde] = useState("");
  const montant = lireMontant(solde);
  const existant = comptes.find((c) => c.id === id);
  const soldeFaux = solde.trim() !== "" && !Number.isFinite(montant);
  return (
    <form
      className="mt-6 flex flex-col gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        const connu = Number.isFinite(montant);
        envoyer({
          compte_id: existant?.id ?? null,
          nom: existant?.nom ?? (nom.trim() || TYPES.find((t) => t.id === type)!.nom),
          type_compte: existant?.type_compte ?? type,
          banque: existant?.banque ?? banque.trim(),
          solde: connu ? montant : vue.solde,
          solde_au: connu ? isoJour(new Date()) : vue.solde_au,
        });
      }}
    >
      {comptes.length > 0 && (
        <label className="flex flex-col gap-1.5">
          <span className="text-[14px] font-medium">Ranger dans</span>
          <select value={id} onChange={(e) => setId(e.target.value)} className="champ">
            {comptes.map((c) => (
              <option key={c.id} value={c.id}>
                {[c.nom, c.banque].filter(Boolean).join(", ")}
              </option>
            ))}
            <option value="">Un nouveau compte</option>
          </select>
        </label>
      )}
      {!existant && (
        <div className="grid grid-cols-1 gap-3 @lg:grid-cols-2">
          <label className="flex flex-col gap-1.5">
            <span className="text-[14px] font-medium">Banque</span>
            <input value={banque} onChange={(e) => setBanque(e.target.value)} placeholder="Sa banque" className="champ" />
          </label>
          <label className="flex flex-col gap-1.5">
            <span className="text-[14px] font-medium">Type</span>
            <select value={type} onChange={(e) => setType(e.target.value)} className="champ">
              {TYPES.filter((t) => ["CHECKING", "SAVINGS", "CARD"].includes(t.id)).map((t) => (
                <option key={t.id} value={t.id}>
                  {t.nom}
                </option>
              ))}
            </select>
          </label>
          <label className="flex flex-col gap-1.5 @lg:col-span-2">
            <span className="text-[14px] font-medium">Nom</span>
            <input value={nom} onChange={(e) => setNom(e.target.value)} placeholder={TYPES.find((t) => t.id === type)!.nom} className="champ" />
          </label>
        </div>
      )}
      {vue.solde === null && (
        <label className="flex flex-col gap-1.5">
          <span className="text-[14px] font-medium">Combien il y a dessus aujourd'hui</span>
          <input inputMode="decimal" value={solde} onChange={(e) => setSolde(e.target.value)} placeholder="1 284,37" className="champ" aria-invalid={soldeFaux} />
          <span className={`text-[14px] ${soldeFaux ? "text-framboise" : "text-muted"}`}>{soldeFaux ? "Ce n'est pas un montant." : "Ton fichier ne le dit pas."}</span>
        </label>
      )}
      <button type="submit" disabled={occupe || soldeFaux} className="bouton self-start">
        {occupe ? "Import en cours" : `Importer ${compter(vue.nb, "opération")}`}
      </button>
    </form>
  );
}
