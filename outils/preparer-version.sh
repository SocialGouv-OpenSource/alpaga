#!/bin/bash
# Prépare la PR de version (#819), avec le `gh` d'un mainteneur :
#
#   outils/preparer-version.sh [correctif|mineure|majeure] [--essai]
#
# Depuis origin/main, dans un dossier de travail à part (la copie en cours n'est pas touchée) :
# - le numéro suivant (correctif par défaut) dans les huit fichiers de version, et le build de
#   l'iPhone + 1 ;
# - la section du CHANGELOG, sous « À venir » : une ligne par PR fusionnée depuis le dernier tag
#   dont la description a une ligne « Pour les agents : … » (sauf « rien … ») ; le titre en gras
#   de chaque ligne reste à écrire ;
# - la branche version-X.Y.Z poussée, et la PR ouverte. La fusionner, c'est publier : la décision
#   reste à ALPAGA.
# Une PR ouverte par le jeton d'un workflow ne lancerait pas les vérifications : d'où ce script.
# --essai : montre la différence et le CHANGELOG, sans rien pousser ni ouvrir.
#
# Deux autres façons de finir (#860, voie courte des versions) :
# --tag : au lieu d'une PR, le commit de version (main + numéros + CHANGELOG), créé et signé
#   par l'API de GitHub, est posé seul sous le tag vX.Y.Z, hors de toute branche, et build.yml
#   est lancé sur ce tag. La version part sans attendre la file de fusion. Seulement depuis
#   publier.yml (refusé ailleurs, sauf avec --essai). Avec --a-blanc en plus, le commit de
#   version est créé et sa signature vérifiée, mais aucun tag n'est posé et rien n'est publié :
#   l'essai de la voie complète, sans ses effets (le commit, que rien ne désigne, disparaît).
# --rattraper : la PR qui remet main au numéro du dernier tag, avec sa section du CHANGELOG,
#   quand ce tag a été posé par --tag. Elle ne publie rien (version.yml voit le tag déjà posé)
#   et traverse la file en quelques minutes (outils/version-seule.sh).
# Le numéro suivant part du plus grand du dernier tag et de main.
set -euo pipefail

DEPOT=SocialGouv-OpenSource/alpaga
saut=correctif
essai=0
a_blanc=0
fin=pr
for a in "$@"; do
  case "$a" in
    correctif | mineure | majeure) saut=$a ;;
    --essai) essai=1 ;;
    --tag) fin=tag ;;
    --a-blanc) a_blanc=1 ;;
    --rattraper) fin=rattraper ;;
    *) echo "usage : outils/preparer-version.sh [correctif|mineure|majeure] [--tag [--a-blanc]|--rattraper] [--essai]" >&2; exit 2 ;;
  esac
done
if [ "$a_blanc" = 1 ] && [ "$fin" != tag ]; then
  echo "--a-blanc ne va qu'avec --tag." >&2
  exit 2
fi

# --tag publie : seulement depuis publier.yml, qui a vérifié main et les chemins sensibles.
if [ "$fin" = tag ] && [ "$essai" = 0 ] && [ "${GITHUB_ACTIONS:-}" != true ]; then
  echo "--tag ne se lance que depuis publier.yml (Actions → Publier) ; ici, --tag --essai pour voir." >&2
  exit 1
fi

racine=$(git rev-parse --show-toplevel)
git -C "$racine" fetch -q origin main --tags
dernier=$(git -C "$racine" tag -l 'v*' --sort=-v:refname | head -1)
# Dans la CI, le commit publié doit être celui que publier.yml a vérifié ($GITHUB_SHA) : si une
# PR a été fusionnée entre-temps, main a bougé, et rien n'est publié.
if [ "$fin" = tag ] && [ "${GITHUB_ACTIONS:-}" = true ] && [ "$(git -C "$racine" rev-parse origin/main)" != "${GITHUB_SHA:-}" ]; then
  echo "main a bougé depuis le lancement ($GITHUB_SHA → $(git -C "$racine" rev-parse origin/main)) : relancer publier.yml, qui vérifiera le nouveau commit." >&2
  exit 1
fi
# Les numéros de main, que les fichiers portent et qui seront remplacés.
ancienne=$(git -C "$racine" show origin/main:src-tauri/tauri.conf.json | jq -er .version)
build0=$(git -C "$racine" show origin/main:src-tauri/tauri.ios.conf.json | jq -er .bundle.iOS.bundleVersion)
# Ceux du dernier tag : avec --tag, main peut être en retard sur lui.
tag_version=${dernier#v}
tag_build=$(git -C "$racine" show "$dernier:src-tauri/tauri.ios.conf.json" | jq -er .bundle.iOS.bundleVersion)
plus_grand() { printf '%s\n%s\n' "$1" "$2" | sort -V | tail -1; }

if [ "$fin" = rattraper ]; then
  [ "$(plus_grand "$ancienne" "$tag_version")" = "$tag_version" ] && [ "$ancienne" != "$tag_version" ] ||
    { echo "main ($ancienne) n'est pas en retard sur $dernier : rien à rattraper." >&2; exit 1; }
  nouvelle=$tag_version
  build1=$tag_build
else
  IFS=. read -r ma mi co <<<"$(plus_grand "$ancienne" "$tag_version")"
  case "$saut" in
    correctif) co=$((co + 1)) ;;
    mineure) mi=$((mi + 1)); co=0 ;;
    majeure) ma=$((ma + 1)); mi=0; co=0 ;;
  esac
  nouvelle="$ma.$mi.$co"
  build1=$(( $(plus_grand "$build0" "$tag_build") + 1 ))
  [ "v$ancienne" = "$dernier" ] || echo "Attention : main est en $ancienne, le dernier tag est $dernier."
