#!/usr/bin/env bash
# Lance le banc et ajoute au résumé ce que CTranslate2 dit de son moteur de calcul.
# Usage : mesurer.sh [--bref] <dossier du modèle> <dossier des sons>
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
export CT2_VERBOSE=1
journal=$(mktemp)
echec=0
"$ici/target/release/essai-delai" "$@" 2> "$journal" || echec=$?
if [ "$echec" != 0 ]; then
  cat "$journal" >&2
  exit "$echec"
fi
moteur=$(grep -E 'CPU:|Selected ISA|Intel MKL|backend|Selected compute type' "$journal" | sed -E 's/^.*\[info\] +(- )?/- /' | awk '!vu[$0]++')
[ -n "$moteur" ] || { echo "ÉCHEC : CTranslate2 n'a pas dit son moteur de calcul" >&2; exit 1; }
printf '\nMoteur de calcul, selon CTranslate2 :\n\n%s\n' "$moteur" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
