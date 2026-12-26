#!/bin/bash
# Essai de `outils/liens-et-sous-modules.sh` (#1354), dans un dépôt jetable. Lancé par le
# workflow « Contenu interdit ».
#
#   outils/liens-et-sous-modules.essai.sh
#
# Six cas : un dépôt sain ; un `.envrc` en lien vers /proc/self/cwd ; un lien dans un
# sous-dossier, au nom qui contient une espace et un saut de ligne ; un sous-module ; tout
# retiré ; un lien commité alors que le poste écrit les liens en fichiers ordinaires
# (core.symlinks=false).
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/liens-et-sous-modules.sh"
dossier=$(mktemp -d)
trap 'rm -rf "$dossier"' EXIT
cd "$dossier"

g() { git -c user.name=essai -c user.email=essai@exemple.fr -c commit.gpgsign=false "$@"; }

git init -q -b main .
mkdir outils
cp "$script" outils/liens-et-sous-modules.sh
echo contenu > fichier
g add -A
g commit -q -m "dépôt sain"

echecs=0
# attendu <nom du cas> <code attendu> <ligne attendue dans la sortie, ou vide>
attendu() {
  local nom=$1 code_voulu=$2 texte=$3 code=0 sortie
  sortie=$(outils/liens-et-sous-modules.sh 2>&1) || code=$?
  if [ "$code" != "$code_voulu" ]; then
    echo "ÉCHEC, $nom : code $code, attendu $code_voulu." >&2
    echo "$sortie" >&2
    echecs=$((echecs + 1))
  elif [ -n "$texte" ] && ! printf '%s\n' "$sortie" | grep -q -F -x -- "$texte"; then
    echo "ÉCHEC, $nom : « $texte » n'est pas nommé." >&2
    echo "$sortie" >&2
    echecs=$((echecs + 1))
  fi
}

attendu "dépôt sain" 0 ""

# Le contournement de la garde de direnv : .envrc en lien vers /proc/self/cwd.
ln -s /proc/self/cwd/X .envrc
g add .envrc
g commit -q -m "lien"
attendu ".envrc en lien" 1 "lien : .envrc"

# Un lien dans un sous-dossier, au nom piégé : il est nommé sans ambiguïté.
mkdir -p "docs/sous dossier"
nom=$'docs/sous dossier/a b\nc'
ln -s ../../fichier "$nom"
g add -- "$nom"
g commit -q -m "lien au nom piégé"
attendu "lien au nom piégé" 1 "lien : $(printf %q "$nom")"

# Un sous-module : une entrée de mode 160000, sans même cloner l'autre dépôt.
g update-index --add --cacheinfo "160000,$(git rev-parse HEAD),vendeur/module"
g commit -q -m "sous-module"
attendu "sous-module" 1 "sous-module : vendeur/module"

# Sur un poste qui écrit les liens en fichiers ordinaires, l'index garde le mode 120000.
g rm -q --cached vendeur/module "$nom" .envrc
rm -rf .envrc "docs/sous dossier"
g commit -q -m "liens et sous-module retirés"
attendu "rien de suivi" 0 ""
g -c core.symlinks=false update-index --add --cacheinfo "120000,$(printf '/proc/self/cwd/X' | git hash-object -w --stdin),.envrc"
g commit -q -m "lien commité sans lien sur le disque"
attendu "lien dans l'index seulement" 1 "lien : .envrc"

if [ "$echecs" != 0 ]; then
  exit 1
fi
echo "outils/liens-et-sous-modules.sh : 6 cas, comme attendu."
