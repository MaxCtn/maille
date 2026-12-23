#!/bin/sh
# Refait les données inventées de l'app (mode exemple et démo web) : public/exemple/.
set -e
cd "$(dirname "$0")/.."
python3 fixtures/generer_donnees.py fixtures/racine
vide=$(mktemp -d)
coeur() { cargo run -q -p maille_core --bin maille-core -- "$@"; }
coeur payload fixtures/racine > public/exemple/payload.json
coeur envoi fixtures/racine > public/exemple/envoi.json
coeur payload "$vide" > public/exemple/vide.json
cp fixtures/racine/abonnements.csv public/exemple/abonnements.csv
chmod 644 public/exemple/*
rm -r "$vide"
rm -f fixtures/racine/finances.db fixtures/racine/resume.json
