#!/usr/bin/env bash
# Essais de gardes-npm.sh, sur un petit dossier fabriqué, puis sur le dépôt lui-même.
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
echecs=0

bon() { # un dossier où tout est en règle
  rm -rf "$t/d"; mkdir -p "$t/d/.github/workflows"
  echo 24.24.0 > "$t/d/.node-version"
  echo '{ "packages": ["nodejs@24.24.0"] }' > "$t/d/devbox.json"
  echo '{ "packages": { "nodejs@24.24.0": { "version": "24.24.0" } } }' > "$t/d/devbox.lock"
  printf '# gardes\nignore-scripts=true\nmin-release-age=7\nallow-git=none\nallow-remote=none\n' > "$t/d/.npmrc"
  printf '      - uses: actions/setup-node@abc # v7\n        with:\n          # node-version: 22\n          node-version-file: .node-version\n' > "$t/d/.github/workflows/a.yml"
}
essai() { # nom, attendu (accepté ou refusé), commande qui change le dossier
  bon
  (cd "$t/d" && eval "$3")
  local obtenu=accepté
  "$ici/gardes-npm.sh" "$t/d" > "$t/sortie" 2>&1 || obtenu=refusé
  if [ "$obtenu" = "$2" ]; then echo "ok    $1"; else echo "RATÉ  $1 : $obtenu, attendu $2"; cat "$t/sortie"; echecs=$((echecs + 1)); fi
}
essai "tout en règle" accepté ':'
essai "espaces autour du signe égal" accepté 'sed -i.b "s/=/ = /" .npmrc'
essai "version de Node à un seul nombre" refusé 'echo 24 > .node-version'
essai "pas de .node-version" refusé 'rm .node-version'
essai "autre version dans devbox.json" refusé 'sed -i.b s/24.24.0/22/ devbox.json'
essai "autre version dans devbox.lock" refusé 'sed -i.b "s/: \"24.24.0\"/: \"24.12.0\"/" devbox.lock'
essai "version écrite dans un workflow" refusé 'printf "          node-version: 22\n" >> .github/workflows/a.yml'
essai "version écrite sur une seule ligne" refusé 'echo "  with: { node-version: 22 }" > .github/workflows/b.yml'
essai "setup-node sans version" refusé 'echo "      - uses: actions/setup-node@abc" > .github/workflows/b.yml'
essai "version lue ailleurs" refusé 'sed -i.b "s/-file: .node-version/-file: package.json/" .github/workflows/a.yml; rm .github/workflows/*.b'
essai "pas de .npmrc" refusé 'rm .npmrc'
for r in ignore-scripts min-release-age allow-git allow-remote; do essai "sans $r" refusé "sed -i.b /^$r/d .npmrc"; done
essai "scripts permis" refusé 'sed -i.b s/ignore-scripts=true/ignore-scripts=false/ .npmrc'
essai "réglage répété à une autre valeur" refusé 'echo ignore-scripts=false >> .npmrc'
essai "réglage mis en commentaire" refusé 'sed -i.b "s/^allow-git/;allow-git/" .npmrc'
essai "autre registre" refusé 'echo registry=https://registre.test/ >> .npmrc'

if "$ici/gardes-npm.sh"; then echo "ok    le dépôt"; else echo "RATÉ  le dépôt"; echecs=$((echecs + 1)); fi
[ "$echecs" -eq 0 ] || { echo "$echecs essai(s) raté(s)."; exit 1; }
echo "Tous les essais sont bons."
