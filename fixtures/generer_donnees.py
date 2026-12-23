"""Fabrique une racine Maille avec des donnees INVENTEES (aucune vraie donnee bancaire).

    python3 fixtures/generer_donnees.py fixtures/racine

Format : exports/operations-AAAA-MM-JJ.csv, exports/comptes-AAAA-MM-JJ.csv, regles.csv, abonnements.csv.
Les dates suivent la date du jour, pour que le mois courant ait toujours des donnees.
Les deux formats de carte sont presents : debit immediat (une ligne par achat sur le compte courant) au debut,
puis debit differe : un releve mensuel, et le detail de chaque achat.
"""

import calendar
import csv
import datetime as dt
import json
import pathlib
import random
import shutil
import sys

R = random.Random(42)
TODAY = dt.date.today()


def _jour(n):
    """Date relative au jour de génération : l'écran Abonnements montre ainsi une offre gratuite,
    un abonnement arrêté récemment et un autre qui commence bientôt."""
    return (TODAY + dt.timedelta(days=n)).isoformat()


ABONNEMENTS = f'''nom;montant;rythme;jour;mois;categorie;debut;fin;note
# Données inventées. Deux pièges voulus : un abonnement résilié encore prélevé, un autre dont le prix a monté.
Loyer;690;mois;5;;Logement et énergie;;;
Navigo;86,40;mois;6;;Transports;;;
Électricité;62;mois;12;;Logement et énergie;;;
Cours de yoga;29;mois;18;;Sport;;;
Forfait mobile;15,99;mois;15;;Télécom et internet;;;
Netflix;13,49;mois;3;;Abonnements;;;
Deezer;10,99;mois;11;;Abonnements;;;
Headspace;6,49;mois;20;;Abonnements;;;À résilier
Stockage photos;1,99;mois;8;;Abonnements;;;
Dropbox;9,99;mois;24;;Abonnements;;;
Duolingo;12,99;mois;27;;Études;;{_jour(9)};Fin de l'essai
Assurance vélo;64,80;an;14;4;Assurances;;;
NordVPN;59,88;an;2;9;Abonnements;;;
Carte jeune;49;an;;;Transports;;;
Audible;0;mois;;;Abonnements;{_jour(-10)};;Gratuit 3 mois, puis 9,99 € par mois
Club Altitude;24,90;mois;2;;Sport;;{_jour(-32)};
Crunchyroll;6,99;mois;;;Abonnements;;{_jour(-25)};Série finie
Abonnement presse;7,99;mois;;;Abonnements;{_jour(20)};;Offre de bienvenue
'''

START = dt.date(TODAY.year - 1, TODAY.month, 1) - dt.timedelta(days=62)
DEFERRED_FROM = (TODAY.replace(day=1) - dt.timedelta(days=100)).replace(day=1)  # passage au debit differe
NAVIGO_FROM = START + dt.timedelta(days=150)  # le passe Navigo commence en cours d'historique
F = ["compte_id", "compte", "type_compte", "date", "date_operation", "montant", "libelle", "libelle_brut",
     "type", "categorie", "a_venir"]
COURANT, LIVRET, LDDS = "00012345601", "00012345650", "00012345651"