fi
echo "Version $ancienne → $nouvelle ; build de l'iPhone $build0 → $build1 ; notes depuis $dernier."

travail=$(mktemp -d)
trap 'git -C "$racine" worktree remove --force "$travail" >/dev/null 2>&1 || true' EXIT
git -C "$racine" worktree add -q --detach "$travail" origin/main
cd "$travail"

# Le numéro à ses seules places, sans toucher la mise en forme des fichiers.
remplacer() { # remplacer <fichier> <expression perl>
  perl -0pi -e "$2" "$1"
}
v0=${ancienne//./\\.}
remplacer package.json "s/^(  \"version\": \")$v0\"/\${1}$nouvelle\"/m"
# La racine du verrou npm et son paquet \"\" : les deux premières occurrences seulement.
remplacer package-lock.json "my \$n = 0; s/^(  (?:    )?\"version\": \")$v0\"/\$n++ < 2 ? \"\${1}$nouvelle\\\"\" : \$&/gme"
remplacer src-tauri/tauri.conf.json "s/^(  \"version\": \")$v0\"/\${1}$nouvelle\"/m"
remplacer src-tauri/Cargo.toml "s/^(name = \"alpaga\"\nversion = \")$v0\"/\${1}$nouvelle\"/m"
remplacer src-tauri/Cargo.lock "s/^(name = \"alpaga\"\nversion = \")$v0\"/\${1}$nouvelle\"/m"
remplacer src-tauri/tauri.ios.conf.json "s/(\"bundleVersion\": \")$build0\"/\${1}$build1\"/"
remplacer src-tauri/gen/apple/alpaga_iOS/Info.plist \
  "s#(<key>CFBundleShortVersionString</key>\n\t<string>)$v0(</string>)#\${1}$nouvelle\${2}#; s#(<key>CFBundleVersion</key>\n\t<string>)$build0(</string>)#\${1}$build1\${2}#"

# Chaque fichier doit avoir changé ; le contrôle de la file (outils/version-seule.sh) confirme.
for f in package.json package-lock.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock \
  src-tauri/tauri.ios.conf.json src-tauri/gen/apple/alpaga_iOS/Info.plist; do
  git diff --quiet -- "$f" && { echo "ÉCHEC : $f n'a pas changé." >&2; exit 1; }
done
[ "$(jq -r '.version, .packages[""].version' package-lock.json | sort -u)" = "$nouvelle" ] ||
  { echo "ÉCHEC : package-lock.json mal changé." >&2; exit 1; }

# Les lignes « Pour les agents » des PR fusionnées depuis le dernier tag : le numéro de PR est
# le dernier (#N) du titre du commit de fusion. Un tag posé par --tag n'est pas sur main :
# « dernier..origin/main » donne bien les commits de main venus depuis.
lignes=""
[ "$fin" = rattraper ] && pr_depuis="" || pr_depuis=$(git log "$dernier..origin/main" --format=%s | grep -oE '\(#[0-9]+\)$' | tr -d '()#' | sort -n -u || true)
for pr in $pr_depuis; do
  phrase=$(gh pr view "$pr" -R "$DEPOT" --json body --jq .body |
    grep -m1 -E '^[-*[:space:]]*Pour les agents ?:' | sed -E 's/^[-*[:space:]]*Pour les agents ?: *//' || true)
  [ -n "$phrase" ] || continue
  case "$(tr '[:upper:]' '[:lower:]' <<<"$phrase")" in rien*) continue ;; esac
  # Une majuscule en tête de ligne.
  phrase="$(printf '%s' "${phrase:0:1}" | tr '[:lower:]' '[:upper:]')${phrase:1}"
  lignes+="- $phrase <!-- #$pr -->"$'\n'
done
[ -n "$lignes" ] || lignes="- (aucune ligne « Pour les agents » dans les PR depuis $dernier)"$'\n'

