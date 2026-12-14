#!/bin/bash
# Vérifie le .dmg Mac d'Alpaga, comme le fait le job « macos » de build.yml après chaque build :
# somme de contrôle, signature ad hoc valide sur les deux architectures (Apple Silicon et Intel),
# version de src-tauri/tauri.conf.json, macOS 11 au minimum.
#
# Usage : outils/verifier-dmg.sh chemin/du/fichier.dmg
set -euo pipefail

erreur() { echo "Erreur : $*" >&2; exit 1; }

[ $# -eq 1 ] && [ -f "$1" ] || erreur "il faut un seul .dmg, et il doit exister : $*"
DMG=$1
RACINE=$(git rev-parse --show-toplevel)
VERSION=$(node -p "require('$RACINE/src-tauri/tauri.conf.json').version")

hdiutil verify -quiet "$DMG" || erreur "somme de contrôle du .dmg invalide"
point=$(mktemp -d)
hdiutil attach -nobrowse -readonly -noautoopen -quiet -mountpoint "$point" "$DMG"
trap 'hdiutil detach -quiet "$point" || true; rmdir "$point" 2>/dev/null || true' EXIT

app="$point/Alpaga.app"
bin="$app/Contents/MacOS/alpaga"
ok=1
codesign --verify --deep --strict --all-architectures "$app" || ok=0
# Sortie lue d'abord : avec pipefail, `codesign | grep -q` échoue au hasard (SIGPIPE).
infos=$(codesign -dv "$app" 2>&1)
grep -q '^Signature=adhoc$' <<<"$infos" || { echo "signature pas ad hoc" >&2; ok=0; }
version=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$app/Contents/Info.plist")
[ "$version" = "$VERSION" ] || { echo "version de l'app : $version, attendue : $VERSION" >&2; ok=0; }
# lipo -verify_arch n'accepte qu'une architecture à la fois.
for arch in arm64 x86_64; do
  if lipo "$bin" -verify_arch "$arch"; then
    grep -q 'minos 11\.0$' <<<"$(vtool -arch "$arch" -show-build "$bin")" || { echo "minimum macOS de $arch" >&2; ok=0; }
  else
    echo "architecture $arch absente : $(lipo -archs "$bin")" >&2
    ok=0
  fi
done
[ "$ok" = 1 ] || erreur "le .dmg ne passe pas les vérifications"
echo "Vérifié : $DMG (version $VERSION, x86_64 et arm64, ad hoc, macOS 11 minimum)"
shasum -a 256 "$DMG"
