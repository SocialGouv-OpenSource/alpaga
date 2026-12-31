#!/usr/bin/env bash
# Joint des installateurs d'« Alpaga Essai » à la pré-version du tag (essai.yml). La première
# plateforme prête la crée, les suivantes y ajoutent leurs fichiers. Elle n'est jamais marquée
# « Latest » : les apps des agents, et le site, ne la voient pas.
#
# Usage : outils/publier-essai.sh v0.4.31-essai.1 fichier…
# Prérequis : gh, avec un jeton qui écrit les versions du dépôt (GH_TOKEN), et DEPOT.
set -euo pipefail

erreur() { echo "::error::$*" >&2; exit 1; }

[ $# -ge 2 ] || erreur "usage : publier-essai.sh vX.Y.Z-essai.N fichier…"
tag=$1
shift
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+-essai\.[0-9]+$ ]] || erreur "« $tag » n'est pas un tag d'essai."
: "${DEPOT:?}"

notes="App d'essai pour les équipes qui développent Alpaga, à installer à côté d'Alpaga : elle a ses propres données. Les agents gardent Alpaga."

# Sans fichier, la création est immédiate : deux plateformes prêtes en même temps ne peuvent pas
# laisser deux brouillons. Celle qui arrive seconde échoue ici, puis relit la pré-version.
if ! gh release create "$tag" -R "$DEPOT" --verify-tag --prerelease --latest=false \
  --title "Alpaga Essai ${tag#v}" --notes "$notes"; then
  echo "La pré-version existe peut-être déjà."
fi
etat=$(gh release view "$tag" -R "$DEPOT" --json isDraft,isPrerelease -q '"\(.isDraft) \(.isPrerelease)"')
[ "$etat" = "false true" ] || erreur "$tag n'est pas une pré-version publiée (brouillon, pré-version : $etat) : rien n'est joint."

# --clobber : un job relancé remplace ses propres fichiers.
gh release upload "$tag" "$@" -R "$DEPOT" --clobber
