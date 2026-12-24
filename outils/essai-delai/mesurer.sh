#!/usr/bin/env bash
# Lance le banc. Ce que CTranslate2 dit de son moteur passe par un fichier : le banc l'y relit
# dès que le modèle est chargé, avant toute mesure.
# Usage : mesurer.sh [--bref] <dossier du modèle> <dossier des sons>
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
JOURNAL_MOTEUR=$(mktemp)
# Le banc est un programme de Windows : il lui faut un chemin de Windows.
if command -v cygpath > /dev/null; then JOURNAL_MOTEUR=$(cygpath -m "$JOURNAL_MOTEUR"); fi
export JOURNAL_MOTEUR CT2_VERBOSE=1
"$ici/target/release/essai-delai" "$@" 2> "$JOURNAL_MOTEUR" || { echec=$?; cat "$JOURNAL_MOTEUR" >&2; exit "$echec"; }
