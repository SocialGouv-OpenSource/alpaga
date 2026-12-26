#!/bin/bash
# L'app d'essai avec la voix, pour un Mac à puce Apple (branche jetable) : ce qu'elle doit être
# avant d'être donnée, puis si elle s'ouvre.
#
# Usage : outils/app-voix-mac.sh optimisee <dossier de cargo>
#         outils/app-voix-mac.sh controler <app>
#         outils/app-voix-mac.sh ouvrir <app>     (sur une machine de GitHub seulement)
set -euo pipefail
export LC_ALL=en_US.UTF-8
rater() { echo "ÉCHEC : $1" >&2; exit 1; }

# Le moteur de la voix est-il compilé optimisé ? Lu dans les lignes que le compilateur a reçues :
# VERBOSE=1 les fait écrire à CMake, et cargo garde ce qu'écrit la construction d'une crate.
optimisee() {
  local racine=$1 journal lignes objets mauvaises
  journal=$(find "$racine" -path '*ct2rs-sys*' -type f \( -name output -o -name stdout \) -exec grep -lE 'Built target ctranslate2' {} + | head -2)
  [ -n "$journal" ] && [ "$(wc -l <<< "$journal")" -eq 1 ] || rater "il faut un seul journal de construction du moteur, lu : « $journal »"
  lignes=$(mktemp)
  grep -E '(clang|c\+\+|cc)[^ ]* .* -c [^ ]+\.(c|cc|cpp)$' "$journal" > "$lignes" || rater "aucune ligne de compilation : CMake ne les a pas écrites"
  # Une ligne par fichier compilé : sinon, il en manque.
  objets=$(find "$racine" -path '*ct2rs-sys*/build/CMakeFiles/*' -name '*.o' -not -path '*/CompilerIdC*' | wc -l | tr -d ' ')
  [ "$(wc -l < "$lignes" | tr -d ' ')" = "$objets" ] || rater "$(wc -l < "$lignes") lignes de compilation pour $objets fichiers compilés"
  # La dernière option -O l'emporte.
  mauvaises=$(awk '{ o = ""; n = 0; for (i = 1; i <= NF; i++) { if ($i ~ /^-O/) o = $i; if ($i ~ /^-DNDEBUG/) n = 1; if ($i ~ /^-UNDEBUG/) n = 0 } if (o != "-O3" || !n) print }' "$lignes")
  [ -z "$mauvaises" ] || { head -3 <<< "$mauvaises" >&2; rater "$(wc -l <<< "$mauvaises") lignes sur $objets sans -O3 ou sans NDEBUG"; }
  echo "Moteur de la voix : $objets fichiers, tous compilés avec -O3 et NDEBUG. Une ligne :"
  grep -m1 'kernels' "$lignes" || head -1 "$lignes"
}

controler() {
  local app=$1 binaire="$1/Contents/MacOS/alpaga-essai-voix" infos="$1/Contents/Info.plist" droits
  lire() { /usr/libexec/PlistBuddy -c "Print :$1" "$infos"; }
  [ "$(lire CFBundleIdentifier)" = fr.gouv.social.alpaga.essai-voix ] || rater "autre identifiant"
  [ "$(lire CFBundleName)" = "Alpaga Essai Voix" ] || rater "autre nom"
  [ -x "$binaire" ] || rater "le programme ne peut pas s'exécuter"

  codesign --verify --deep --strict --verbose=1 "$app" || rater "signature non valide"
  grep -q '^Signature=adhoc' <<< "$(codesign -dvv "$app" 2>&1)" || rater "signature d'une autre sorte"
  droits=$(codesign -d --entitlements - --xml "$app" 2>/dev/null | plutil -convert json -o - -)
  [ "$droits" = '{"com.apple.security.device.audio-input":true}' ] || rater "autres droits : $droits"

  [ "$(lipo -archs "$binaire")" = arm64 ] || rater "autre processeur : $(lipo -archs "$binaire")"
  if otool -L "$binaire" | sed 1d | awk '{ print $1 }' | grep -vE '^(/usr/lib/|/System/Library/)'; then rater "bibliothèque hors du système"; fi

  # Ces quatre fichiers, et rien d'autre : ni modèle, ni réglage, ni produit.
  diff <(cd "$app" && find . ! -type d | LC_ALL=C sort) - <<'LISTE' || rater "autre contenu"
./Contents/Info.plist
./Contents/MacOS/alpaga-essai-voix
./Contents/Resources/icon.icns
./Contents/_CodeSignature/CodeResources
LISTE
  cmp "$app/Contents/Resources/icon.icns" src-tauri/icons/essai/icon.icns || rater "ce n'est pas l'icône d'essai"
  echo "App contrôlée : version $(lire CFBundleShortVersionString), macOS $(lire LSMinimumSystemVersion) au moins, arm64, signature ad hoc valide, micro seul, quatre fichiers."
}

# L'app s'ouvre comme par un double clic, et vit vingt secondes. Ni clic ni micro.
ouvrir() {
  local app binaire journal pid="" fin
  app=$(cd "$1" && pwd -P) # Le chemin entier, comme macOS le donne au programme.
  binaire="$app/Contents/MacOS/alpaga-essai-voix"
  [ "${GITHUB_ACTIONS:-}" = true ] && [ "${RUNNER_ENVIRONMENT:-}" = github-hosted ] || rater "seulement sur une machine de GitHub"
  journal=$(mktemp)
  open -n --env RUST_LOG=info --stdout "$journal" --stderr "$journal" "$app" || rater "macOS refuse d'ouvrir l'app"
  for _ in $(seq 1 30); do
    pid=$(pgrep -f "^$binaire" | head -1) || true
    [ -z "$pid" ] || break
    sleep 1
  done
  [ -n "$pid" ] || { tail -n 40 "$journal"; rater "aucun programme après 30 s"; }
  fin=$((SECONDS + 20))
  while [ "$SECONDS" -lt "$fin" ]; do
    kill -0 "$pid" 2>/dev/null || { tail -n 40 "$journal"; rater "l'app s'est arrêtée seule"; }
    sleep 1
  done
  tail -n 15 "$journal"
  echo "L'app s'est ouverte, et vit toujours après 20 s."
  kill "$pid"
}

[ $# = 2 ] && [ -e "$2" ] || rater "usage : app-voix-mac.sh optimisee|controler|ouvrir <chemin>"
case $1 in
  optimisee | controler | ouvrir) "$1" "$2" ;;
  *) rater "geste inconnu : $1" ;;
esac
