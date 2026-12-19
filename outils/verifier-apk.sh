#!/bin/bash
# Vérifie l'APK Android d'Alpaga, comme le fait le job « android » de build.yml après chaque
# build : version de src-tauri/tauri.conf.json, téléphones 64 bits (arm64-v8a) seulement et la
# signature attendue :
# - APK de version : une signature valide qui n'est pas celle de débogage ;
# - APK d'essai (--debogage, build à la demande, #445) : la clé de débogage, jamais une autre.
#   Il s'installe ainsi sur l'émulateur, et ne peut pas passer pour une version.
#
# Usage : outils/verifier-apk.sh chemin/du/fichier.apk
#         outils/verifier-apk.sh --debogage chemin/du/fichier.apk
# Prérequis : ANDROID_HOME, avec des build-tools (apksigner, aapt2).
set -euo pipefail

erreur() { echo "Erreur : $*" >&2; exit 1; }

DEBOGAGE=0
if [ "${1:-}" = --debogage ]; then DEBOGAGE=1; shift; fi
[ $# -eq 1 ] && [ -f "$1" ] || erreur "il faut un seul .apk, et il doit exister : $*"
APK=$1
[ -n "${ANDROID_HOME:-}" ] || erreur "ANDROID_HOME n'est pas définie"
OUTILS=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
[ -x "$OUTILS/apksigner" ] && [ -x "$OUTILS/aapt2" ] || erreur "apksigner ou aapt2 absent de $OUTILS"
RACINE=$(git rev-parse --show-toplevel)
VERSION=$(node -p "require('$RACINE/src-tauri/tauri.conf.json').version")

# Sorties lues d'abord : avec pipefail, `… | grep -q` échoue au hasard (SIGPIPE).
badging=$("$OUTILS/aapt2" dump badging "$APK")
grep -q "versionName='$VERSION'" <<<"$badging" ||
  erreur "version de l'APK : $(grep -o "versionName='[^']*'" <<<"$badging"), attendue : $VERSION"
grep -qx "native-code: 'arm64-v8a'" <<<"$badging" || erreur "architectures : $(grep native-code <<<"$badging")"

certificats=$("$OUTILS/apksigner" verify --print-certs "$APK") || erreur "signature de l'APK invalide"
if [ "$DEBOGAGE" = 1 ]; then
  grep -q "CN=Android Debug" <<<"$certificats" || erreur "APK d'essai qui n'est pas signé par la clé de débogage"
  echo "Vérifié : $APK (version $VERSION, arm64-v8a, clé de débogage)"
else
  if grep -q "CN=Android Debug" <<<"$certificats"; then erreur "APK signé par la clé de débogage"; fi
  echo "Vérifié : $APK (version $VERSION, arm64-v8a, signé)"
  grep "certificate SHA-256 digest" <<<"$certificats"
fi
if command -v sha256sum >/dev/null; then sha256sum "$APK"; else shasum -a 256 "$APK"; fi