CARTE = [  # commercant, montant min, max, achats par mois
    ("FRANPRIX NANTES", 8, 46, 6), ("INTERMARCHE MONTREUIL", 12, 70, 3), ("BIOCOOP REPUBLIQUE", 6, 38, 3),
    ("FOURNIL DES LILAS", 2, 9, 9), ("SNCF CONNECT", 18, 96, 1), ("ESSO EXPRESS", 35, 72, 1),
    ("JUST EAT", 14, 32, 3), ("STARBUCKS GARE", 6, 14, 1), ("DARTY", 9, 84, 2), ("KIABI", 15, 120, 0.4),
    ("FNAC REPUBLIQUE", 12, 60, 0.4), ("KRYS OPTIQUE", 5, 28, 1), ("PATHE BEAUGRENELLE", 11, 24, 1),
    ("LA TABLE ZEPHYR", 18, 54, 2), ("BRASSERIE LA RONDE", 14, 41, 1.5), ("RATP NAVIGO", 86.40, 86.40, 0),
    ("UNIQLO OPERA", 25, 90, 0.5), ("LEROY MERLIN", 12, 140, 0.3), ("PICARD SURGELES", 9, 35, 1),
    # commercants que les regles par defaut ne connaissent pas : ils alimentent l'ecran « A classer »
    ("ZETTLE LA CAVE DE PAUL", 12, 38, 1), ("PAYPAL VINTED", 8, 45, 1), ("SQ ATELIER KOKO", 20, 65, 0.5),
    ("ASSOCIATION ESCALADE", 15, 15, 0.3), ("ALIGRE FRUITS", 6, 22, 2),
]
ABOS = [  # libelle, montant, jour, moyen
    ("PRLV SEPA FONCIA GESTION", -690.00, 5, "ORDER"), ("PRLV SEPA ENGIE HOME", -62.00, 12, "ORDER"),
    ("PRLV SEPA FREE MOBILE", -15.99, 15, "ORDER"), ("PRLV SEPA SOSH", -16.99, 8, "ORDER"),
    ("PRLV SEPA MAIF ASSURANCE HABITATION", -17.30, 10, "ORDER"), ("PRLV SEPA CLUB ALTITUDE", -24.90, 2, "ORDER"),
    ("PRLV SEPA NAVIGO ANNUEL", -86.40, 6, "ORDER"),
]
rows, a_venir = [], []


def day(y, m, d):
    return dt.date(y, m, min(d, calendar.monthrange(y, m)[1]))


def months():
    d = START.replace(day=1)
    while d <= TODAY:
        yield d.year, d.month
        d = (d + dt.timedelta(days=32)).replace(day=1)


def add(compte, kind, date, montant, libelle, wtype="UNKNOWN", achat=None, coming=False):
    row = {"compte_id": compte, "compte": {"CHECKING": "COMPTE COURANT", "SAVINGS": "LIVRET", "CARD": "CARTE"}[kind],
           "type_compte": kind, "date": date.isoformat(), "date_operation": (achat or date).isoformat(),
           "montant": f"{montant:.2f}".replace(".", ","), "libelle": libelle, "libelle_brut": libelle, "type": wtype,
           "categorie": "", "a_venir": "oui" if coming else ""}
    (a_venir if coming else rows).append(row)


