#!/bin/bash
# Vérifications à lancer avant d'ouvrir une PR, et par RELEASE avant de la fusionner :
#   npm run verifier
# Les mêmes que le workflow « Vérifications » (checks.yml), mais en local, sans minutes de CI.
# S'arrête à la première erreur. Les plus rapides passent d'abord.
#
# Sur Mac ou Windows, clippy ne compile pas le code propre à Linux : une alerte qui n'apparaît
# que sous Linux se voit seulement avec checks.yml, lancé à la demande.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
# cargo n'est pas toujours dans le PATH d'un terminal (installation par rustup).
export PATH="$HOME/.cargo/bin:$PATH"
MANIFESTE=src-tauri/Cargo.toml

etape() { printf '\n\033[1m== %s\033[0m\n' "$*"; }

etape "Moteur : formatage (cargo fmt --check)"
if ! cargo fmt --manifest-path "$MANIFESTE" --all --check; then
  echo "Le moteur n'est pas formaté : lancer « cargo fmt --manifest-path $MANIFESTE --all », puis recommencer." >&2
  exit 1
fi

etape "Interface : types (tsc) et build (Vite)"
npm run build

# Tests de l'interface, dès que package.json en déclare (#43).
if [ -n "$(npm pkg get scripts.test | tr -d '{}"\n ')" ]; then
  etape "Interface : tests (npm test)"
  # Worktree créée avant l'arrivée de Vitest : ses node_modules ne l'ont pas.
  if [ ! -d node_modules/vitest ]; then
    echo "Vitest n'est pas installé dans cette copie : lancer « npm install », puis recommencer." >&2
    exit 1
  fi
  npm test
fi

# Accessibilité dans Chromium et WebKit, sur le build qui vient d'être fait (#137).
if [ -n "$(npm pkg get scripts.test:navigateurs | tr -d '{}"\n ')" ]; then
  etape "Interface : accessibilité dans Chromium et WebKit (Playwright)"
  if [ ! -d node_modules/@playwright/test ]; then
    echo "Playwright n'est pas installé dans cette copie : lancer « npm install », puis recommencer." >&2
    exit 1
  fi
  manquants=$(npx playwright install --dry-run --only-shell chromium webkit |
    sed -n 's/^ *Install location: *//p' | while read -r dossier; do [ -d "$dossier" ] || echo "$dossier"; done)
  if [ -n "$manquants" ]; then
    echo "Navigateurs de Playwright absents : lancer « npx playwright install --only-shell chromium webkit » (une fois par machine), puis recommencer." >&2
    exit 1
  fi
  npx tsc -p tsconfig.e2e.json
  npx playwright test
fi

etape "Moteur : clippy, avertissements refusés"
# --workspace : aussi la bibliothèque de l'extension de notification de l'iPhone
# (src-tauri/notifications), vide hors des plateformes d'Apple.
cargo clippy --manifest-path "$MANIFESTE" --workspace --all-targets --locked -- -D warnings

etape "Moteur : tests"
cargo test --manifest-path "$MANIFESTE" --workspace --locked

printf '\n\033[1mTout est bon.\033[0m\n'
