"""Fabrique src/components/icones.ts à partir des SVG de Papicons (MIT, © 2025 Association Papillon).

    git clone --depth 1 https://github.com/PapillonApp/Papicons /tmp/papicons
    python3 scripts/icones.py /tmp/papicons/icons
"""

import json
import pathlib
import sys
import xml.etree.ElementTree as ET

# nom dans l'app = nom du fichier Papicons
NOMS = """accessibility add alert-circle apple archive arrow-down arrow-down-box arrow-left-down arrow-right-up arrow-up
arrow-up-box bag bell bolt bus calendar car card check check-circle chevron-down chevron-left chevron-right clock compass
copy cross cross-circle cutlery download emoji external-link eye folder gears globe graduation-hat grid heart help-circle
home info lightbulb link list lock map-pin metro minus moon paper pen phone pie piggy-bank pillar play screen-sharing search
sparkles star sun tag text-bubble trash trending unlock upload user video walk""".split()

FORMES = {"path", "rect", "circle", "ellipse", "polygon"}
ATTRS = {"d", "x", "y", "width", "height", "rx", "ry", "cx", "cy", "r", "points", "transform", "fill-rule", "clip-rule"}
JSX = {"fill-rule": "fillRule", "clip-rule": "clipRule"}


def lire(chemin):
    svg = ET.parse(chemin).getroot()
    formes = []
    for el in svg.iter():
        nom = el.tag.split("}")[-1]
        if nom in FORMES:
            formes.append([nom, {JSX.get(k, k): v for k, v in el.attrib.items() if k in ATTRS}])
    return {"v": svg.get("viewBox"), "e": formes}


dossier = pathlib.Path(sys.argv[1])
icones = {n: lire(dossier / f"{n}.svg") for n in NOMS}
corps = ",".join(f"{json.dumps(n)}:{json.dumps(i, separators=(',', ':'))}" for n, i in icones.items())
sortie = pathlib.Path(__file__).parent.parent / "src/components/icones.ts"
sortie.write_text(
    "// Icônes Papicons (https://github.com/PapillonApp/Papicons, MIT, © 2025 Association Papillon) : pleines, une couleur.\n"
    "// Fichier généré par scripts/icones.py : ne pas éditer à la main.\n\n"
    f"export const ICONES = {{{corps}}} as const satisfies Record<string, {{ v: string; e: readonly (readonly [string, object])[] }}>;\n\n"
    "export type NomIcone = keyof typeof ICONES;\n"
)
print(len(icones), "icônes ->", sortie)
