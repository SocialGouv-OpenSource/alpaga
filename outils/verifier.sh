#!/bin/bash
# Vérifications à lancer avant d'ouvrir une PR :
#   npm run verifier                         tout, dans l'ordre ci-dessous
#   outils/verifier.sh moteur                formatage, clippy et essais du moteur
#   outils/verifier.sh interface             types, build de Vite et essais de l'interface
#   outils/verifier.sh navigateurs [chromium|webkit]
#                                            build de Vite, puis essais des navigateurs : tous,
#                                            ou ceux d'un seul navigateur
# Le workflow « Vérifications » (checks.yml) lance ces parties sous Linux, dans des jobs
# parallèles, sur chaque PR. S'arrête à la première erreur. Les plus rapides passent d'abord.
#
# Sur Mac ou Windows, clippy ne compile pas le code propre à Linux : une alerte qui n'apparaît
# que sous Linux se voit seulement dans checks.yml, sur la PR.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
# cargo n'est pas toujours dans le PATH d'un terminal (installation par rustup).
export PATH="$HOME/.cargo/bin:$PATH"
MANIFESTE=src-tauri/Cargo.toml

PARTIE=${1:-tout}
NAVIGATEUR=${2:-}
case "$PARTIE" in
  tout | moteur | interface | navigateurs) ;;
  *) echo "Partie inconnue : $PARTIE (moteur, interface ou navigateurs)." >&2; exit 2 ;;
esac
case "$NAVIGATEUR" in
  "" | chromium | webkit) ;;
  *) echo "Navigateur inconnu : $NAVIGATEUR (chromium ou webkit)." >&2; exit 2 ;;
esac
if [ -n "$NAVIGATEUR" ] && [ "$PARTIE" != navigateurs ]; then
  echo "Un navigateur ne se choisit que pour la partie « navigateurs »." >&2
  exit 2
fi
partie() { [ "$PARTIE" = tout ] || [ "$PARTIE" = "$1" ]; }

etape() { printf '\n\033[1m== %s\033[0m\n' "$*"; }

if partie moteur; then
  etape "Moteur : formatage (cargo fmt --check)"
  if ! cargo fmt --manifest-path "$MANIFESTE" --check; then
    echo "Le moteur n'est pas formaté : lancer « cargo fmt --manifest-path $MANIFESTE », puis recommencer." >&2
    exit 1
  fi
fi

# Les essais des navigateurs portent sur ce build (`dist/`, servi par vite preview).
if partie interface || partie navigateurs; then
  etape "Interface : types (tsc) et build (Vite)"
  npm run build
fi

# Tests de l'interface, dès que package.json en déclare (#43).
if partie interface && [ -n "$(npm pkg get scripts.test | tr -d '{}"\n ')" ]; then
  etape "Interface : tests (npm test)"
  # Worktree créée avant l'arrivée de Vitest : ses node_modules ne l'ont pas.
  if [ ! -d node_modules/vitest ]; then
    echo "Vitest n'est pas installé dans cette copie : lancer « npm install », puis recommencer." >&2
    exit 1
  fi
  npm test
fi

# Accessibilité dans Chromium et WebKit, sur le build qui vient d'être fait (#137).
if partie navigateurs && [ -n "$(npm pkg get scripts.test:navigateurs | tr -d '{}"\n ')" ]; then
  navigateurs=${NAVIGATEUR:-chromium webkit}
  etape "Interface : accessibilité dans ${navigateurs/ / et } (Playwright)"
  if [ ! -d node_modules/@playwright/test ]; then
    echo "Playwright n'est pas installé dans cette copie : lancer « npm install », puis recommencer." >&2
    exit 1
  fi
  # shellcheck disable=SC2086 # un ou deux navigateurs, séparés par une espace
  manquants=$(npx playwright install --dry-run --only-shell $navigateurs |
    sed -n 's/^ *Install location: *//p' | while read -r dossier; do [ -d "$dossier" ] || echo "$dossier"; done)
  if [ -n "$manquants" ]; then
    echo "Navigateurs de Playwright absents : lancer « npx playwright install --only-shell $navigateurs » (une fois par machine), puis recommencer." >&2
    exit 1
  fi
  npx tsc -p tsconfig.e2e.json
  # Les projets de playwright.config.ts finissent par le nom de leur navigateur.
  if [ -n "$NAVIGATEUR" ]; then npx playwright test --project="*-$NAVIGATEUR"; else npx playwright test; fi
fi

if partie moteur; then
  etape "Moteur : clippy, avertissements refusés"
  cargo clippy --manifest-path "$MANIFESTE" --all-targets --locked -- -D warnings

  etape "Moteur : tests"
  # Tous les essais du moteur sont dans la bibliothèque : ni main.rs, ni la documentation,
  # ni un dossier tests/ n'en ont. Sans --lib, cargo compilerait une seconde fois toute la
  # bibliothèque, bibliothèque statique du téléphone comprise, pour des essais vides (#348).
  cargo test --manifest-path "$MANIFESTE" --locked --lib
fi

printf '\n\033[1mTout est bon.\033[0m\n'
