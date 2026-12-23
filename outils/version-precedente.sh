#!/bin/bash
# La version publiée qu'un agent a sur son poste quand une mise à jour lui est proposée (#909).
#
# Usage : outils/version-precedente.sh            la dernière version publiée
#         outils/version-precedente.sh v0.4.18    la plus grande version publiée avant celle-ci,
#                                                 publiée ou non elle-même
# Seuls comptent les numéros X.Y.Z des versions publiées ; ni brouillon ni pré-version.
# Prérequis : gh, avec un jeton qui lit le dépôt (GH_TOKEN).
set -euo pipefail

versions=$(gh release list --limit 200 --exclude-drafts --exclude-pre-releases --json tagName --jq '.[].tagName' |
  grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V)
if [ -n "${1:-}" ]; then
  trouvee=$(printf '%s\n%s\n' "$versions" "$1" | sort -uV |
    awk -v courante="$1" '$0 == courante { print avant; exit } { avant = $0 }')
else
  trouvee=$(printf '%s\n' "$versions" | tail -n 1)
fi
[ -n "$trouvee" ] || { echo "Aucune version publiée${1:+ avant $1}." >&2; exit 1; }
echo "$trouvee"
