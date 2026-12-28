#!/usr/bin/env bash
# gardes-npm.sh [DOSSIER] : les gardes à l'installation des paquets npm (#1532), dans le dépôt.
# Échoue si :
# - .node-version ne donne pas une version exacte de Node ;
# - devbox.json ou devbox.lock en donne une autre ;
# - un workflow ou une action écrit sa version de Node au lieu de lire .node-version ;
# - .npmrc n'a pas chacun des réglages attendus, une seule fois et à cette valeur, ou en a un autre.
set -euo pipefail
cd "${1:-$(dirname "$0")/..}"
echecs=0
refuse() { echo "Refusé : $*" >&2; echecs=$((echecs + 1)); }

version=$(cat .node-version 2>/dev/null || true)
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  refuse ".node-version ne donne pas une version exacte, comme 24.24.0 (« $version »)."
else
  poste=$(sed -n 's/.*"nodejs@\([^"]*\)".*/\1/p' devbox.json)
  [ "$poste" = "$version" ] || refuse "Node $version dans .node-version, « $poste » dans devbox.json."
  verrou=$(jq -r --arg v "$version" '.packages["nodejs@" + $v].version // empty' devbox.lock)
  [ "$verrou" = "$version" ] || refuse "Node $version dans .node-version, « $verrou » dans devbox.lock."
fi

# Une ligne de commentaire ne compte pas. `node-version-file` doit nommer .node-version, et chaque
# setup-node doit en avoir un : sans lui, il prend le Node de la machine.
en_dur=$(grep -rnE '^[^#]*node-version[^:]*:' .github | grep -vE 'node-version-file: \.node-version$' || true)
[ -z "$en_dur" ] || refuse "une version de Node écrite hors de .node-version :"$'\n'"$en_dur"
poses=$(grep -rhE '^[^#]*uses: actions/setup-node@' .github | wc -l | tr -d ' ')
lus=$(grep -rhE '^[^#]*node-version-file: \.node-version$' .github | wc -l | tr -d ' ')
[ "$poses" = "$lus" ] || refuse "$poses setup-node dans .github, mais $lus lisent .node-version."

attendu='allow-git=none
allow-remote=none
ignore-scripts=true
min-release-age=7'
obtenu=$({ grep -vE '^[[:space:]]*([#;]|$)' .npmrc 2>/dev/null || true; } | tr -d ' \t\r' | LC_ALL=C sort)
if [ "$obtenu" != "$attendu" ]; then
  refuse ".npmrc n'a pas exactement les réglages attendus :"
  diff <(echo "$attendu") <(echo "$obtenu") >&2 || true
fi

[ "$echecs" -eq 0 ] || exit 1
echo "Node $version partout, et les quatre gardes de npm sont là."
