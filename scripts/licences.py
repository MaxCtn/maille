"""Rassemble les licences de tout ce que Maille embarque (paquets npm et crates Rust) dans LICENCES-TIERCES.txt.

    python3 scripts/licences.py        # après npm ci et cargo fetch

Échoue si une dépendance n'a pas de licence, ou une licence qui ne figure pas dans la liste acceptée.
"""

import json
import pathlib
import re
import subprocess
import sys

RACINE = pathlib.Path(__file__).resolve().parent.parent
SYSTEMES = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"]
ACCEPTEES = {
    "0BSD", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CC0-1.0", "CDLA-Permissive-2.0", "ISC", "MIT", "MIT-0",
    "MPL-2.0", "OFL-1.1", "Unicode-3.0", "Unlicense", "Zlib",
}  # fmt: skip


def acceptee(expression):
    """Vrai si l'expression SPDX se satisfait des licences acceptées : une au choix pour OR, toutes pour AND."""
    e = expression.replace("/", " OR ").replace("(", " ( ").replace(")", " ) ")
    e = re.sub(r"\s+WITH\s+\S+", "", e)
    mots = [m.lower() if m in ("OR", "AND") else m if m in "()" else str(m in ACCEPTEES) for m in e.split()]
    return bool(eval(" ".join(mots), {"__builtins__": {}}))  # que des True, False, or, and et des parenthèses


def textes(dossier):
    """Les fichiers de licence et d'attribution d'un paquet."""
    noms = re.compile(r"(licen[cs]e|copying|notice|unlicense|ofl)", re.I)
    trouves = [f for f in sorted(dossier.iterdir()) if f.is_file() and noms.match(f.name) and f.suffix.lower() not in (".rs", ".js", ".json", ".html")]
    return [f.read_text(encoding="utf-8", errors="replace").strip() for f in trouves]


def crates():
    sortie = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", *(x for s in SYSTEMES for x in ("--filter-platform", s))],
        cwd=RACINE, check=True, capture_output=True, encoding="utf-8",
    ).stdout  # fmt: skip
    donnees = json.loads(sortie)
    paquets = {p["id"]: p for p in donnees["packages"]}
    noeuds = {n["id"]: n for n in donnees["resolve"]["nodes"]}
    # ce qui finit dans l'app : ni les outils de compilation, ni les tests
    vus, a_voir = set(), list(donnees["workspace_members"])
    while a_voir:
        i = a_voir.pop()
        if i in vus:
            continue
        vus.add(i)
        a_voir += [d["pkg"] for d in noeuds[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    for i in sorted(vus - set(donnees["workspace_members"]), key=lambda i: paquets[i]["name"]):
        p = paquets[i]
        yield p["name"], p["version"], p["license"] or "", p["repository"] or "", textes(pathlib.Path(p["manifest_path"]).parent)


def npm():
    verrou = json.loads((RACINE / "package-lock.json").read_text(encoding="utf-8"))["packages"]
    for chemin, p in sorted(verrou.items()):
        if chemin and not p.get("dev") and not p.get("optional"):
            dossier = RACINE / chemin
            fiche = json.loads((dossier / "package.json").read_text(encoding="utf-8"))
            depot = fiche.get("repository", "")
            yield fiche["name"], fiche["version"], fiche.get("license", ""), depot.get("url", "") if isinstance(depot, dict) else depot, textes(dossier)


def main():
    paquets = [*npm(), *crates()]
    refusees = [f"{n} {v} : « {licence} »" for n, v, licence, _, _ in paquets if not licence or not acceptee(licence)]
    if refusees:
        sys.exit("Licences à vérifier :\n" + "\n".join(refusees))
    # un même texte (Apache-2.0, surtout) revient des centaines de fois : il est donné une fois, avec ceux qui l'utilisent
    par_texte = {}
    for n, v, licence, depot, ts in paquets:
        for t in ts or [f"Licence {licence}, sans texte joint au paquet. Voir {depot}"]:
            par_texte.setdefault(re.sub(r"\s+", " ", t), (t, []))[1].append(f"{n} {v}")
    lignes = [
        "Maille contient les logiciels suivants. Merci à leurs auteurs.",
        "Icônes : Papicons, MIT, (c) 2025 Association Papillon, https://github.com/PapillonApp/Papicons",
        "Logos : Simple Icons, CC0-1.0, https://github.com/simple-icons/simple-icons. Chaque logo reste la marque de son propriétaire.",
        "",
        *(f"{n} {v}, {licence}, {depot}".rstrip(", ") for n, v, licence, depot, _ in paquets),
    ]
    for t, noms in sorted(par_texte.values(), key=lambda x: -len(x[1])):
        lignes += ["", "=" * 100, ", ".join(sorted(set(noms))), "=" * 100, "", t]
    sortie = RACINE / "LICENCES-TIERCES.txt"
    sortie.write_text("\n".join(lignes) + "\n", encoding="utf-8", newline="\n")
    print(len(paquets), "paquets,", len(par_texte), "textes,", sortie.stat().st_size // 1024, "Ko")


if __name__ == "__main__":
    main()
