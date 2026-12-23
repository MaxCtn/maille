// Une seule façon de formater : montants, dates, mois (fr-FR).

const euro = new Intl.NumberFormat("fr-FR", { style: "currency", currency: "EUR" });
const euroRond = new Intl.NumberFormat("fr-FR", { style: "currency", currency: "EUR", maximumFractionDigits: 0 });
const nombre = new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });

/** Signe moins typographique, et pas de « −0 ». */
const moins = (t: string) => t.replace("-", "\u2212");
const net = (v: number) => (Math.abs(v) < 0.005 ? 0 : v);
export const euros = (v: number) => moins(euro.format(net(v)));
export const eurosRonds = (v: number) => moins(euroRond.format(Math.abs(v) < 0.5 ? 0 : v));
/** Montant sans symbole, pour les colonnes alignées (« 1 234,56 »). */
export const chiffres = (v: number) => moins(nombre.format(net(v)));

/** "AAAA-MM-JJ" -> Date locale à midi (évite les décalages de fuseau). */
export const jour = (iso: string) => new Date(`${iso}T12:00:00`);
export const isoJour = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

const fmtMois = new Intl.DateTimeFormat("fr-FR", { month: "long", year: "numeric" });
const fmtMoisCourt = new Intl.DateTimeFormat("fr-FR", { month: "short" });
const fmtJour = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "short" });
const fmtJourLong = new Intl.DateTimeFormat("fr-FR", { weekday: "long", day: "numeric", month: "long" });

/** "2026-11" -> "novembre 2026" */
export const nomMois = (mois: string) => fmtMois.format(jour(`${mois}-01`));
/** "2026-11" -> "nov." */
export const moisCourt = (mois: string) => fmtMoisCourt.format(jour(`${mois}-01`));
/** "2026-11-04" -> "4 nov." */
export const dateCourte = (iso: string) => fmtJour.format(jour(iso));
/** "2026-11-04" -> "mercredi 4 novembre" */
export const dateLongue = (iso: string) => fmtJourLong.format(jour(iso));

export const moisDe = (iso: string) => iso.slice(0, 7);

export function decalerMois(mois: string, n: number) {
  const [a, m] = mois.split("-").map(Number);
  const d = new Date(a, m - 1 + n, 1);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
}

export function joursEntre(a: string, b: string) {
  return Math.round((jour(b).getTime() - jour(a).getTime()) / 86_400_000);
}

/** « de décembre », « d'octobre ». */
export const de = (mot: string) => (/^[aeiouyhéèêàâîôûœ]/i.test(mot) ? `d'${mot}` : `de ${mot}`);
/** « a, b et c » */
export const enPhrase = (l: string[]) => (l.length < 2 ? l.join("") : `${l.slice(0, -1).join(", ")} et ${l[l.length - 1]}`);
export const majuscule = (s: string) => s.replace(/^./, (l) => l.toUpperCase());
/** « 28 décembre » (avec l'année si ce n'est pas celle de `auj`). */
const fmtJourMois = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "long" });
export const jourMois = (iso: string) => fmtJourMois.format(jour(iso)).replace(/^1 /, "1er ");

/** Libellé de commerçant lisible : « CARREFOUR CITY » -> « Carrefour City ». */
export function titre(s: string) {
  return s.toLowerCase().replace(/(^|[\s'-])(\p{L})/gu, (_, sep, l) => sep + l.toUpperCase());
}

/** « 1 opération », « 1 234 opérations ». */
export const compter = (n: number, un: string, plusieurs = `${un}s`) => `${n.toLocaleString("fr-FR")} ${n > 1 ? plusieurs : un}`;

/** Texte cherchable, sans accents ni casse, comme les libellés normalisés de la banque. */
export const plier = (s: string) => s.normalize("NFKD").replace(/[^\x20-\x7e]/g, "").toUpperCase();

/** « aujourd'hui », « demain », « dans 5 j ». */
export const dans = (jours: number) => (jours <= 0 ? "aujourd'hui" : jours === 1 ? "demain" : `dans ${jours} j`);
