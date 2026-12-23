#!/bin/bash
# Retire une version publiée (#818), avec le `gh` d'un mainteneur. En deux temps :
#
#   outils/retirer-version.sh v0.4.13                      essai : montre tout, ne change rien
#   outils/retirer-version.sh v0.4.13 --retirer v0.4.13    retire vraiment
#
# Le numéro tapé une seconde fois est la confirmation : sans lui, ou s'il diffère, rien ne change.
#
# - Si elle est « Latest », la version publiée précédente le redevient : le site et la mise à
#   jour automatique (`releases/latest/download/latest.json`, updates.rs) la suivent. Une app
#   déjà passée à la version retirée y reste, sans rien voir : la mise à jour ne fait que monter.
#   Le latest.json qui redevient public est d'abord revérifié (verifier-latest-json.sh) : s'il
#   est faux, le retrait est refusé, avant tout changement.
# - La version retirée devient une pré-version, titrée « (retirée) », sans son latest.json : elle
#   ne peut plus redevenir « Latest » par erreur ni être proposée. Ses installateurs restent, pour
#   l'examiner.
# - Le site (alpaga-website, versions.yml) est relancé tout de suite, au lieu d'attendre son
#   passage du quart d'heure. Il faut pour cela le droit de lancer ses workflows ; sinon, le site
#   suit dans les 15 minutes.
# Arrêté en route, il se relance avec la même commande : il reprend ce qui manque.
# Pour revenir deux versions en arrière, retirer d'abord la précédente, puis celle-ci.
# Prérequis : gh, jq, curl. Essais : `outils/retirer-version.essai.sh`.
set -euo pipefail

DEPOT=SocialGouv-OpenSource/alpaga
SITE=SocialGouv-OpenSource/alpaga-website
# Secondes entre deux lectures de l'adresse publique (les essais n'attendent pas).
ATTENTE=${ATTENTE:-5}
ici=$(cd "$(dirname "$0")" && pwd)
usage="Usage : outils/retirer-version.sh vX.Y.Z [--retirer vX.Y.Z]"

numero() { # vX.Y.Z, avec ou sans v à la saisie
  local n="v${1#v}"
  [[ "$n" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "« $1 » n'est pas un numéro de version. $usage" >&2; return 2; }
  echo "$n"
}

[ $# -ge 1 ] || { echo "$usage" >&2; exit 2; }
tag=$(numero "$1") || exit 2
essai=1
case "$#:${2:-}" in
  1: | 2:--essai) ;;
  3:--retirer)
    confirmation=$(numero "$3") || exit 2
    if [ "$confirmation" != "$tag" ]; then
      echo "Les deux numéros diffèrent ($tag, puis $confirmation) : rien n'est changé." >&2
      exit 2
    fi
    essai=0
    ;;
  2:--retirer) echo "Pour retirer vraiment $tag, taper son numéro une seconde fois : outils/retirer-version.sh $tag --retirer $tag" >&2; exit 2 ;;
  *) echo "$usage" >&2; exit 2 ;;
esac

# Tout ce qui change quelque chose passe par ici.
faire() {
  if [ "$essai" = 1 ]; then echo "  [essai] $*"; else echo "  + $*"; "$@"; fi
}

if [ "$essai" = 1 ]; then echo "ESSAI : rien ne sera changé."; else echo "RETRAIT de $tag."; fi

infos=$(gh release view "$tag" -R "$DEPOT" --json isDraft,isPrerelease,name,assets) ||
  { echo "Version $tag introuvable dans $DEPOT." >&2; exit 1; }
if [ "$(jq -r .isDraft <<<"$infos")" = true ]; then
  echo "$tag est un brouillon : rien à retirer (le supprimer suffit)." >&2
  exit 1
fi
latest=$(gh api "repos/$DEPOT/releases/latest" --jq .tag_name)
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
  if ! "$ici/verifier-latest-json.sh" "$precedente" "https://github.com/$DEPOT/releases/download/$precedente" "$travail"; then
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
echo "2. $tag, retirée : pré-version, sans latest.json"
nom=$(jq -r .name <<<"$infos")
case "$nom" in *"(retirée)"*) ;; *) nom="$nom (retirée)" ;; esac
faire gh release edit "$tag" -R "$DEPOT" --prerelease --latest=false --title "$nom"
if jq -e '.assets[] | select(.name == "latest.json")' <<<"$infos" >/dev/null; then
  faire gh release delete-asset "$tag" latest.json -R "$DEPOT" --yes
else
  echo "  Pas de latest.json à enlever."
fi

echo
echo "3. Le site"
if ! faire gh workflow run versions.yml -R "$SITE"; then
  echo "  Le site n'a pas pu être relancé : il suivra dans les 15 minutes."
fi

echo
if [ "$essai" = 1 ]; then
  echo "ESSAI terminé : rien n'a été changé. Pour retirer vraiment $tag :"
  echo "  outils/retirer-version.sh $tag --retirer $tag"
  exit 0
fi

# Ce que lisent les apps, à leur adresse. GitHub met parfois quelques secondes à suivre.
echo "Vérification de ce que lisent les apps"
for _ in $(seq 1 24); do
  lue=$(curl -fsSL --max-time 20 "https://github.com/$DEPOT/releases/latest/download/latest.json" 2>/dev/null | jq -r .version 2>/dev/null || true)
  if [ "v$lue" = "$attendue" ]; then
    echo "$tag est retirée : la mise à jour automatique propose maintenant la $lue."
    exit 0
  fi
  sleep "$ATTENTE"
done
echo "$tag est retirée, mais l'adresse publique donne encore « ${lue:-rien} », et non ${attendue#v} : à regarder tout de suite." >&2
exit 1
