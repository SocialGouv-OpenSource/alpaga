#!/bin/bash
# Construit sur ce Mac l'APK Android d'une version, signé par la clé de l'utilisateur, puis le
# vérifie : signature, version du tag, architecture. Il ne publie rien.
#
# Usage, depuis une copie propre au commit du tag :
#   outils/version-android.sh v0.2.0
#
# Prérequis : JDK 17, SDK et NDK Android (JAVA_HOME, ANDROID_HOME, NDK_HOME), la cible Rust
# aarch64-linux-android, et la clé de signature créée une fois pour toutes (README, « Android :
# version de test signée ») : ~/.alpaga/signature-android.p12, ou le chemin donné par
# ALPAGA_ANDROID_KEYSTORE, avec son mot de passe dans le trousseau de macOS (« Alpaga Android »).
set -euo pipefail

TAG=${1:?Usage : outils/version-android.sh vX.Y.Z}
CLE=${ALPAGA_ANDROID_KEYSTORE:-$HOME/.alpaga/signature-android.p12}

cd "$(git rev-parse --show-toplevel)"
SORTIE=src-tauri/gen/android/app/build/outputs/apk/universal/release
PRET="$SORTIE/Alpaga-Android.apk"

erreur() { echo "Erreur : $*" >&2; exit 1; }

for variable in JAVA_HOME ANDROID_HOME NDK_HOME; do
  [ -n "${!variable:-}" ] || erreur "$variable n'est pas définie (README, « Version mobile »)"
done
OUTILS=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
[ -x "$OUTILS/apksigner" ] && [ -x "$OUTILS/aapt2" ] || erreur "apksigner ou aapt2 absent de $OUTILS"
[ -f "$CLE" ] || erreur "clé de signature introuvable : $CLE (README, « Android : version de test signée »)"

# Copie propre au commit du tag.
git fetch --quiet origin "refs/tags/$TAG:refs/tags/$TAG" || erreur "tag $TAG introuvable sur origin"
[ "$(git rev-parse HEAD)" = "$(git rev-parse "$TAG^{commit}")" ] || erreur "la copie n'est pas au commit de $TAG"
[ -z "$(git status --porcelain)" ] || erreur "la copie a des changements : partir d'une copie propre"
VERSION=$(node -p "require('./src-tauri/tauri.conf.json').version")
[ "v$VERSION" = "$TAG" ] || erreur "le tag ne correspond pas à la version de src-tauri/tauri.conf.json"
grep -qx aarch64-linux-android <<<"$(rustup target list --installed)" ||
  erreur "cible Android absente : rustup target add aarch64-linux-android"

# Mot de passe de la clé : lu dans le trousseau et passé à Gradle, jamais affiché ni écrit.
if [ -z "${ALPAGA_ANDROID_KEYSTORE_PASSWORD:-}" ]; then
  ALPAGA_ANDROID_KEYSTORE_PASSWORD=$(security find-generic-password -s "Alpaga Android" -a signature -w) ||
    erreur "mot de passe de la clé absent du trousseau (README, « Android : version de test signée »)"
fi
export ALPAGA_ANDROID_KEYSTORE=$CLE ALPAGA_ANDROID_KEYSTORE_PASSWORD

npm ci
rm -rf "$SORTIE"
# Téléphones 64 bits (arm64-v8a) : la quasi-totalité de ceux qui ont Android 8 ou plus.
npm run tauri android build -- --apk --target aarch64
[ -f "$SORTIE/app-universal-release.apk" ] || erreur "pas d'APK signé dans $SORTIE"
mv "$SORTIE/app-universal-release.apk" "$PRET"

# Signature valide, et pas celle de débogage ; version du tag ; arm64-v8a.
certificats=$("$OUTILS/apksigner" verify --print-certs "$PRET") || erreur "signature de l'APK invalide"
if grep -q "CN=Android Debug" <<<"$certificats"; then erreur "APK signé par la clé de débogage"; fi
badging=$("$OUTILS/aapt2" dump badging "$PRET")
grep -q "versionName='$VERSION'" <<<"$badging" ||
  erreur "version de l'APK : $(grep -o "versionName='[^']*'" <<<"$badging")"
grep -qx "native-code: 'arm64-v8a'" <<<"$badging" || erreur "architectures : $(grep native-code <<<"$badging")"

echo "Vérifié : $PRET (version $VERSION, arm64-v8a, signé)"
grep "certificate SHA-256 digest" <<<"$certificats"
shasum -a 256 "$PRET"
