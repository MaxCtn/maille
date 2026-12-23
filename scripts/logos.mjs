// Fabrique src/components/logos.ts à partir de Simple Icons (https://simpleicons.org, CC0-1.0).
//
//     npm pack simple-icons && tar xzf simple-icons-*.tgz
//     node scripts/logos.mjs package
//
// Les marques appartiennent à leurs propriétaires : un logo sert ici à reconnaître un commerçant, rien d'autre.
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

/** Logo : ce qu'il faut lire dans le nom du commerçant (majuscules, sans accents). Le premier qui colle gagne. */
const MARQUES = {
  netflix: "NETFLIX",
  spotify: "SPOTIFY",
  deezer: "DEEZER",
  youtube: "YOUTUBE",
  crunchyroll: "CRUNCHYROLL",
  hbomax: "\\bHBO\\b",
  paramountplus: "PARAMOUNT",
  twitch: "TWITCH",
  audible: "AUDIBLE",
  applemusic: "APPLE MUSIC",
  appletv: "APPLE TV",
  icloud: "ICLOUD",
  apple: "\\bAPPLE\\b|ITUNES",
  googledrive: "GOOGLE (ONE|DRIVE|STORAGE)",
  googleplay: "GOOGLE PLAY",
  google: "\\bGOOGLE\\b",
  dropbox: "DROPBOX",
  notion: "\\bNOTION\\b",
  figma: "\\bFIGMA\\b",
  github: "GITHUB",
  claude: "\\bCLAUDE\\b|ANTHROPIC",
  ovh: "\\bOVH",
  proton: "\\bPROTON",
  nordvpn: "NORDVPN|NORD VPN",
  discord: "DISCORD",
  patreon: "PATREON",
  duolingo: "DUOLINGO",
  headspace: "HEADSPACE",
  strava: "STRAVA",
  tinder: "TINDER",
  playstation: "PLAYSTATION|SONY INTERACTIVE",
  steam: "\\bSTEAM\\b",
  epicgames: "EPIC GAMES",
  ubisoft: "UBISOFT",
  roblox: "ROBLOX",
  ubereats: "UBER ?EATS",
  uber: "\\bUBER\\b",
  deliveroo: "DELIVEROO",
  justeat: "JUST ?EAT",
  mcdonalds: "\\bMC ?DO(NALD'?S?)?\\b",
  burgerking: "BURGER KING",
  kfc: "\\bKFC\\b",
  starbucks: "STARBUCKS",
  franprix: "FRANPRIX",
  monoprix: "MONOPRIX|\\bMONOP'?\\b",
  carrefour: "CARREFOUR",
  auchan: "AUCHAN",
  lidl: "\\bLIDL\\b",
  aldinord: "\\bALDI\\b",
  ikea: "\\bIKEA\\b",
  leroymerlin: "LEROY ?MERLIN",
  boulanger: "\\bBOULANGER\\b",
  darty: "\\bDARTY\\b",
  fnac: "\\bFNAC\\b",
  zara: "\\bZARA\\b",
  uniqlo: "UNIQLO",
  nike: "\\bNIKE\\b",
  adidas: "\\bADIDAS\\b",
  zalando: "ZALANDO",
  vinted: "VINTED",
  ebay: "\\bEBAY\\b",
  etsy: "\\bETSY\\b",
  sncf: "\\bSNCF\\b|\\bTGV\\b|OUIGO",
  airfrance: "AIR FRANCE",
  easyjet: "EASY ?JET",
  ryanair: "RYANAIR",
  airbnb: "AIRBNB",
  bookingdotcom: "\\bBOOKING\\b",
  shell: "\\bSHELL\\b",
  tesla: "\\bTESLA\\b",
  orange: "^ORANGE\\b",
  klarna: "KLARNA",
  lydia: "\\bLYDIA\\b",
  revolut: "REVOLUT",
  n26: "\\bN26\\b",
  wise: "^WISE\\b",
  paypal: "PAYPAL",
};

/** Un mot tout en largeur : dessiné plus grand, sinon illisible dans un petit rond. */
const LARGES = new Set(["hbomax", "appletv", "ubereats", "uber", "kfc", "zara", "ebay", "easyjet", "sncf", "ikea", "n26", "leroymerlin", "nike", "carrefour", "airfrance"]);

const dossier = path.resolve(process.argv[2] ?? "node_modules/simple-icons");
const icones = await import(pathToFileURL(path.join(dossier, "index.mjs")).href);
const { version } = JSON.parse(fs.readFileSync(path.join(dossier, "package.json"), "utf8"));

const canal = (v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
function couleur(hex) {
  const [r, g, b] = [0, 2, 4].map((i) => Number.parseInt(hex.slice(i, i + 2), 16) / 255);
  const [haut, bas] = [Math.max(r, g, b), Math.min(r, g, b)];
  const d = haut - bas;
  const teinte = d === 0 ? 0 : 60 * (haut === r ? ((g - b) / d + 6) % 6 : haut === g ? (b - r) / d + 2 : (r - g) / d + 4);
  return { lum: 0.2126 * canal(r) + 0.7152 * canal(g) + 0.0722 * canal(b), teinte, vif: d > 0.2 };
}

const lignes = Object.entries(MARQUES).map(([slug, motif]) => {
  const i = icones[`si${slug[0].toUpperCase()}${slug.slice(1)}`];
  if (!i) throw new Error(`Logo absent de Simple Icons ${version} : ${slug}`);
  const { lum, teinte, vif } = couleur(i.hex);
  // noir, presque blanc ou vert : le logo passe à l'encre, pour rester lisible jour et nuit et dans les couleurs de l'app
  const encre = lum < 0.03 || lum > 0.85 || (vif && teinte > 75 && teinte < 190);
  return `  { nom: ${JSON.stringify(i.title)}, motif: /${motif}/, fond: ${encre ? "null" : `"#${i.hex.toLowerCase()}"`}, clair: ${lum > 0.36}, large: ${LARGES.has(slug)}, trace: ${JSON.stringify(i.path)} },`;
});

const sortie = path.join(import.meta.dirname, "../src/components/logos.ts");
fs.writeFileSync(
  sortie,
  `// Logos de Simple Icons ${version} (https://simpleicons.org, CC0-1.0). Les marques appartiennent à leurs propriétaires.
// Fichier généré par scripts/logos.mjs : ne pas éditer à la main.

export interface Logo {
  nom: string;
  /** Ce qu'on lit dans le nom du commerçant (majuscules, sans accents). */
  motif: RegExp;
  /** Couleur de la marque ; null : à l'encre. */
  fond: string | null;
  /** Fond clair : le dessin est en noir. */
  clair: boolean;
  /** Tout en largeur : à dessiner plus grand. */
  large: boolean;
  trace: string;
}

export const LOGOS: Logo[] = [
${lignes.join("\n")}
];
`,
);
console.log(lignes.length, "logos,", Math.round(fs.statSync(sortie).size / 1024), "Ko ->", path.relative(process.cwd(), sortie));
