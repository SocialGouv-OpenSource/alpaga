#!/bin/bash
# Vérifications à lancer avant d'ouvrir une PR :
#   npm run verifier                tout, dans l'ordre ci-dessous
#   outils/verifier.sh <parties>    seulement les parties nommées, une ou plusieurs :
#     moteur        formatage, clippy et essais du moteur
#     interface     types, build de Vite et essais de l'interface
#     navigateurs   build de Vite, puis essais des navigateurs (chromium et webkit)
#     chromium      ou webkit : les essais d'un seul navigateur
#   et, seulement si on les nomme, car « npm run verifier » ne les joue pas :
#     tui           formatage, clippy et essais de la TUI (tui.yml les lance ainsi)
#     outils        les essais des scripts de ce dossier (outils/*.essai.sh)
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

# Sans argument : toutes les parties, sauf la TUI et les outils.
PARTIES=" ${*:-moteur interface chromium webkit} "
for p in $PARTIES; do
  case "$p" in
    moteur | interface | chromium | webkit | tui | outils) ;;
    navigateurs) PARTIES="$PARTIES chromium webkit " ;;
    *) echo "Partie inconnue : $p (moteur, interface, navigateurs, chromium, webkit, tui ou outils)." >&2; exit 2 ;;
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

if partie moteur || partie tui; then
  # Le code compilé est celui des dossiers relus dans le dépôt (#1177).
  etape "Copies de ruma (outils/copies-ruma.sh)"
  outils/copies-ruma.sh
fi

if partie moteur; then
  etape "Moteur : formatage (cargo fmt --check)"
  if ! cargo fmt --manifest-path "$MANIFESTE" --check; then
    echo "Le moteur n'est pas formaté : lancer « cargo fmt --manifest-path $MANIFESTE », puis recommencer." >&2
    exit 1
  fi
fi

if partie tui; then
  etape "TUI : formatage (cargo fmt --check)"
  if ! cargo fmt --manifest-path tui/Cargo.toml --all --check; then
    echo "La TUI n'est pas formatée : lancer « cargo fmt --manifest-path tui/Cargo.toml --all », puis recommencer." >&2
    exit 1
  fi
fi

if partie outils; then
  for essai in outils/*.essai.sh; do
    etape "Outils : $essai"
    # Sans la configuration git du poste : une signature obligatoire, par exemple, ferait échouer
    # les essais qui fabriquent un dépôt.
    GIT_CONFIG_GLOBAL=/dev/null "$essai"
  done
fi

# Les essais des navigateurs portent sur ce build (`dist/`, servi par vite preview).
if partie interface || [ -n "$NAVIGATEURS" ]; then
  etape "Interface : types (tsc) et build (Vite)"
  npm run build
fi

# Les essais demandés sont obligatoires. Une lecture de package.json en panne
# ne doit pas les faire sauter en silence (#1545).
if partie interface; then
  etape "Interface : tests (npm test)"
  # Worktree créée avant l'arrivée de Vitest : ses node_modules ne l'ont pas.
  if [ ! -d node_modules/vitest ]; then
    echo "Vitest n'est pas installé dans cette copie : lancer « npm install », puis recommencer." >&2
    exit 1
  fi
  npm test
fi

# Accessibilité dans Chromium et WebKit, sur le build qui vient d'être fait (#137).
if [ -n "$NAVIGATEURS" ]; then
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

if partie tui; then
  etape "TUI : clippy, avertissements refusés"
  cargo clippy --manifest-path tui/Cargo.toml --locked -p alpaga-tui --all-targets -- -D warnings

  # Une panique de la TUI n'envoie rien de personnel (#1699). L'adresse des rapports est celle de la
  # compilation : sans elle, rien ne part, et il n'y a rien à lire. Celle-ci est fictive et reste sur
  # cette machine, où l'essai écoute ; il refuse toute autre adresse que 127.0.0.1. Avant les autres
  # essais : ils recompilent le moteur sans elle, et la suite s'en sert.
  etape "TUI : rapports d'erreur, avec une adresse fictive de cette machine"
  # « cargo test » réussit aussi quand aucun essai ne porte le nom demandé.
  if ! grep -qsx 'mod preuve;' tui/app/src/rapports.rs ||
    ! grep -qs 'fn une_panique_de_la_tui_n_envoie_rien_de_personnel' tui/app/src/rapports/preuve.rs; then
    echo "La preuve des rapports d'erreur n'est plus dans « rapports:: » : cette étape ne la lancerait plus." >&2
    exit 1
  fi
  ALPAGA_RAPPORTS_ADRESSE=http://clepublique@127.0.0.1:14317/7 \
    cargo test --manifest-path tui/Cargo.toml --locked -p alpaga-tui --lib rapports::

  # Sur le faux serveur Matrix de matrix-sdk : jamais de compte réel.
  etape "TUI : essais"
  cargo test --manifest-path tui/Cargo.toml --locked -p alpaga-tui
fi

printf '\n\033[1mTout est bon.\033[0m\n'
