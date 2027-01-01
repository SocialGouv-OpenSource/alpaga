#!/usr/bin/env bash
# commit-de-version.sh AVANT TETE : le commit d'une poussée sur main qui change le numéro de version
# (version.yml, #1833). La file de fusion pousse plusieurs PR d'un coup : ce n'est pas toujours TETE.
# Écrit « <commit> <numéro> », ou rien si aucun commit ne change le numéro. Échoue, sans rien
# écrire, si plusieurs le changent, si les deux fichiers ne s'accordent pas, ou si AVANT ne précède
# pas TETE dans la copie du dépôt : mieux vaut aucune étiquette qu'une étiquette mal placée.
set -euo pipefail

avant=$1
tete=$2
echouer() { echo "::error title=Aucune étiquette posée::$1" >&2; exit 1; }

git merge-base --is-ancestor "$avant" "$tete" 2>/dev/null ||
  echouer "$avant ne précède pas $tete dans cette copie du dépôt : impossible de savoir quel commit change le numéro de version."

# « tauri.conf.json package.json » à ce commit.
numeros() {
  local tauri paquet
  tauri=$(git show "$1:src-tauri/tauri.conf.json" | jq -er .version) || return 1
  paquet=$(git show "$1:package.json" | jq -er .version) || return 1
  echo "$tauri $paquet"
}

trouves=()
precedent=$(numeros "$avant") || echouer "numéro de version illisible à $avant."
# Le premier parent seulement : ce que main a connu, sans les commits des branches.
commits=$(git rev-list --first-parent --reverse "$avant..$tete")
for commit in $commits; do
  actuel=$(numeros "$commit") || echouer "numéro de version illisible à $commit."
  if [ "$actuel" != "$precedent" ]; then trouves+=("$commit $actuel"); fi
  precedent=$actuel
done

[ "${#trouves[@]}" -gt 0 ] || exit 0
[ "${#trouves[@]}" = 1 ] ||
  echouer "${#trouves[@]} commits de cette poussée changent le numéro de version : $(printf '%s ; ' "${trouves[@]}")poser l'étiquette de chaque version à la main (docs/adr/0011-etiquettes-de-version.md)."
read -r commit tauri paquet <<< "${trouves[0]}"
[ "$tauri" = "$paquet" ] ||
  echouer "les numéros de version ne s'accordent pas à $commit : src-tauri/tauri.conf.json $tauri, package.json $paquet."
[[ "$tauri" =~ ^[0-9]+(\.[0-9]+){2}(-[0-9A-Za-z.]+)?$ ]] || echouer "numéro de version mal écrit à $commit."
echo "$commit $tauri"
