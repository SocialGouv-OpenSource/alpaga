#!/bin/bash
# Installe un navigateur de Playwright et ses bibliothèques système sur un runner Linux de
# GitHub. Comme « npx playwright install --with-deps --only-shell », avec des délais et des
# reprises : ses bibliothèques passent par apt-installer.sh, et le navigateur a 2 min par essai.
#
# Usage : outils/navigateur-playwright.sh <chromium|webkit>
# Prérequis : npm ci, et ceux de apt-installer.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
navigateur=$1

outils/apt-installer.sh --mettre-a-jour
# Playwright liste les paquets absents, un par ligne, et sort alors en erreur.
paquets=$(node_modules/.bin/playwright install-deps --dry-run "$navigateur" | sed -nE 's/^  ([a-z0-9][^ ]*)$/\1/p' || true)
# shellcheck disable=SC2086 # un paquet par mot
[ -z "$paquets" ] || APT_A_JOUR=1 outils/apt-installer.sh $paquets
node_modules/.bin/playwright install-deps --dry-run "$navigateur" # sort en erreur s'il en manque encore

for essai in 1 2 3; do
  code=0
  timeout -k 10 "${NAVIGATEUR_DELAI:-120}" node_modules/.bin/playwright install --only-shell "$navigateur" || code=$?
  [ "$code" -ne 0 ] || exit 0
  NAVIGATEUR_DELAI=120
  # Le verrou d'une installation coupée ferait attendre la suivante.
  rm -rf "${PLAYWRIGHT_BROWSERS_PATH:-$HOME/.cache/ms-playwright}/__dirlock"
  echo "::warning title=Navigateur de Playwright::Téléchargement raté ou trop lent (code $code), essai $essai sur 3."
done
echo "::error title=Navigateur de Playwright::Trois essais ratés : relancer ce job, le code n'y est pour rien."
exit 1
