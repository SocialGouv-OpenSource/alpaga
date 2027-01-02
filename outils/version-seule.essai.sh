#!/usr/bin/env bash
# Cas fabriqués pour version-seule.sh : ce qu'une PR de version peut changer (#1933).
# Usage : outils/version-seule.essai.sh
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/version-seule.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rate=0
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
export GIT_AUTHOR_NAME=essai GIT_AUTHOR_EMAIL=essai@exemple.fr GIT_COMMITTER_NAME=essai GIT_COMMITTER_EMAIL=essai@exemple.fr

git init -q "$tmp/depot"
cd "$tmp/depot"
mkdir -p src-tauri src docs/ajouts
numeros() { # version, build
  echo "{\"version\":\"$1\",\"dependances\":\"1.0.0\"}" > package.json
  echo "{\"version\":\"$1\"}" > src-tauri/tauri.conf.json
  echo "{\"bundle\":{\"iOS\":{\"bundleVersion\":\"$2\"}}}" > src-tauri/tauri.ios.conf.json
}
numeros 0.4.1 7
echo a | tee CHANGELOG.md docs/guide.md docs/recette.md docs/securite.md docs/ajouts/README.md docs/ajouts/12.md src/app.ts > /dev/null
git add . && git commit -q -m depart
depart=$(git rev-parse HEAD)

essayer() { # nom, code attendu ; juge ce qui a changé, puis repart du départ
  local code=0
  git add . && git commit -q -m essai
  "$script" "$depart" HEAD > /dev/null 2>&1 || code=$?
  if [ "$code" = "$2" ]; then echo "ok    $1"; else echo "RATÉ  $1 : code $code, attendu $2"; rate=1; fi
  git reset -q --hard "$depart"
}

numeros 0.4.2 8; echo b >> CHANGELOG.md
essayer "les numéros et le CHANGELOG" 0
numeros 0.4.2 8; echo b | tee -a docs/guide.md docs/recette.md > /dev/null; git rm -q docs/ajouts/12.md
essayer "et les ajouts rangés" 0
echo b >> docs/guide.md; git rm -q docs/ajouts/12.md
essayer "des ajouts rangés sans changer de version" 1
numeros 0.4.2 8; echo b >> src/app.ts; git rm -q docs/ajouts/12.md
essayer "du code avec les ajouts" 1
numeros 0.4.2 8; echo b >> docs/securite.md
essayer "un autre document" 1
numeros 0.4.2 8; echo b > docs/ajouts.md
essayer "un fichier .md à côté de docs/ajouts/" 1
numeros 0.4.2 8; mkdir docs/ajouts/1; echo b > docs/ajouts/1/a.md
essayer "un fichier plus bas dans docs/ajouts/" 1
numeros 0.4.2 8; echo b >> docs/ajouts/README.md
essayer "le mode d'emploi des ajouts" 1
numeros 0.4.2 8; sed 's/1\.0\.0/1.0.1/' package.json > p && mv p package.json
essayer "autre chose que le numéro dans package.json" 1

exit "$rate"
