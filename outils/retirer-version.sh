#!/bin/bash
# Retire une version publiée en une commande (#818), avec le `gh` d'un mainteneur :
#
#   outils/retirer-version.sh v0.4.13 [--essai]
#
# - Si elle est « Latest », la version publiée précédente le redevient : le site et la mise à
#   jour automatique (`releases/latest/download/latest.json`, updates.rs) la suivent. Une app
#   déjà passée à la version retirée y reste : la mise à jour ne fait que monter.
# - La version retirée devient une pré-version, titrée « (retirée) », sans son latest.json : elle
#   ne peut plus redevenir « Latest » par erreur ni être proposée. Ses installateurs restent, pour
#   l'examiner.
# - Le site (alpaga-website, versions.yml) est relancé tout de suite, au lieu d'attendre son
#   passage du quart d'heure. Il faut pour cela le droit de lancer ses workflows ; sinon, le site
#   suit dans les 15 minutes.
# --essai : montre ce qui serait fait, sans rien changer.
set -euo pipefail

DEPOT=SocialGouv-OpenSource/alpaga
SITE=SocialGouv-OpenSource/alpaga-website
tag=${1:?usage : outils/retirer-version.sh vX.Y.Z [--essai]}
[[ "$tag" == v* ]] || tag="v$tag"
essai=0
[ "${2:-}" = --essai ] && essai=1

faire() {
  echo "+ $*"
  if [ "$essai" = 0 ]; then "$@"; fi
}

infos=$(gh release view "$tag" -R "$DEPOT" --json isDraft,isPrerelease,name,assets) ||
  { echo "Version $tag introuvable dans $DEPOT." >&2; exit 1; }
if [ "$(jq -r .isDraft <<<"$infos")" = true ]; then
  echo "$tag est un brouillon : rien à retirer (le supprimer suffit)." >&2
  exit 1
fi
latest=$(gh api "repos/$DEPOT/releases/latest" --jq .tag_name)

# La version publiée précédente : la plus récente, ni brouillon ni pré-version ni déjà retirée,
# hors celle-ci.
precedente=$(gh release list -R "$DEPOT" --exclude-drafts --exclude-pre-releases -L 50 --json tagName,name,publishedAt |
  jq -r --arg t "$tag" '[.[] | select(.tagName != $t and (.name | contains("(retirée)") | not))] | sort_by(.publishedAt) | last | .tagName // empty')

if [ "$latest" = "$tag" ]; then
  [ -n "$precedente" ] || { echo "Aucune version publiée avant $tag : rien ne peut redevenir « Latest »." >&2; exit 1; }
  if ! gh release view "$precedente" -R "$DEPOT" --json assets --jq '.assets[].name' | grep -qx latest.json; then
    echo "Attention : $precedente n'a pas de latest.json ; la mise à jour automatique ne proposera rien."
  fi
  echo "« Latest » : $tag → $precedente"
  faire gh release edit "$precedente" -R "$DEPOT" --latest
else
  echo "« Latest » reste sur $latest."
fi

nom=$(jq -r .name <<<"$infos")
case "$nom" in *"(retirée)"*) ;; *) nom="$nom (retirée)" ;; esac
faire gh release edit "$tag" -R "$DEPOT" --prerelease --latest=false --title "$nom"
if jq -e '.assets[] | select(.name == "latest.json")' <<<"$infos" >/dev/null; then
  faire gh release delete-asset "$tag" latest.json -R "$DEPOT" --yes
fi

if [ "$essai" = 0 ]; then
  maintenant=$(gh api "repos/$DEPOT/releases/latest" --jq .tag_name)
  echo "Version « Latest » maintenant : $maintenant"
fi
if ! faire gh workflow run versions.yml -R "$SITE"; then
  echo "Le site n'a pas pu être relancé : il suivra dans les 15 minutes."
fi
echo "$tag est retirée."
