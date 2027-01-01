#!/bin/bash
# Les parties demandées à verifier.sh doivent tourner, même si « npm pkg get » est en panne
# (#1545). Dans un dépôt jetable, les doublures notent les appels sans rien compiler ni télécharger.
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
cd "$d"
git init -q
mkdir -p outils bin tui node_modules/{vitest,@playwright/test,.bin}
cp "$ici/verifier.sh" outils/

# Un seul relevé, que Playwright et tsc passent par npx ou par node_modules/.bin (#1383).
cat > bin/commande <<'FAUX'
#!/bin/bash
set -eu
outil=${0##*/}
if [ "$outil" = npx ]; then outil=$1; shift; fi
# Avec l'adresse des rapports d'erreur, quand la commande en reçoit une (#1699).
appel="${ALPAGA_RAPPORTS_ADRESSE:+ALPAGA_RAPPORTS_ADRESSE=$ALPAGA_RAPPORTS_ADRESSE }$outil${*:+ $*}"
if [[ $appel == "npm pkg get "* ]]; then exit 42; fi
echo "$appel" >> appels
if [ "$appel" = "$PANNE" ]; then exit 23; fi
FAUX
chmod +x bin/commande
for commande in bin/{npm,npx,cargo} node_modules/.bin/{tsc,playwright} outils/{verifier-adr,copies-ruma,un.essai,deux.essai}.sh; do
  cp bin/commande "$commande"
done

# Le code, le message final et la suite exacte des appels doivent concorder.
essai() {
  local titre=$1 code=$2 panne=$3 attendus=$4 recu=0 succes=non attendu=non
  shift 4
  : > appels
  env -i HOME="$PWD" PATH="$PWD/bin:$PATH" PANNE="$panne" bash outils/verifier.sh "$@" > sortie 2>&1 || recu=$?
  if [ "$code" = 0 ]; then attendu=oui; fi
  if grep -Fq 'Tout est bon.' sortie; then succes=oui; fi
  if [ "$recu" != "$code" ] || [ "$succes" != "$attendu" ]; then
    echo "ÉCHEC  $titre (code $recu, attendu $code, succès annoncé : $succes)"
    exit 1
  fi
  if ! diff -u <(printf '%s\n' "$attendus") appels; then
    echo "ÉCHEC  $titre (commandes lancées)"
    exit 1
  fi
  echo "ok  $titre"
}

build="verifier-adr.sh
npm run build"
interface="$build
npm test"
coque="playwright test -c e2e/coque/playwright.config.ts --project=coque"
presence="playwright install --dry-run --only-shell chromium webkit"
playwright="$presence
tsc -p tsconfig.e2e.json
playwright test"
navigateurs="$playwright
$coque-chromium
$coque-webkit"

essai "interface seule" 0 "" "$interface" interface
essai "les deux navigateurs" 0 "" "$build
$navigateurs" navigateurs
essai "les navigateurs demandés deux fois ne tournent qu'une fois" 0 "" "$build
$navigateurs" navigateurs chromium webkit
essai "interface et Chromium de la CI" 0 "" "$interface
playwright install --dry-run --only-shell chromium
tsc -p tsconfig.e2e.json
playwright test --project=*-chromium
$coque-chromium" interface chromium
essai "WebKit seul" 0 "" "$build
playwright install --dry-run --only-shell webkit
tsc -p tsconfig.e2e.json
playwright test --project=*-webkit
$coque-webkit" webkit
essai "toutes les parties par défaut" 0 "" "verifier-adr.sh
copies-ruma.sh
cargo fmt --manifest-path src-tauri/Cargo.toml --check
npm run build
npm test
$navigateurs
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib"

tui="verifier-adr.sh
copies-ruma.sh
cargo fmt --manifest-path tui/Cargo.toml --all --check"
# Les essais des rapports d'erreur ont une adresse de cette machine, et les autres n'en ont pas.
rapports="ALPAGA_RAPPORTS_ADRESSE=http://clepublique@127.0.0.1:14317/7 cargo test --manifest-path tui/Cargo.toml --locked -p alpaga-tui --lib rapports::"
essai "TUI seule" 0 "" "$tui
cargo clippy --manifest-path tui/Cargo.toml --locked -p alpaga-tui --all-targets -- -D warnings
$rapports
cargo test --manifest-path tui/Cargo.toml --locked -p alpaga-tui" tui
essai "échec des rapports d'erreur de la TUI avant ses autres essais" 23 "$rapports" "$tui
cargo clippy --manifest-path tui/Cargo.toml --locked -p alpaga-tui --all-targets -- -D warnings
$rapports" tui
# « cargo test » réussit aussi quand aucun essai ne porte le nom demandé.
if ! grep -qx 'mod preuve;' "$ici/../tui/app/src/rapports.rs" ||
  ! grep -q 'fn une_panique_de_la_tui_n_envoie_rien_de_personnel' "$ici/../tui/app/src/rapports/preuve.rs"; then
  echo "ÉCHEC  la preuve des rapports d'erreur n'est plus dans « rapports:: » : verifier.sh ne la lance plus"
  exit 1
fi
echo "ok  la preuve des rapports d'erreur est bien celle que verifier.sh lance"
essai "échec du format de la TUI avant clippy" 1 "cargo fmt --manifest-path tui/Cargo.toml --all --check" "$tui" tui
essai "outils seuls" 0 "" "verifier-adr.sh
deux.essai.sh
un.essai.sh" outils
essai "échec d'un essai d'outil" 23 "deux.essai.sh" "verifier-adr.sh
deux.essai.sh" outils

essai "échec de la construction" 23 "npm run build" "$build" interface
essai "échec de Vitest avant les navigateurs" 23 "npm test" "$interface" interface navigateurs
essai "échec du contrôle de présence avant tsc" 23 "$presence" "$build
$presence" navigateurs
essai "échec de tsc avant Playwright" 23 "tsc -p tsconfig.e2e.json" "$build
$presence
tsc -p tsconfig.e2e.json" navigateurs
essai "échec de Playwright avant la barre d'onglets" 23 "playwright test" "$build
$playwright" navigateurs
essai "échec des onglets de Chromium avant WebKit" 23 "$coque-chromium" "$build
$playwright
$coque-chromium" navigateurs
