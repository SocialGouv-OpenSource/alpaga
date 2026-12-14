#!/bin/bash
# Vérifications à lancer avant d'ouvrir une PR, et par RELEASE avant de la fusionner :
#   npm run verifier
# Le workflow « Vérifications » (checks.yml) lance ce même script sous Linux, sur chaque PR.
# S'arrête à la première erreur. Les plus rapides passent d'abord.
#
# Sur Mac ou Windows, clippy ne compile pas le code propre à Linux : une alerte qui n'apparaît
# que sous Linux se voit seulement dans checks.yml, sur la PR.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
# cargo n'est pas toujours dans le PATH d'un terminal (installation par rustup).
export PATH="$HOME/.cargo/bin:$PATH"
MANIFESTE=src-tauri/Cargo.toml

etape() { printf '\n\033[1m== %s\033[0m\n' "$*"; }

etape "Moteur : formatage (cargo fmt --check)"
if ! cargo fmt --manifest-path "$MANIFESTE" --check; then
  echo "Le moteur n'est pas formaté : lancer « cargo fmt --manifest-path $MANIFESTE », puis recommencer." >&2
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
cargo clippy --manifest-path "$MANIFESTE" --all-targets --locked -- -D warnings

etape "Moteur : tests"
# Tous les essais du moteur sont dans la bibliothèque : ni main.rs, ni la documentation,
# ni un dossier tests/ n'en ont. Sans --lib, cargo compilerait une seconde fois toute la
# bibliothèque, bibliothèque statique du téléphone comprise, pour des essais vides (#348).
cargo test --manifest-path "$MANIFESTE" --locked --lib

printf '\n\033[1mTout est bon.\033[0m\n'
