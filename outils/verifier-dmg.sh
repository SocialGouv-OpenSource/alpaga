#!/bin/bash
# Vérifie le .dmg Mac d'Alpaga, comme le fait le job « macos » de build.yml après chaque build :
# somme de contrôle, binaires exécutables, signature valide sur les deux architectures (Apple
# Silicon et Intel), version et macOS minimal de src-tauri/tauri.conf.json. Signature attendue :
# - adhoc (par défaut) : signature ad hoc, celle d'un build lancé à la main ;
# - developer-id : certificat « Developer ID Application » de l'équipe d'Alpaga, horodaté par
#   Apple, pour l'app (avec le « hardened runtime ») et pour le .dmg ;
# - notarisee : la même, l'app et le .dmg notarisés par Apple, ticket agrafé, acceptés par
#   Gatekeeper.
# Le nom du titulaire du certificat n'est jamais affiché.
#
# Usage : outils/verifier-dmg.sh [--signature adhoc|developer-id|notarisee] chemin/du/fichier.dmg
#
# Pour une autre app que la version d'Alpaga (« Alpaga Essai », essai.yml), l'environnement peut
# donner : NOM (nom de l'app, « Alpaga »), VERSION_ATTENDUE (celle de tauri.conf.json) et
# ARCHS (« arm64 x86_64 »).
set -euo pipefail

erreur() { echo "Erreur : $*" >&2; exit 1; }

SIGNATURE=adhoc
if [ "${1:-}" = --signature ]; then
  [ $# -ge 2 ] || erreur "--signature demande adhoc, developer-id ou notarisee"
  SIGNATURE=$2
  shift 2
fi
case "$SIGNATURE" in
  adhoc | developer-id | notarisee) ;;
  *) erreur "signature inconnue : $SIGNATURE (adhoc, developer-id ou notarisee)" ;;
esac
[ $# -eq 1 ] && [ -f "$1" ] || erreur "il faut un seul .dmg, et il doit exister : $*"
DMG=$1
RACINE=$(git rev-parse --show-toplevel)
VERSION=${VERSION_ATTENDUE:-$(node -p "require('$RACINE/src-tauri/tauri.conf.json').version")}
NOM=${NOM:-Alpaga}
ARCHS=${ARCHS:-arm64 x86_64}
MINIMUM=$(node -p "require('$RACINE/src-tauri/tauri.conf.json').bundle.macOS.minimumSystemVersion")
# L'équipe Apple d'Alpaga, la même pour le Mac et pour l'iPhone.
EQUIPE=$(node -p "require('$RACINE/src-tauri/tauri.ios.conf.json').bundle.iOS.developmentTeam")

hdiutil verify -quiet "$DMG" || erreur "somme de contrôle du .dmg invalide"
point=$(mktemp -d)
hdiutil attach -nobrowse -readonly -noautoopen -quiet -mountpoint "$point" "$DMG"
trap 'hdiutil detach -quiet "$point" || true; rmdir "$point" 2>/dev/null || true' EXIT

# Certificat Developer ID de l'équipe et horodatage d'Apple, dans la sortie de `codesign -dvv`, qui
# nomme le titulaire : elle n'est pas affichée.
apple() { # sortie de codesign -dvv, objet vérifié
  grep -q '^Authority=Developer ID Application: ' <<<"$1" || { echo "$2 : pas signé par un certificat Developer ID Application" >&2; return 1; }
  grep -q "^TeamIdentifier=$EQUIPE\$" <<<"$1" || { echo "$2 : pas signé par l'équipe $EQUIPE" >&2; return 1; }
  grep -q '^Timestamp=' <<<"$1" || { echo "$2 : signature sans horodatage d'Apple" >&2; return 1; }
}

# Gatekeeper, sans afficher la sortie de spctl, qui nomme aussi le titulaire.
gatekeeper() { # options de spctl --assess, objet évalué
  local sortie
  sortie=$(spctl --assess -vv "$@" 2>&1) && grep -q '^source=Notarized Developer ID$' <<<"$sortie"
}

app="$point/$NOM.app"
bin="$app/Contents/MacOS/$(/usr/libexec/PlistBuddy -c "Print :CFBundleExecutable" "$app/Contents/Info.plist")"
ok=1
codesign --verify --deep --strict --all-architectures "$app" || ok=0
# Sortie lue d'abord : avec pipefail, `codesign | grep -q` échoue au hasard (SIGPIPE).
infos=$(codesign -dvv "$app" 2>&1)
if [ "$SIGNATURE" = adhoc ]; then
  grep -q '^Signature=adhoc$' <<<"$infos" || { echo "signature pas ad hoc" >&2; ok=0; }
else
  apple "$infos" "l'app" || ok=0
  grep -Eq '^CodeDirectory .*flags=0x[0-9a-f]+\([^)]*runtime' <<<"$infos" || { echo "l'app : sans « hardened runtime »" >&2; ok=0; }
  codesign --verify --strict "$DMG" || ok=0
  apple "$(codesign -dvv "$DMG" 2>&1)" "le .dmg" || ok=0
fi
if [ "$SIGNATURE" = notarisee ]; then
  for objet in "$app" "$DMG"; do
    xcrun stapler validate -q "$objet" || { echo "$objet : pas de ticket de notarisation agrafé" >&2; ok=0; }
  done
  gatekeeper --type execute "$app" || { echo "Gatekeeper refuse de lancer l'app" >&2; ok=0; }
  gatekeeper --type open --context context:primary-signature "$DMG" || { echo "Gatekeeper refuse d'ouvrir le .dmg" >&2; ok=0; }
fi
# Un binaire sans droit d'exécution : macOS refuse d'ouvrir l'app (« Permission denied »), comme de
# la 0.4.7 à la 0.4.10 (#756).
for fichier in "$app"/Contents/MacOS/*; do
  [ -x "$fichier" ] || { echo "l'app : $(basename "$fichier") n'est pas exécutable ($(stat -f %Sp "$fichier"))" >&2; ok=0; }
done
version=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$app/Contents/Info.plist")
[ "$version" = "$VERSION" ] || { echo "version de l'app : $version, attendue : $VERSION" >&2; ok=0; }
minimum=$(/usr/libexec/PlistBuddy -c "Print :LSMinimumSystemVersion" "$app/Contents/Info.plist")
[ "$minimum" = "$MINIMUM" ] || { echo "macOS minimal de l'app : $minimum, attendu : $MINIMUM" >&2; ok=0; }
# lipo -verify_arch n'accepte qu'une architecture à la fois.
for arch in $ARCHS; do
  if lipo "$bin" -verify_arch "$arch"; then
    grep -q "minos ${MINIMUM//./\\.}\$" <<<"$(vtool -arch "$arch" -show-build "$bin")" || { echo "minimum macOS de $arch" >&2; ok=0; }
  else
    echo "architecture $arch absente : $(lipo -archs "$bin")" >&2
    ok=0
  fi
done
[ "$ok" = 1 ] || erreur "le .dmg ne passe pas les vérifications"
case "$SIGNATURE" in
  adhoc) signee="ad hoc" ;;
  developer-id) signee="Developer ID de l'équipe $EQUIPE, sans notarisation" ;;
  notarisee) signee="Developer ID de l'équipe $EQUIPE, notarisé" ;;
esac
echo "Vérifié : $DMG (version $VERSION, $ARCHS, $signee, macOS $MINIMUM minimum)"
shasum -a 256 "$DMG"
