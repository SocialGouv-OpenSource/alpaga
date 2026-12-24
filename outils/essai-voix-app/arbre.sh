#!/usr/bin/env bash
# L'arbre de ce qui se compile ici : l'app et le banc, sans le pilote ni ce workflow. C'est la clé de
# l'installateur gardé. Avec un arbre annoncé, échoue si ce n'est pas celui-là : un installateur
# d'avant ne peut pas passer pour celui de ces sources.
#   arbre.sh [arbre annoncé]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
index=$(mktemp -d)
trap 'rm -rf "$index"' EXIT
export GIT_INDEX_FILE="$index/index"
git read-tree HEAD
git rm -r -q -f --cached outils/essai-voix-app .github/workflows/essai-voix-windows.yml
arbre=$(git write-tree)
if [ "$#" -eq 0 ]; then
  echo "$arbre"
elif [ "$arbre" = "$1" ]; then
  echo "Arbre de l'app et du banc : $arbre, celui annoncé."
else
  echo "::error::Arbre annoncé : $1. Celui de l'app et du banc : $arbre. Rien ne se compile."
  exit 1
fi
