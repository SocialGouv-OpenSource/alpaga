#!/usr/bin/env bash
# Contrôle, avant la publication, le latest.json que lisent toutes les apps installées (#908) :
# la version est celle du tag, chaque plateforme attendue y est, et chacune mène à un fichier
# joint à la version, avec sa signature, faite pour ce numéro de version.
# Le macOS minimal (`minimumMacOS`, #1431) y est, et c'est celui de l'app Mac jointe.
# Usage : verifier-latest-json.sh [--sans-archives] <tag vX.Y.Z> <adresse du dossier des fichiers> <dossier>
# Le dossier est celui qui sera publié : les fichiers sous leurs noms stables, leurs .sig et
# latest.json. Avec --sans-archives, le contenu des archives n'est pas lu : retirer-version.sh ne
# les télécharge pas.
set -euo pipefail
archives=1
if [ "${1:-}" = --sans-archives ]; then archives=0; shift; fi
tag=${1:?le tag est requis}
base=${2:?l adresse des fichiers est requise}
dossier=${3:?le dossier est requis}
json=$dossier/latest.json

echecs=0
erreur() { echo "::error::latest.json : $1"; echecs=1; }

if ! jq -e '.platforms | type == "object"' "$json" > /dev/null; then
  erreur "absent ou illisible."
  exit 1
fi

version=$(jq -r .version "$json")
[ "$version" = "${tag#v}" ] || erreur "la version est « $version », le tag est $tag."

# Ce que cherchent les apps : le système seul, ou suivi du type d'installation.
for p in darwin-aarch64 darwin-aarch64-app darwin-x86_64 darwin-x86_64-app \
  windows-x86_64 windows-x86_64-nsis windows-x86_64-msi linux-x86_64 linux-x86_64-appimage; do
  jq -e --arg p "$p" '.platforms[$p]' "$json" > /dev/null || erreur "la plateforme $p manque."
done

# Un champ absent ou illisible ferait proposer la version à tous les Mac. Les versions jusqu'à la
# 0.4.28 ne l'ont pas : elles restent bonnes, pour les essais et pour un retrait.
minimum=$(jq -r '.minimumMacOS // ""' "$json")
if [ -z "$minimum" ]; then
  [ "$(printf '%s\n' 0.4.28 "$version" | sort -V | tail -1)" = 0.4.28 ] || erreur "la clé minimumMacOS manque."
elif ! [[ "$minimum" =~ ^[0-9]{1,4}(\.[0-9]{1,4}){0,2}$ ]]; then
  erreur "la clé minimumMacOS vaut « $minimum », un numéro comme « 13.0 » est attendu."
elif [ "$archives" -eq 1 ]; then
  if ! app=$("$(dirname "$0")/assembler-latest-json.macos.py" "$dossier/Alpaga-macOS.app.tar.gz"); then
    erreur "la clé minimumMacOS n'a pas pu être comparée à l'app (raison ci-dessus)."
  elif [ "$app" != "$minimum" ]; then
    erreur "la clé minimumMacOS vaut « $minimum », l'app Mac jointe demande « $app »."
  fi
fi

while IFS=$'\t' read -r p url signature; do
  fichier=${url#"$base"/}
  if [ "$fichier" = "$url" ] || [[ "$fichier" == */* ]]; then
    erreur "$p : l'adresse « $url » n'est pas dans $base."
  elif [ ! -s "$dossier/$fichier" ]; then
    erreur "$p : « $fichier » n'est pas joint à la version."
  elif [ ! -s "$dossier/$fichier.sig" ] || [ "$signature" != "$(tr -d '\n' < "$dossier/$fichier.sig")" ]; then
    erreur "$p : la signature n'est pas celle de « $fichier »."
  else
    # Le commentaire signé dit pour quelle version l'archive a été signée. Les apps refusent une
    # archive qui ne le dit pas, ou qui en dit une autre (`requireSignedVersion`, #990).
    signee=$(base64 -d <<< "$signature" 2> /dev/null | sed -n 's/^trusted comment: //p' | tr '\t' '\n' | sed -n 's/^version://p' || true)
    [ "$signee" = "$version" ] || erreur "$p : « $fichier » est signé pour la version « ${signee:-(aucune)} », pas pour $version : les apps installées le refuseraient."
  fi
done < <(jq -r '.platforms | to_entries[] | [.key, .value.url // "", .value.signature // ""] | map(if . == "" then "(vide)" else . end) | @tsv' "$json")

[ "$echecs" -eq 0 ] && echo "latest.json : version $version, toutes les adresses mènent à un fichier de la version."
exit "$echecs"
