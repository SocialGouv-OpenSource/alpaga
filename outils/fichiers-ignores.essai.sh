#!/bin/bash
# Essai de `outils/fichiers-ignores.sh` (#1348), dans un dépôt jetable. Lancé par le workflow
# « Contenu interdit ».
#
#   outils/fichiers-ignores.essai.sh
#
# Quatre cas : un dépôt sain ; un fichier ignoré ajouté de force ; une branche qui retire la
# règle de `.gitignore` pour se couvrir, lue sans la base puis avec elle.
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/fichiers-ignores.sh"
dossier=$(mktemp -d)
trap 'rm -rf "$dossier"' EXIT
cd "$dossier"

g() { git -c user.name=essai -c user.email=essai@exemple.fr -c commit.gpgsign=false "$@"; }

git init -q -b main .
mkdir outils
cp "$script" outils/fichiers-ignores.sh
printf '/.outil/\n' > .gitignore
echo contenu > fichier
g add -A
g commit -q -m "dépôt sain"

echecs=0
# attendu <nom du cas> <code attendu> <texte attendu dans la sortie, ou vide> [arguments]
attendu() {
  local nom=$1 code_voulu=$2 texte=$3 code=0 sortie
  shift 3
  sortie=$(outils/fichiers-ignores.sh "$@" 2>&1) || code=$?
  if [ "$code" != "$code_voulu" ]; then
    echo "ÉCHEC, $nom : code $code, attendu $code_voulu." >&2
    echo "$sortie" >&2
    echecs=$((echecs + 1))
  elif [ -n "$texte" ] && ! printf '%s\n' "$sortie" | grep -q -F -x "$texte"; then
    echo "ÉCHEC, $nom : « $texte » n'est pas nommé." >&2
    echo "$sortie" >&2
    echecs=$((echecs + 1))
  fi
}

attendu "dépôt sain" 0 ""
attendu "dépôt sain, avec la base" 0 "" main

# Un programme posé de force dans le dossier ignoré d'un outil.
g checkout -q -b force
mkdir -p .outil/bin
echo faux > .outil/bin/programme
g add -f .outil/bin/programme
g commit -q -m "fichier ignoré, ajouté de force"
attendu "fichier ajouté de force" 1 ".outil/bin/programme"
attendu "fichier ajouté de force, avec la base" 1 ".outil/bin/programme" main

# La même branche retire la règle de .gitignore : ses propres règles ne voient plus rien,
# celles de la base, si.
: > .gitignore
g add .gitignore
g commit -q -m "la règle retirée de .gitignore"
attendu "règle retirée, sans la base" 0 ""
attendu "règle retirée, avec la base" 1 ".outil/bin/programme" main

if [ "$echecs" != 0 ]; then
  exit 1
fi
echo "outils/fichiers-ignores.sh : 6 cas, comme attendu."
