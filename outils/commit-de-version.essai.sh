#!/usr/bin/env bash
# Cas fabriqués pour commit-de-version.sh (#1833) : des poussées sur un petit dépôt, sans réseau.
# Usage : outils/commit-de-version.essai.sh
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/commit-de-version.sh
workflow=$(cd "$(dirname "$0")/.." && pwd)/.github/workflows/version.yml
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rate=0
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
export GIT_AUTHOR_NAME=essai GIT_AUTHOR_EMAIL=essai@exemple.fr GIT_COMMITTER_NAME=essai GIT_COMMITTER_EMAIL=essai@exemple.fr

git init -q "$tmp/depot"
cd "$tmp/depot"
mkdir src-tauri
commit() { # un changement ordinaire, ou un numéro : tauri.conf.json [package.json]
  if [ $# -gt 0 ]; then
    echo "{\"version\":\"$1\"}" > src-tauri/tauri.conf.json
    echo "{\"version\":\"${2:-$1}\"}" > package.json
  fi
  git add . && git commit -q --allow-empty -m essai && git rev-parse HEAD
}
essayer() { # nom, code attendu, sortie attendue, AVANT, TETE
  local sortie code=0
  sortie=$("$script" "$4" "$5" 2> "$tmp/erreur") || code=$?
  if [ "$code $sortie" = "$2 $3" ]; then echo "ok    $1"; else echo "RATÉ  $1 : « $code $sortie », attendu « $2 $3 »"; rate=1; fi
}

depart=$(commit 0.4.32)
un=$(commit)
deux=$(commit)
version=$(commit 0.4.33)
quatre=$(commit)
cinq=$(commit)
essayer "cinq PR, la version au milieu" 0 "$version 0.4.33" "$depart" "$cinq"
essayer "la version seule" 0 "$version 0.4.33" "$deux" "$version"
essayer "la version en tête" 0 "$version 0.4.33" "$depart" "$version"
essayer "la version en premier" 0 "$version 0.4.33" "$deux" "$cinq"
essayer "aucun changement de numéro" 0 "" "$version" "$cinq"

suivante=$(commit 0.4.34)
essayer "deux versions dans la même poussée" 1 "" "$un" "$suivante"
grep -q "2 commits" "$tmp/erreur" || { echo "RATÉ  le message ne dit pas combien de commits"; rate=1; }
retour=$(commit 0.4.33)
essayer "un numéro posé puis repris" 1 "" "$quatre" "$retour"

moitie=$(commit 0.4.35 0.4.33)
essayer "un seul des deux fichiers" 1 "" "$retour" "$moitie"
reste=$(commit 0.4.35)
essayer "les deux fichiers dans deux commits" 1 "" "$retour" "$reste"

faux=$(commit "0.4.36/x")
essayer "un numéro mal écrit" 1 "" "$reste" "$faux"
essayer "un numéro mal écrit avant la poussée" 1 "" "$faux" "$(commit 0.4.36)"

# Un seul numéro mal écrit, que l'assemblage des deux pouvait cacher (#1866).
for cas in 'retour à la ligne|0.4.37 0.4.37\nx|0.4.38' 'espace|0.4.37 0.4.37|0.4.37' 'retour à la ligne à la fin|0.4.37\n|0.4.37' \
  'seconde ligne|0.4.37|0.4.37\nx' 'vide||0.4.37' 'tiret seul|0.4.37-|0.4.37-' \
  'deux documents JSON|0.4.37|0.4.37"}{"version":"0.4.38'; do
  IFS='|' read -r nom tauri paquet <<< "$cas"
  git reset -q --hard "$reste"
  essayer "mal écrit : $nom" 1 "" "$reste" "$(commit "$tauri" "$paquet")"
  grep -q "mal écrit à" "$tmp/erreur" || { echo "RATÉ  $nom : le message ne dit pas que le numéro est mal écrit"; rate=1; }
done
git reset -q --hard "$reste"
essai=$(commit 0.4.37-essai.1)
essayer "un numéro d'essai" 0 "$essai 0.4.37-essai.1" "$reste" "$essai"

essayer "AVANT inconnu (main créée)" 1 "" 0000000000000000000000000000000000000000 "$cinq"
essayer "AVANT après TETE" 1 "" "$cinq" "$un"
git clone -q --depth 2 "file://$tmp/depot" "$tmp/courte"
cd "$tmp/courte"
essayer "copie trop courte pour AVANT" 1 "" "$depart" "$reste"

# Le workflow se sert de ce script, et l'étiquette ne se pose plus sur la tête.
if grep -q 'outils/commit-de-version.sh "$AVANT" "$GITHUB_SHA"' "$workflow" && ! grep -q 'sha=$GITHUB_SHA' "$workflow"; then
  echo "ok    version.yml pose l'étiquette sur ce commit"
else
  echo "RATÉ  version.yml ne pose pas l'étiquette sur ce commit"; rate=1
fi

[ "$rate" = 0 ] || exit 1
echo "Commit de version : tout est bon."
