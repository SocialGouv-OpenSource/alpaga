#!/usr/bin/env bash
# Assemble le latest.json d'« Alpaga Essai » et le joint à la pré-version au tag fixe « essai »,
# l'adresse que lit l'app d'essai (updates.rs). Jamais « Latest » : les apps des agents ne le
# voient pas.
#
# Usage : outils/publier-latest-json-essai.sh v0.4.31-essai.1 <dossier>
# Le dossier contient les fichiers de mise à jour déjà joints à la pré-version du tag, sous leurs
# noms stables, et leurs .sig. Une plateforme absente n'entre pas dans latest.json.
# Prérequis : gh, avec un jeton qui écrit les versions du dépôt (GH_TOKEN), et DEPOT.
#
# assembler-latest-json.sh ne s'y prête pas : il exige toutes les plateformes d'une version.
set -euo pipefail

erreur() { echo "::error::$*" >&2; exit 1; }

tag=${1:?le tag est requis}
dossier=${2:?le dossier est requis}
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+-essai\.[0-9]+$ ]] || erreur "« $tag » n'est pas un tag d'essai."
: "${DEPOT:?}"
version=${tag#v}
base="https://github.com/$DEPOT/releases/download/$tag"
travail=$(mktemp -d)
trap 'rm -rf "$travail"' EXIT

plateformes='{}'
# ajouter <fichier> <plateforme> <plateforme suivie du type d'installation>
ajouter() {
  [ -s "$dossier/$1" ] || { echo "Sans $1 : pas de $2."; return 0; }
  [ -s "$dossier/$1.sig" ] || erreur "$1.sig est absent ou vide."
  local signature signee
  signature=$(tr -d '\n' < "$dossier/$1.sig")
  # Les apps refusent une archive signée pour un autre numéro (`requireSignedVersion`, #990).
  signee=$(base64 -d <<<"$signature" 2>/dev/null | sed -n 's/^trusted comment: //p' | tr '\t' '\n' | sed -n 's/^version://p' || true)
  [ "$signee" = "$version" ] || erreur "$1 est signé pour la version « ${signee:-(aucune)} », pas pour $version."
  plateformes=$(jq --arg a "$2" --arg b "$3" --arg s "$signature" --arg u "$base/$1" \
    '. + {($a): {signature: $s, url: $u}, ($b): {signature: $s, url: $u}}' <<<"$plateformes")
}
ajouter Alpaga-Essai-macOS-arm64.app.tar.gz darwin-aarch64 darwin-aarch64-app
ajouter Alpaga-Essai-Windows-x64-setup.exe windows-x86_64 windows-x86_64-nsis
ajouter Alpaga-Essai-Linux-x64.AppImage linux-x86_64 linux-x86_64-appimage
[ "$plateformes" != '{}' ] || erreur "aucune plateforme : latest.json n'est pas publié."

# Le macOS minimal de l'app Mac (#1431), lu dans son archive.
macos=""
if [ -s "$dossier/Alpaga-Essai-macOS-arm64.app.tar.gz" ]; then
  macos=$("$(dirname "$0")/assembler-latest-json.macos.py" "$dossier/Alpaga-Essai-macOS-arm64.app.tar.gz")
fi

jq -n --arg version "$version" --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --arg macos "$macos" \
  --argjson plateformes "$plateformes" \
  '{version: $version, notes: "Version d’essai \($version).", pub_date: $date}
   + (if $macos == "" then {} else {minimumMacOS: $macos} end)
   + {platforms: $plateformes}' > "$travail/latest.json"
jq . "$travail/latest.json"

# Un ancien lancement relancé ne fait pas reculer l'adresse.
actuelle=$(gh release download essai -R "$DEPOT" -p latest.json -O - 2>/dev/null | jq -r '.version // ""' || true)
if [ -n "$actuelle" ] && [ "$actuelle" != "$version" ] &&
  [ "$(printf '%s\n%s\n' "$actuelle" "$version" | sort -V | tail -n 1)" = "$actuelle" ]; then
  echo "::notice::latest.json de l'essai annonce déjà $actuelle, plus récente que $version : inchangé."
  exit 0
fi

if ! gh release create essai -R "$DEPOT" --target "${GITHUB_SHA:?}" --prerelease --latest=false \
  --title "Alpaga Essai : mise à jour automatique" \
  --notes "Adresse que lit « Alpaga Essai » pour se mettre à jour. Rien à télécharger ici."; then
  echo "La pré-version « essai » existe peut-être déjà."
fi
etat=$(gh release view essai -R "$DEPOT" --json isDraft,isPrerelease -q '"\(.isDraft) \(.isPrerelease)"')
[ "$etat" = "false true" ] || erreur "« essai » n'est pas une pré-version publiée (brouillon, pré-version : $etat)."
gh release upload essai "$travail/latest.json" -R "$DEPOT" --clobber
