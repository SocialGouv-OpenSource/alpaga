#!/bin/bash
# Retire une version publiée (#818, #1140). Se lance d'ordinaire par le workflow « Retirer une
# version » (retirer-version.yml), qui enchaîne les trois temps ; à la main, avec le `gh` d'un
# mainteneur, si GitHub Actions est en panne :
#
#   outils/retirer-version.sh v0.4.13                               essai : montre tout, ne change rien
#   outils/retirer-version.sh v0.4.13 --retirer v0.4.13             1. revient à la version précédente
#   outils/retirer-version.sh v0.4.13 --copier <dossier>            2. copie ce qui sera supprimé
#   outils/retirer-version.sh v0.4.13 --supprimer v0.4.13 <dossier> 3. supprime
#
# Le numéro tapé une seconde fois est la confirmation : sans lui, ou s'il diffère, rien ne change.
#
# 1. Si elle est « Latest », la version publiée précédente le redevient : le site et la mise à
#    jour automatique (`releases/latest/download/latest.json`, updates.rs) la suivent. Une app
#    déjà passée à la version retirée y reste, sans rien voir : la mise à jour ne fait que monter.
#    Le latest.json qui redevient public est d'abord revérifié (verifier-latest-json.sh) : s'il
#    est faux, le retrait est refusé, avant tout changement. La version retirée devient une
#    pré-version, titrée « (retirée) » : elle ne peut plus redevenir « Latest » par erreur.
#    Le site (alpaga-website, versions.yml) est relancé, au lieu d'attendre son passage du quart
#    d'heure. Il faut pour cela le droit de lancer ses workflows, que le jeton d'un lancement n'a
#    pas ; sinon, le site suit dans les 15 minutes. Enfin, l'adresse que lisent les apps est
#    téléchargée : elle doit donner la version précédente. Rien n'est supprimé jusque-là.
# 2. Le latest.json, les quatre archives de mise à jour et leurs signatures sont copiés, pour
#    pouvoir étudier la version, et comparés aux empreintes que donne GitHub.
# 3. Ils sont supprimés : une app qui a déjà lu l'ancien latest.json ne peut plus installer la
#    version. Refusé si l'adresse des apps donne encore cette version, ou si la copie est
#    incomplète ou fausse. Le DMG, le .deb, l'APK et la TUI restent : aucune mise à jour ne les prend.
#
# Arrêté en route, chaque temps se relance avec la même commande : il reprend ce qui manque.
# Pour revenir deux versions en arrière, retirer d'abord la précédente, puis celle-ci.
# Prérequis : gh, jq, curl, shasum. Essais : `outils/retirer-version.essai.sh`.
set -euo pipefail

DEPOT=SocialGouv-OpenSource/alpaga
SITE=SocialGouv-OpenSource/alpaga-website
# Secondes entre deux lectures de l'adresse publique (les essais n'attendent pas).
ATTENTE=${ATTENTE:-5}
# Ce que lit et installe la mise à jour automatique (assembler-latest-json.sh). Le latest.json
# d'abord, puis chaque archive avant sa signature.
A_SUPPRIMER='["latest.json",
  "Alpaga-macOS.app.tar.gz", "Alpaga-macOS.app.tar.gz.sig",
  "Alpaga-Windows-x64-setup.exe", "Alpaga-Windows-x64-setup.exe.sig",
  "Alpaga-Windows-x64.msi", "Alpaga-Windows-x64.msi.sig",
  "Alpaga-Linux-x64.AppImage", "Alpaga-Linux-x64.AppImage.sig"]'
ici=$(cd "$(dirname "$0")" && pwd)
usage="Usage : outils/retirer-version.sh vX.Y.Z [--retirer vX.Y.Z | --copier <dossier> | --supprimer vX.Y.Z <dossier>]"

numero() { # vX.Y.Z, avec ou sans v à la saisie
  local n="v${1#v}"
  [[ "$n" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "« $1 » n'est pas un numéro de version. $usage" >&2; return 2; }
  echo "$n"
}

[ $# -ge 1 ] || { echo "$usage" >&2; exit 2; }
tag=$(numero "$1") || exit 2
mode=essai copie=
case "$#:${2:-}" in
  1: | 2:--essai) ;;
  3:--retirer) mode=retirer ;;
  3:--copier) mode=copier copie=$3 ;;
  4:--supprimer) mode=supprimer copie=$4 ;;
  2:--retirer | 2:--supprimer | 3:--supprimer) echo "Il faut taper le numéro de $tag une seconde fois. $usage" >&2; exit 2 ;;
  *) echo "$usage" >&2; exit 2 ;;
