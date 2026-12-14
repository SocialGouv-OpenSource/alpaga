#!/bin/bash
# Vérifie les paquets Linux d'Alpaga, comme le fait le job « linux » de build.yml après chaque
# build : version de src-tauri/tauri.conf.json et architecture x86-64 du .deb, lien de retour de
# la connexion déclaré dans son .desktop, AppImage exécutable x86-64.
#
# Usage : outils/verifier-linux.sh chemin/du/fichier.deb chemin/du/fichier.AppImage
# Prérequis : dpkg-deb et file (Debian, Ubuntu).
set -euo pipefail

erreur() { echo "Erreur : $*" >&2; exit 1; }

[ $# -eq 2 ] && [ -f "$1" ] && [ -f "$2" ] || erreur "il faut un .deb puis une AppImage, et ils doivent exister : $*"
DEB=$1
APPIMAGE=$2
RACINE=$(git rev-parse --show-toplevel)
VERSION=$(node -p "require('$RACINE/src-tauri/tauri.conf.json').version")
SCHEMA=$(node -p "require('$RACINE/src-tauri/tauri.conf.json').plugins['deep-link'].desktop.schemes[0]")

version=$(dpkg-deb --field "$DEB" Version)
[ "$version" = "$VERSION" ] || erreur "version du .deb : $version, attendue : $VERSION"
architecture=$(dpkg-deb --field "$DEB" Architecture)
[ "$architecture" = amd64 ] || erreur "architecture du .deb : $architecture, attendue : amd64"

# Le .desktop du paquet déclare le lien de retour de la connexion (greffon deep-link).
contenu=$(mktemp -d)
trap 'rm -rf "$contenu"' EXIT
dpkg-deb -x "$DEB" "$contenu"
desktops=("$contenu"/usr/share/applications/*.desktop)
[ -f "${desktops[0]}" ] || erreur "le .deb n'a pas de .desktop dans /usr/share/applications"
mime=$(grep -h '^MimeType=' "${desktops[@]}" || true)
grep -Eq "^MimeType=(.*;)?x-scheme-handler/${SCHEMA//./\\.}(;|$)" <<<"$mime" ||
  erreur "le .desktop du .deb ne déclare pas le lien de retour $SCHEMA:// (${mime:-aucun MimeType})"

type=$(file -b "$APPIMAGE")
case "$type" in
  *"ELF 64-bit"*x86-64*) ;;
  *) erreur "l'AppImage n'est pas un exécutable x86-64 : $type" ;;
esac

echo "Vérifié : $DEB (version $VERSION, amd64, lien de retour $SCHEMA://) et $APPIMAGE (x86-64)"
sha256sum "$DEB" "$APPIMAGE"
