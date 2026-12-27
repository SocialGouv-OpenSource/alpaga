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

# Le moteur de la voix est-il compilé optimisé ? Lu dans les règles de CMake que `make` a exécutées :
# pour chaque fichier compilé, `third_party` compris, sa ligne de compilation et les options de sa
# cible. Pas dans ce que `make` écrit : il compile sur plusieurs cœurs, et ses lignes se mélangent.
optimisee() {
  local racine=$1 construction objets lus objet cible langue ligne options nombre
  construction=$(find "$racine" -path '*ct2rs-sys*/out/build/CMakeCache.txt')
  [ -n "$construction" ] && [ "$(wc -l <<< "$construction")" -eq 1 ] || rater "il faut une seule construction du moteur, lu : « $construction »"
  construction=${construction%/CMakeCache.txt}
  objets=$(mktemp) lus=$(mktemp)
  find "$construction" -name '*.o' -not -path '*/CompilerIdC*' > "$objets"
  while read -r objet; do
    cible="${objet%.dir/*}.dir"
    case $objet in
      *.c.o) langue=C ;;
      *.cc.o | *.cpp.o) langue=CXX ;;
      *) rater "langue inconnue : $objet" ;;
    esac
    # Une seule ligne le compile. Une option propre à ce fichier s'y lit, après celles de la cible.
    ligne=$(grep -F -- " -o CMakeFiles/${objet##*/CMakeFiles/} -c " "$cible/build.make") || rater "aucune ligne ne compile $objet"
    [ "$(wc -l <<< "$ligne")" -eq 1 ] && [[ $ligne = *"\$(${langue}_FLAGS)"* ]] || rater "ligne inattendue pour $objet : $ligne"
    options=$(sed -n "s/^${langue}_FLAGS = //p" "$cible/flags.make")
    echo "${ligne/"\$(${langue}_FLAGS)"/$options}"
  done < "$objets" > "$lus"
  nombre=$(wc -l < "$objets" | tr -d ' ')
  [ "$nombre" -gt 0 ] && [ "$(wc -l < "$lus" | tr -d ' ')" = "$nombre" ] || rater "$(wc -l < "$lus") lignes lues pour $nombre fichiers compilés"
  echo "Options lues, par nombre de fichiers ($(grep -c /third_party/ "$objets") sur $nombre sont de third_party) :"
  # La dernière option l'emporte.
  awk '{ o = "sans -O"; n = "sans NDEBUG"; for (i = 1; i <= NF; i++) { if ($i ~ /^-O/) o = $i; if ($i ~ /^-DNDEBUG/) n = "NDEBUG"; if ($i ~ /^-UNDEBUG/) n = "sans NDEBUG" } print o ", " n }' "$lus" | sort | uniq -c | tee "$objets"
  [ "$(sed 's/^ *[0-9]* //' "$objets")" = "-O3, NDEBUG" ] || rater "des fichiers sans -O3 ou sans NDEBUG"
  echo "Moteur de la voix : $nombre fichiers, tous compilés avec -O3 et NDEBUG. Une ligne :"
  grep -m1 kernels "$lus" || head -1 "$lus"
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