esac
if [ "$mode" = retirer ] || [ "$mode" = supprimer ]; then
  confirmation=$(numero "$3") || exit 2
  if [ "$confirmation" != "$tag" ]; then
    echo "Les deux numéros diffèrent ($tag, puis $confirmation) : rien n'est changé." >&2
    exit 2
  fi
fi

# Tout ce qui change quelque chose passe par ici.
faire() {
  if [ "$mode" = essai ]; then echo "  [essai] $*"; else echo "  + $*"; "$@"; fi
}

lire_infos() { gh release view "$tag" -R "$DEPOT" --json isDraft,isPrerelease,name,assets; }

# Ce qui reste à supprimer, dans l'ordre : nom, taille en octets, empreinte.
a_supprimer() {
  jq -r --argjson noms "$A_SUPPRIMER" \
    '.assets as $a | $noms[] | . as $n | $a[] | select(.name == $n) | [.name, .size, (.digest // "inconnue")] | @tsv' <<<"$infos"
}

# Ce que lisent les apps, à leur adresse. GitHub met parfois quelques secondes à suivre.
adresse_donne() { # adresse_donne <vX.Y.Z>
  local _
  for _ in $(seq 1 24); do
    lue=$(curl --proto '=https' -fsSL --max-time 20 "https://github.com/$DEPOT/releases/latest/download/latest.json" 2>/dev/null | jq -r .version 2>/dev/null || true)
    [ "v$lue" != "$1" ] || return 0
    sleep "$ATTENTE"
  done
  return 1
}

# La copie a chaque fichier à supprimer, avec l'empreinte que GitHub donne de l'original.
copie_fidele() {
  local nom taille empreinte faux=0
  while IFS=$'\t' read -r nom taille empreinte; do
    [ -n "$nom" ] || continue
    if [ ! -f "$copie/$nom" ]; then
      echo "  $nom manque dans la copie." >&2; faux=1
    elif [ "sha256:$(shasum -a 256 < "$copie/$nom" | cut -d' ' -f1)" != "$empreinte" ]; then
      echo "  $nom : la copie n'a pas l'empreinte de l'original ($empreinte)." >&2; faux=1
    fi
  done <<<"$(a_supprimer)"
  return "$faux"
}

infos=$(lire_infos) || { echo "Version $tag introuvable dans $DEPOT." >&2; exit 1; }
if [ "$(jq -r .isDraft <<<"$infos")" = true ]; then
  echo "$tag est un brouillon : rien à retirer (le supprimer suffit)." >&2
  exit 1
fi

