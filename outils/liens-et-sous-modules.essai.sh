#!/bin/bash
# Essai de `outils/liens-et-sous-modules.sh` (#1354), dans un dépôt jetable. Lancé par le
# workflow « Contenu interdit ».
#
#   outils/liens-et-sous-modules.essai.sh
#
# Onze cas : un dépôt sain ; un `.envrc` en lien vers /proc/self/cwd ; un lien au nom piégé
# (espaces en tête et en fin, tabulation, barre oblique inverse, saut de ligne) ; le script
# lancé depuis un sous-dossier ; un sous-module seul, au nom piégé ; tout retiré ; un lien
# commité alors que le poste écrit les liens en fichiers ordinaires ; un commit passé en
# argument, avec et sans lien ; un commit inexistant et un dossier hors dépôt, qui doivent
# échouer.
set -euo pipefail
# Lancé depuis un crochet ou `rebase -x`, git exporte GIT_DIR (celui de la worktree) : l'essai
# travaillerait dans ce dépôt-là.
unset $(git rev-parse --local-env-vars)

script="$(cd "$(dirname "$0")" && pwd)/liens-et-sous-modules.sh"
dossier=$(mktemp -d)
trap 'rm -rf "$dossier"' EXIT
mkdir "$dossier/depot" "$dossier/hors-depot"
cd "$dossier/depot"

g() { git -c user.name=essai -c user.email=essai@exemple.fr -c commit.gpgsign=false "$@"; }

git init -q -b main .
mkdir -p outils docs
cp "$script" outils/liens-et-sous-modules.sh
echo contenu > fichier
g add -A
g commit -q -m "dépôt sain"
sain=$(git rev-parse HEAD)

echecs=0
# attendu <nom du cas> <code attendu> <ligne attendue dans la sortie, ou vide> [-C <dossier>] [arguments]
attendu() {
  local nom=$1 code_voulu=$2 texte=$3 code=0 sortie ici=.
  shift 3
  if [ "${1:-}" = -C ]; then ici=$2; shift 2; fi
  sortie=$(cd "$ici" && bash "$script" "$@" 2>&1) || code=$?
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
avec_lien=$(git rev-parse HEAD)
attendu ".envrc en lien" 1 "lien : .envrc"

# Un lien au nom piégé : il est nommé sans ambiguïté, en entier.
nom=$'docs/ a\tb\\c\nd '
ln -s ../fichier "$nom"
g add -- "$nom"
g commit -q -m "lien au nom piégé"
attendu "lien au nom piégé" 1 "lien : $(printf %q "$nom")"

# Lancé depuis un sous-dossier, il lit tout l'arbre.
attendu "lancé depuis un sous-dossier" 1 "lien : .envrc" -C docs

# Un sous-module seul (les liens retirés), au nom piégé : une entrée de mode 160000, sans même
# cloner l'autre dépôt.
g rm -q --cached .envrc "$nom"
rm -f .envrc "$nom"
module=$'vendeur/ m\tod\\ule'
g update-index --add --cacheinfo "160000,$sain,$module"
g commit -q -m "sous-module seul"
attendu "sous-module seul" 1 "sous-module : $(printf %q "$module")"

g rm -q --cached -- "$module"
g commit -q -m "sous-module retiré"
attendu "tout retiré" 0 ""

# Sur un poste qui écrit les liens en fichiers ordinaires, l'arbre du commit garde le mode 120000.
g update-index --add --cacheinfo "120000,$(printf '/proc/self/cwd/X' | git hash-object -w --stdin),.envrc"
g commit -q -m "lien commité sans lien sur le disque"
attendu "lien commité sans lien sur le disque" 1 "lien : .envrc"

# Le commit en argument : c'est son arbre qui est lu, pas celui de HEAD.
attendu "commit en argument, avec un lien" 1 "lien : .envrc" "$avec_lien"
attendu "commit en argument, sain" 0 "" "$sain"

# Une erreur de git fait échouer le contrôle, jamais réussir.
attendu "commit inexistant" 128 "" 0000000000000000000000000000000000000000
attendu "hors dépôt" 128 "" -C "$dossier/hors-depot"

if [ "$echecs" != 0 ]; then
  exit 1
fi
echo "outils/liens-et-sous-modules.sh : 11 cas, comme attendu."