mois=(janvier février mars avril mai juin juillet août septembre octobre novembre décembre)
date_fr="$(date +%-d) ${mois[$(($(date +%-m) - 1))]} $(date +%Y)"
section="## $nouvelle — $date_fr"$'\n\n'"$lignes"
# --rattraper : la section telle qu'elle est partie avec le tag.
if [ "$fin" = rattraper ]; then
  section=$(git show "$dernier:CHANGELOG.md" | awk -v t="## $nouvelle " 'index($0, t) == 1 {dedans = 1} dedans && /^## / && index($0, t) != 1 {exit} dedans {print}')
  [ -n "$section" ] || { echo "Pas de section $nouvelle dans le CHANGELOG de $dernier." >&2; exit 1; }
  section+=$'\n'
fi
SECTION="$section" perl -0pi -e 's/^## À venir\n\n/"## À venir\n\n$ENV{SECTION}\n"/me or die "pas de « ## À venir »\n"' CHANGELOG.md

git --no-pager diff --stat
echo
echo "$section"
controle=${VERSION_SEULE:-outils/version-seule.sh}
if [ -x "$controle" ]; then
  git -c user.name=essai -c user.email=essai@example.org commit -qam "essai"
  "$controle" HEAD~1 HEAD || { echo "ÉCHEC : la file ne la verrait pas comme une PR de version." >&2; exit 1; }
  git reset -q --soft HEAD~1
fi

if [ "$essai" = 1 ]; then
  echo "Essai : rien n'est poussé."
  exit 0
fi
if [ "$fin" = tag ]; then
  tag="v$nouvelle"
  # Le commit de version est créé par l'API de GitHub, qui le signe (« Verified ») : c'est lui
  # que build.yml construit, signe avec la clé de mise à jour et envoie aux agents. Ses fichiers,
  # un par un (blobs), sur l'arbre de main ; puis le commit, enfant de main ; puis le tag.
  base=$(git rev-parse origin/main)
  entrees="[]"
  while IFS= read -r f; do
    sha=$(base64 < "$f" | tr -d '\n' | jq -Rs '{content: ., encoding: "base64"}' |
      gh api -X POST "repos/$DEPOT/git/blobs" --input - -q .sha)
    mode=$(git ls-tree origin/main -- "$f" | awk '{print $1}')
    entrees=$(jq -c --arg p "$f" --arg m "${mode:-100644}" --arg s "$sha" '. + [{path: $p, mode: $m, type: "blob", sha: $s}]' <<<"$entrees")
  done < <(git diff --name-only origin/main)
  arbre=$(jq -n --arg b "$(git rev-parse 'origin/main^{tree}')" --argjson e "$entrees" '{base_tree: $b, tree: $e}' |
    gh api -X POST "repos/$DEPOT/git/trees" --input - -q .sha)
  commit=$(jq -n --arg m "Version $nouvelle" --arg t "$arbre" --arg p "$base" '{message: $m, tree: $t, parents: [$p]}' |
    gh api -X POST "repos/$DEPOT/git/commits" --input - -q .sha)
  signe=$(gh api "repos/$DEPOT/git/commits/$commit" -q .verification.verified)
  if [ "$signe" != true ]; then
    echo "Le commit de version $commit n'est pas signé par GitHub (verified=$signe) : aucun tag posé." >&2
    exit 1
  fi
  echo "Commit de version $commit, signé par GitHub."
  if [ "$a_blanc" = 1 ]; then
    echo "À blanc : le tag $tag n'est pas posé, build.yml n'est pas lancé, rien n'est publié."
    exit 0
  fi
  gh api -X POST "repos/$DEPOT/git/refs" -f "ref=refs/tags/$tag" -f "sha=$commit" -q .ref
  echo "Tag $tag posé sur $commit (main $base + numéros), hors de toute branche."
  gh workflow run build.yml -R "$DEPOT" --ref "$tag" -f plateforme=toutes
  echo "build.yml lancé sur $tag. Ensuite : outils/preparer-version.sh --rattraper, pour remettre main au numéro."
  exit 0
fi
branche="version-$nouvelle"
[ "$fin" = rattraper ] && branche="version-$nouvelle-main"
git checkout -q -b "$branche"
git commit -qam "Version $nouvelle"
git push -q -u origin "$branche"
if [ "$fin" = rattraper ]; then
  gh pr create -R "$DEPOT" --head "$branche" --title "Version $nouvelle dans main" --body "## Ce qui change

main reprend le numéro de $dernier, publié par \`outils/preparer-version.sh --tag\` (build de l'iPhone : $build1), et sa section du CHANGELOG. Cette PR ne publie rien : version.yml voit le tag déjà posé."
  exit 0
fi
gh pr create -R "$DEPOT" --head "$branche" --title "Version $nouvelle" --body "## Ce qui change

Version $nouvelle. Build de l'iPhone : $build1. Préparée par \`outils/preparer-version.sh\` : les notes, dans \`CHANGELOG.md\`, viennent des lignes « Pour les agents » des PR fusionnées depuis $dernier ; leurs titres en gras restent à écrire.

Fusionner cette PR publie la version (version.yml pose le tag, build.yml publie)."