if [ "$mode" = copier ]; then
  echo "COPIE des fichiers de mise à jour de $tag dans $copie. Rien n'est changé dans la version."
  mkdir -p "$copie"
  motifs=()
  while IFS=$'\t' read -r nom taille empreinte; do
    [ -z "$nom" ] || motifs+=(-p "$nom")
  done <<<"$(a_supprimer)"
  if [ ${#motifs[@]} -eq 0 ]; then
    echo "  Plus rien à copier : ces fichiers sont déjà supprimés."
  else
    gh release download "$tag" -R "$DEPOT" -D "$copie" --clobber "${motifs[@]}"
    copie_fidele || { echo "La copie est incomplète ou fausse." >&2; exit 1; }
  fi
  # Au format de `shasum -c`.
  a_supprimer | awk -F'\t' '{ sub(/^sha256:/, "", $3); print $3 "  " $1 }' > "$copie/EMPREINTES-sha256.txt"
  sed 's/^/  /' "$copie/EMPREINTES-sha256.txt"
  exit 0
fi

latest=$(gh api "repos/$DEPOT/releases/latest" --jq .tag_name)

if [ "$mode" = supprimer ]; then
  echo "SUPPRESSION des fichiers de mise à jour de $tag."
  if [ "$latest" = "$tag" ] || [ "$(jq -r .isPrerelease <<<"$infos")" != true ]; then
    echo "$tag n'est pas encore retirée (--retirer) : rien n'est supprimé." >&2
    exit 1
  fi
  if ! adresse_donne "$latest"; then
    echo "L'adresse que lisent les apps donne « ${lue:-rien} », et non ${latest#v} : rien n'est supprimé." >&2
    exit 1
  fi
  echo "  Les apps lisent la $lue."
  copie_fidele || { echo "La copie dans $copie est incomplète ou fausse : rien n'est supprimé." >&2; exit 1; }
  while IFS=$'\t' read -r nom taille empreinte; do
    [ -z "$nom" ] || faire gh release delete-asset "$tag" "$nom" -R "$DEPOT" --yes </dev/null
  done <<<"$(a_supprimer)"
  infos=$(lire_infos)
  if [ -n "$(a_supprimer)" ]; then
    echo "Il reste des fichiers de mise à jour dans $tag :" >&2
    a_supprimer >&2
    exit 1
  fi
  echo "$tag n'a plus aucun fichier de mise à jour. Il lui reste :"
  jq -r '.assets[] | "  \(.name)"' <<<"$infos"
  exit 0
fi

if [ "$mode" = essai ]; then echo "ESSAI : rien ne sera changé."; else echo "RETRAIT de $tag."; fi
attendue=$latest

echo
echo "1. « Latest », que suivent la mise à jour automatique et le site"
if [ "$latest" = "$tag" ]; then
  # Ni brouillon ni pré-version, donc ni version déjà retirée.
  precedente=$(GH_REPO=$DEPOT "$ici/version-precedente.sh" "$tag") ||
    { echo "Rien ne peut redevenir « Latest » : retrait refusé, rien n'est changé." >&2; exit 1; }
  attendue=$precedente
  echo "  $tag → $precedente"

  # Le latest.json qui redevient public. Les archives, 200 Mo, ne sont pas téléchargées : il
  # suffit qu'elles soient jointes à la version. Un fichier non vide les remplace pour le contrôle.
  travail=$(mktemp -d)
  trap 'rm -rf "$travail"' EXIT
  fichiers=$(gh release view "$precedente" -R "$DEPOT" --json assets --jq '.assets[] | select(.size > 0) | .name')
  while IFS= read -r f; do
    case "$f" in "" | latest.json | *.sig) ;; *) echo présent > "$travail/$f" ;; esac
  done <<<"$fichiers"
  gh release download "$precedente" -R "$DEPOT" -D "$travail" -p latest.json -p '*.sig' ||
    { echo "$precedente n'a pas de latest.json : retrait refusé, rien n'est changé." >&2; exit 1; }
  if ! "$ici/verifier-latest-json.sh" --sans-archives "$precedente" "https://github.com/$DEPOT/releases/download/$precedente" "$travail"; then
    echo "Le latest.json de $precedente est faux : retrait refusé, rien n'est changé." >&2
    exit 1
  fi
  echo "  Contenu du latest.json que liront les apps :"
  jq -r '"    version \(.version), du \(.pub_date)", (.platforms | to_entries[] | "    \(.key) : \(.value.url)")' "$travail/latest.json"

  # versions.yml du site refuse une version à laquelle il manque un de ces fichiers.
  for f in Alpaga-macOS.dmg Alpaga-Windows-x64-setup.exe Alpaga-Linux-x64.AppImage Alpaga-Linux-x64.deb Alpaga-Android.apk; do
    [ -e "$travail/$f" ] || echo "  ATTENTION : $f manque dans $precedente. Le site ne reviendra pas en arrière : il faudra le corriger à la main."
  done
  faire gh release edit "$precedente" -R "$DEPOT" --latest
else
  echo "  Reste sur $latest."
fi

echo
echo "2. $tag, retirée : pré-version"
nom=$(jq -r .name <<<"$infos")
case "$nom" in *"(retirée)"*) ;; *) nom="$nom (retirée)" ;; esac
faire gh release edit "$tag" -R "$DEPOT" --prerelease --latest=false --title "$nom"

echo
echo "3. Le site"
if ! faire gh workflow run versions.yml -R "$SITE"; then
  echo "  Le site n'a pas pu être relancé : il suivra dans les 15 minutes."
fi

echo
if [ "$mode" = essai ]; then
  echo "4. Les apps doivent alors lire la ${attendue#v}, par un téléchargement. Sinon, rien n'est supprimé."
  echo
  echo "5. Copiés, puis supprimés de $tag"
  liste=$(a_supprimer)
  if [ -n "$liste" ]; then
    awk -F'\t' '{ printf "  [essai] %s (%.1f Mo, %s)\n", $1, $2 / 1000000, $3 }' <<<"$liste"
  else
    echo "  Rien : ces fichiers sont déjà supprimés."
  fi
  echo "  Restent dans la version :"
  jq -r --argjson noms "$A_SUPPRIMER" '.assets[].name | select(. as $n | $noms | index($n) | not) | "    \(.)"' <<<"$infos"
  echo
  echo "ESSAI terminé : rien n'a été changé. Pour retirer vraiment $tag, lancer le workflow"
  echo "« Retirer une version » en tapant son numéro deux fois."
  exit 0
fi

echo "Vérification de ce que lisent les apps"
if ! adresse_donne "$attendue"; then
  echo "$tag est retirée, mais l'adresse publique donne encore « ${lue:-rien} », et non ${attendue#v} : à regarder tout de suite. Rien n'est supprimé." >&2
  exit 1
fi
echo "$tag est retirée : la mise à jour automatique propose maintenant la $lue."
echo "Ses fichiers de mise à jour sont encore en ligne : restent --copier, puis --supprimer."
