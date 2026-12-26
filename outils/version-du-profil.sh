#!/usr/bin/env bash
# La version dont le moteur écrit le profil relu par la version candidate (bout-en-bout.yml, #910).
#
# Usage : outils/version-du-profil.sh [vX.Y.Z]
# Sans argument : sur un tag, la plus grande version avant lui ; sinon la dernière.
# Écrit « ref=vX.Y.Z » et « commit=<sha> » sur la sortie standard. La version précédente est une
# version publiée : un tag vX.Y.Z, dont le commit est sur main. Tout le reste est refusé.
# Prérequis : un dépôt dont « origin » est GitHub, gh (GH_TOKEN), GITHUB_REPOSITORY, et pour un tag
# GITHUB_REF_TYPE et GITHUB_REF_NAME.
set -euo pipefail

erreur() { echo "::error::$*" >&2; exit 1; }
numero='^v[0-9]+\.[0-9]+\.[0-9]+$'

ref=${1:-}
if [ -z "$ref" ]; then
  # Des numéros X.Y.Z seulement, par ordre de numéro.
  versions=$(git ls-remote --tags --refs origin 'refs/tags/v[0-9]*' | sed 's#.*refs/tags/##' | grep -E "$numero" | sort -V)
  if [ "${GITHUB_REF_TYPE:-}" = tag ]; then
    # La plus grande version avant lui, même s'il en existe de plus récentes. Le job d'un ancien
    # tag, relancé, ne lit pas un profil écrit par une version sortie après lui.
    ref=$(printf '%s\n%s\n' "$versions" "$GITHUB_REF_NAME" | sort -uV |
      awk -v courant="$GITHUB_REF_NAME" '$0 == courant { print avant; exit } { avant = $0 }')
  else
    ref=$(printf '%s\n' "$versions" | tail -n 1)
  fi
  [ -n "$ref" ] || erreur "Aucune version précédente trouvée."
fi
[[ "$ref" =~ $numero ]] || erreur "« $ref » n'est pas une version : il faut un tag vX.Y.Z."

# Le commit du tag, et non d'une branche du même nom. La ligne « ^{} », si elle existe, est celle
# du commit d'un tag annoté.
commit=$(git ls-remote origin "refs/tags/$ref" "refs/tags/$ref^{}" | awk '{ sha = $1 } END { print sha }')
[ -n "$commit" ] || erreur "Le tag $ref n'existe pas."

etat=
for essai in 1 2 3; do
  etat=$(gh api "repos/$GITHUB_REPOSITORY/compare/$commit...main?per_page=1" --jq .status) && break
  etat=
  [ "$essai" = 3 ] || sleep "${PAUSE:-10}"
done
case "$etat" in
  ahead | identical) ;;
  "") erreur "GitHub ne dit pas si le commit de $ref est sur main." ;;
  *) erreur "Le commit de $ref n'est pas sur main : ce n'est pas une version publiée." ;;
esac
echo "ref=$ref"
echo "commit=$commit"