for y, m in months():
    last = calendar.monthrange(y, m)[1]
    pay = day(y, m, 28)
    if pay <= TODAY:
        add(COURANT, "CHECKING", pay, round(2150 + R.uniform(-40, 60), 2), f"VIR SEPA ACME INDUSTRIES SALAIRE {calendar.month_abbr[m].upper()}", "TRANSFER")
    for libelle, montant, jour, wtype in ABOS:
        d = day(y, m, jour)
        if "NAVIGO" in libelle and d < NAVIGO_FROM:
            continue
        if d <= TODAY:
            add(COURANT, "CHECKING", d, montant if "ENGIE" not in libelle else round(montant * R.uniform(0.8, 1.3), 2), libelle, wtype)
        elif d <= TODAY + dt.timedelta(days=20):
            add(COURANT, "CHECKING", d, montant, libelle, wtype, coming=True)
    epargne = day(y, m, 29)
    if epargne <= TODAY:
        add(COURANT, "CHECKING", epargne, -175.0, "VIR LIVRET A EPARGNE MENSUELLE", "TRANSFER")
        add(LIVRET, "SAVINGS", epargne, 175.0, "VIR DE COMPTE COURANT", "TRANSFER")
        add(COURANT, "CHECKING", epargne, -75.0, "VIR SEPA RAMIFY", "TRANSFER")
    if m in (3, 8) and day(y, m, 3) <= TODAY:  # retraits ponctuels du livret
        add(LIVRET, "SAVINGS", day(y, m, 3), -250.0, "VIR VERS COMPTE COURANT", "TRANSFER")
        add(COURANT, "CHECKING", day(y, m, 4), 250.0, "VIR DE LIVRET A", "TRANSFER")
    if R.random() < 0.5 and day(y, m, 18) <= TODAY:
        add(COURANT, "CHECKING", day(y, m, 18), round(-R.uniform(20, 60), 2), "VIR INST LUCAS MARTIN REMBOURSEMENT", "INSTANT")
    if R.random() < 0.3 and day(y, m, 9) <= TODAY:
        add(COURANT, "CHECKING", day(y, m, 9), -65.0, "RETRAIT DAB 09/10 RENNES", "WITHDRAWAL")
    if m == 12 and day(y, m, 20) <= TODAY:
        add(COURANT, "CHECKING", day(y, m, 20), 150.0, "VIR SEPA MAMIE CADEAU NOEL", "TRANSFER")

    # achats carte du mois
    achats = []
    for libelle, lo, hi, per_month in CARTE:
        n = int(per_month) + (1 if R.random() < per_month - int(per_month) else 0)
        for _ in range(n):
            d = day(y, m, R.randint(1, last))
            if d <= TODAY:
                achats.append((d, -round(R.uniform(lo, hi), 2), libelle))
    if day(y, m, 3) <= TODAY:
        achats.append((day(y, m, 3), -13.49, "NETFLIX.COM"))
        achats.append((day(y, m, 11), -12.49 if (TODAY - day(y, m, 11)).days < 100 else -10.99, "DEEZER.COM"))
    achats = [a for a in achats if a[0] <= TODAY]
    first = dt.date(y, m, 1)
    if first < DEFERRED_FROM:  # debit immediat : une ligne par achat sur le compte courant
        for d, montant, libelle in achats:
            add(COURANT, "CHECKING", d, montant, f"CARTE {d:%d/%m} {libelle}")
    else:  # debit differe : releve en fin de mois, puis chaque achat
        debit = day(y, m, last)
        total = round(sum(a[1] for a in achats), 2)
        if debit <= TODAY:
            add(COURANT, "CHECKING", debit, total, f"CARTE DEBIT DIFFERE {m:02}/{y}", "CARD_SUMMARY")
        for d, montant, libelle in achats:
            add(COURANT + "-CB", "CARD", debit, montant, libelle, "DEFERRED_CARD", achat=d)

out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "fixtures/racine")
shutil.rmtree(out, ignore_errors=True)
(out / "exports").mkdir(parents=True)
(out / "abonnements.csv").write_text(ABONNEMENTS, encoding="utf-8")  # écran « Abonnements »
stamp = TODAY.isoformat()
with open(out / "exports" / f"operations-{stamp}.csv", "w", newline="", encoding="utf-8-sig") as f:
    w = csv.DictWriter(f, fieldnames=F, delimiter=";")
    w.writeheader()
    w.writerows(rows + a_venir)
with open(out / "exports" / f"comptes-{stamp}.csv", "w", newline="", encoding="utf-8-sig") as f:
    w = csv.writer(f, delimiter=";")
    w.writerow(["compte_id", "compte", "type_compte", "solde", "devise", "banque", "solde_au"])
    w.writerow([COURANT, "Compte courant", "CHECKING", "1284,37", "EUR", "Banque des Lilas", stamp])
    w.writerow([LIVRET, "Livret A", "SAVINGS", "4650,00", "EUR", "Banque des Lilas", stamp])
    w.writerow([LDDS, "LDDS", "SAVINGS", "1380,00", "EUR", "Banque des Lilas", stamp])
(out / "comptes.json").write_text(json.dumps({"manuels": [
    {"id": "M-1", "nom": "PEA", "banque": "Courtier Exemple", "type_compte": "MARKET", "solde": 3240.0, "solde_au": _jour(-21)},
], "noms": {}}, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
(out / "regles.csv").write_text(
    "motif;categorie;sens;moyen\n"
    "FOURNIL DES LILAS;Courses\nLA TABLE ZEPHYR;Restaurants et sorties\nCLUB ALTITUDE;Sport\n"
    "RATP;Transports\n", encoding="utf-8")
print(f"{len(rows)} operations, {len(a_venir)} a venir -> {out}")
