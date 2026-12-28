#!/bin/bash
# Vérifications à lancer avant d'ouvrir une PR :
#   npm run verifier                tout, dans l'ordre ci-dessous
#   outils/verifier.sh <parties>    seulement les parties nommées, une ou plusieurs :
#     moteur        formatage, clippy et essais du moteur
#     interface     types, build de Vite et essais de l'interface
#     navigateurs   build de Vite, puis essais des navigateurs (chromium et webkit)
#     chromium      ou webkit : les essais d'un seul navigateur
#   Exemple : outils/verifier.sh interface chromium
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

# Sans argument : toutes les parties.
PARTIES=" ${*:-moteur interface chromium webkit} "
for p in $PARTIES; do
  case "$p" in
    moteur | interface | chromium | webkit) ;;
    navigateurs) PARTIES="$PARTIES chromium webkit " ;;
    *) echo "Partie inconnue : $p (moteur, interface, navigateurs, chromium ou webkit)." >&2; exit 2 ;;
  esac
done
partie() { [[ "$PARTIES" == *" $1 "* ]]; }
NAVIGATEURS=""
for n in chromium webkit; do if partie "$n"; then NAVIGATEURS="${NAVIGATEURS:+$NAVIGATEURS }$n"; fi; done

etape() { printf '\n\033[1m== %s\033[0m\n' "$*"; }

# Les décisions d'architecture : numéros uniques, chacune dans la liste (#1321). Rapide et sans
# dépendance, donc toujours, quelles que soient les parties.
etape "ADR : numéros uniques (outils/verifier-adr.sh)"
outils/verifier-adr.sh

if partie moteur; then
  # Le code compilé est celui des dossiers relus dans le dépôt (#1177).
  etape "Moteur : copies de ruma (outils/copies-ruma.sh)"
  outils/copies-ruma.sh
  etape "Moteur : formatage (cargo fmt --check)"
  if ! cargo fmt --manifest-path "$MANIFESTE" --check; then
    echo "Le moteur n'est pas formaté : lancer « cargo fmt --manifest-path $MANIFESTE », puis recommencer." >&2
    exit 1
  fi
fi

# Les essais des navigateurs portent sur ce build (`dist/`, servi par vite preview).
if partie interface || [ -n "$NAVIGATEURS" ]; then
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
if [ -n "$NAVIGATEURS" ] && [ -n "$(npm pkg get scripts.test:navigateurs | tr -d '{}"\n ')" ]; then
  etape "Interface : accessibilité dans ${NAVIGATEURS/ / et } (Playwright)"
  if [ ! -d node_modules/@playwright/test ]; then
    echo "Playwright n'est pas installé dans cette copie : lancer « npm install », puis recommencer." >&2
    exit 1
  fi
  # shellcheck disable=SC2086 # un ou deux navigateurs, séparés par une espace
  manquants=$(node_modules/.bin/playwright install --dry-run --only-shell $NAVIGATEURS |
    sed -n 's/^ *Install location: *//p' | while read -r dossier; do [ -d "$dossier" ] || echo "$dossier"; done)
  if [ -n "$manquants" ]; then
    echo "Navigateurs de Playwright absents : lancer « npx playwright install --only-shell $NAVIGATEURS » (une fois par machine), puis recommencer." >&2
    exit 1
  fi
  # Les programmes installés dans le dépôt, sans npx : il téléchargerait un paquet absent (#1335).
  node_modules/.bin/tsc -p tsconfig.e2e.json
  # Les projets de playwright.config.ts finissent par le nom de leur navigateur.
  if [ "$NAVIGATEURS" = "chromium webkit" ]; then node_modules/.bin/playwright test; else node_modules/.bin/playwright test --project="*-$NAVIGATEURS"; fi

  etape "Interface : barre d'onglets dans ${NAVIGATEURS/ / et } (Playwright)"
  # Sa propre configuration (e2e/coque), sur le même build. Ses captures y restent sautées.
  for n in $NAVIGATEURS; do node_modules/.bin/playwright test -c e2e/coque/playwright.config.ts --project="coque-$n"; done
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
