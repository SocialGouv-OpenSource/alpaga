#!/bin/bash
# Liens symboliques et sous-modules suivis par git (#1354). Lancé par le workflow « Contenu
# interdit » sur chaque PR.
#
#   outils/liens-et-sous-modules.sh [<commit>]   l'arbre de <commit>, HEAD par défaut
#
# Le dépôt n'en contient aucun, et une branche qui en ajoute un se relit avant d'être récupérée :
# - un lien fait lire un fichier et en exécuter un autre. direnv hache `.envrc` depuis le dossier
#   du shell puis l'exécute depuis la racine : un `.envrc` en lien vers `/proc/self/cwd/…` passe
#   ainsi la garde de direnv (docs/preparer-son-poste.md) ;
# - un sous-module apporte sa propre configuration git, que la garde ne règle pas
#   (`core.symlinks`), et le code d'un autre dépôt.
# Lit l'arbre du commit, tout entier : le mode de chaque entrée (120000 pour un lien, 160000
# pour un sous-module), ni l'index ni ce que le checkout a écrit sur le disque.
# Réussit s'il n'y en a aucun ; sinon les nomme et échoue. Une erreur de git le fait échouer.
set -euo pipefail

commit=${1:-HEAD}
entrees=$(mktemp)
trap 'rm -f "$entrees"' EXIT
git ls-tree -r -z --full-tree "$commit" > "$entrees"

liens=()
sous_modules=()
while IFS= read -r -d '' entree; do
  mode=${entree%% *}
  chemin=${entree#*$'\t'}
  case "$mode" in
    120000) liens+=("$chemin") ;;
    160000) sous_modules+=("$chemin") ;;
  esac
done < "$entrees"

if [ "${#liens[@]}" = 0 ] && [ "${#sous_modules[@]}" = 0 ]; then
  echo "Ni lien symbolique ni sous-module suivi par git."
  exit 0
fi

echo "::error title=Lien symbolique ou sous-module::${#liens[@]} lien(s) symbolique(s) et ${#sous_modules[@]} sous-module(s) suivi(s) par git."
# « ${tableau[@]+…} » : avec `set -u`, le bash 3.2 de macOS prend un tableau vide pour une
# variable absente, s'arrête là et sort en 0. Le contrôle signalait alors sans échouer.
for chemin in ${liens[@]+"${liens[@]}"}; do printf 'lien : %q\n' "$chemin"; done
for chemin in ${sous_modules[@]+"${sous_modules[@]}"}; do printf 'sous-module : %q\n' "$chemin"; done
cat <<'FIN'

Le dépôt ne suit ni lien symbolique ni sous-module : un lien peut faire exécuter un autre fichier
que celui qu'un outil a vérifié, et un sous-module échappe à la configuration git que pose la
garde de .envrc. Remplacez le lien par le fichier, ou le sous-module par une dépendance
épinglée ; s'il en faut vraiment un, proposez-le dans un ticket, relu pour cela.
FIN
exit 1
