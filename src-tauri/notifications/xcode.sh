#!/bin/sh
# Phase « Build Rust Code (notifications) » de la cible Xcode de l'extension de
# notification (gen/apple/project.yml) : construit cette bibliothèque pour la
# plateforme et la configuration qu'Xcode compile, puis la pose là où la cible
# la lie, à côté du libapp.a de l'app.
set -eu

case "${PLATFORM_NAME:?}" in
  iphonesimulator) cible=aarch64-apple-ios-sim ;;
  iphoneos) cible=aarch64-apple-ios ;;
  *) echo "error: plateforme non prise en charge : $PLATFORM_NAME" >&2; exit 1 ;;
esac
profil=debug
if [ "${CONFIGURATION:?}" = release ]; then profil=release; fi

racine="$(cd "$(dirname "$0")/.." && pwd)" # src-tauri
dossier_target="${CARGO_TARGET_DIR:-$racine/target}"

# Environnement minimal : celui d'Xcode (SDKROOT d'iOS, options du compilateur…)
# ferait compiler pour l'iPhone les scripts de build, qui tournent sur le Mac.
env -i HOME="$HOME" PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
  ${DEVELOPER_DIR:+DEVELOPER_DIR="$DEVELOPER_DIR"} \
  CARGO_TARGET_DIR="$dossier_target" \
  IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-16.0}" \
  cargo build --manifest-path "$racine/Cargo.toml" -p alpaga-notifications --lib --target "$cible" \
  $([ "$profil" = release ] && echo --release)

destination="${SRCROOT:?}/Externals/arm64/$CONFIGURATION"
mkdir -p "$destination"
cp "$dossier_target/$cible/$profil/libalpaga_notifications.a" "$destination/"
