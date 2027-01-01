#!/usr/bin/env bash
# Essais de publier-latest-json-essai.sh, avec un faux « gh ».
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
export DEPOT=exemple/depot GITHUB_SHA=0000000 FAUX="$D/faux"
mkdir -p "$D/bin" "$FAUX" "$D/app/Alpaga Essai.app/Contents"
cat > "$D/bin/gh" <<'GH'
#!/usr/bin/env bash
case "$2" in
  download) cat "$FAUX/latest.json" 2>/dev/null || exit 1 ;;
  create) ;;
  view) echo "false true" ;;
  upload) cp "$4" "$FAUX/latest.json" ;;
esac
GH
chmod +x "$D/bin/gh"
export PATH="$D/bin:$PATH"

echec() { echo "ÉCHEC : $*" >&2; exit 1; }
signature() { printf 'untrusted comment: x\nabc\ntrusted comment: timestamp:1\tfile:x\tversion:%s\nabc\n' "$1" | base64 | tr -d '\n'; }
fichiers() { # fichiers <dossier> <version> <noms…>
  local d=$1 v=$2 f
  shift 2
  mkdir -p "$d"
  for f in "$@"; do
    case "$f" in
      *.tar.gz) tar -czf "$d/$f" -C "$D/app" "Alpaga Essai.app" ;;
      *) echo x > "$d/$f" ;;
    esac
    signature "$v" > "$d/$f.sig"
  done
}
cat > "$D/app/Alpaga Essai.app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>LSMinimumSystemVersion</key><string>13.0</string></dict></plist>
PLIST
publier() { "$ici/publier-latest-json-essai.sh" "$@" > "$D/sortie" 2>&1; }
lu() { jq -r "$1" "$FAUX/latest.json"; }
mac=Alpaga-Essai-macOS-arm64.app.tar.gz
exe=Alpaga-Essai-Windows-x64-setup.exe
img=Alpaga-Essai-Linux-x64.AppImage

fichiers "$D/tout" 0.4.31-essai.2 $mac $exe $img
publier v0.4.31-essai.2 "$D/tout" || { cat "$D/sortie"; echec "trois plateformes"; }
[ "$(lu '.platforms | length')" = 6 ] && [ "$(lu .minimumMacOS)" = 13.0 ] || echec "contenu attendu"
[ "$(lu '.platforms["darwin-aarch64"].url')" = "https://github.com/exemple/depot/releases/download/v0.4.31-essai.2/$mac" ] || echec "adresse du Mac"

fichiers "$D/linux" 0.4.32-essai.1 $img
publier v0.4.32-essai.1 "$D/linux" || { cat "$D/sortie"; echec "Linux seul"; }
[ "$(lu '.platforms | keys | join(" ")')" = "linux-x86_64 linux-x86_64-appimage" ] || echec "Linux seul attendu"
[ "$(lu 'has("minimumMacOS")')" = false ] || echec "pas de macOS minimal sans Mac"

# Un ancien lancement relancé ne fait pas reculer l'adresse.
publier v0.4.31-essai.2 "$D/tout" || echec "relance ancienne"
[ "$(lu .version)" = 0.4.32-essai.1 ] || echec "l'adresse a reculé"

! publier v0.4.33-essai.1 "$D/tout" || echec "signature d'un autre numéro acceptée"
! publier v0.4.33 "$D/tout" || echec "tag de version accepté"
mkdir "$D/vide"
! publier v0.4.33-essai.1 "$D/vide" || echec "aucune plateforme acceptée"
echo "publier-latest-json-essai.sh : essais réussis."
