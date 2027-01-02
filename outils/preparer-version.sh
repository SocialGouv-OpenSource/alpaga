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
# - les lignes de docs/ajouts/ rangées dans le guide et la recette (outils/ranger-ajouts.mjs, #1933) ;
# - la branche version-X.Y.Z poussée, et la PR ouverte. La fusionner, c'est publier : la décision
#   reste à ALPAGA.
# Une PR ouverte par le jeton d'un workflow ne lancerait pas les vérifications : d'où ce script.
# --essai : montre la différence et le CHANGELOG, sans rien pousser ni ouvrir.
set -euo pipefail

DEPOT=SocialGouv-OpenSource/alpaga
saut=correctif
essai=0
for a in "$@"; do
  case "$a" in
    correctif | mineure | majeure) saut=$a ;;
    --essai) essai=1 ;;
    *) echo "usage : outils/preparer-version.sh [correctif|mineure|majeure] [--essai]" >&2; exit 2 ;;
  esac
done

racine=$(git rev-parse --show-toplevel)
git -C "$racine" fetch -q origin main --tags
dernier=$(git -C "$racine" tag -l 'v*' --sort=-v:refname | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sed -n 1p)
ancienne=$(git -C "$racine" show origin/main:src-tauri/tauri.conf.json | jq -er .version)
build0=$(git -C "$racine" show origin/main:src-tauri/tauri.ios.conf.json | jq -er .bundle.iOS.bundleVersion)
IFS=. read -r ma mi co <<<"$ancienne"
case "$saut" in
  correctif) co=$((co + 1)) ;;
  mineure) mi=$((mi + 1)); co=0 ;;
  majeure) ma=$((ma + 1)); mi=0; co=0 ;;
esac
nouvelle="$ma.$mi.$co"
build1=$((build0 + 1))
[ "v$ancienne" = "$dernier" ] || echo "Attention : main est en $ancienne, le dernier tag est $dernier."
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
# le dernier (#N) du titre du commit de fusion.
lignes=""
for pr in $(git log "$dernier..origin/main" --format=%s | grep -oE '\(#[0-9]+\)$' | tr -d '()#' | sort -n -u); do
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
SECTION="$section" perl -0pi -e 's/^## À venir\n\n/"## À venir\n\n$ENV{SECTION}\n"/me or die "pas de « ## À venir »\n"' CHANGELOG.md

# Les ajouts des PR au guide et à la recette. Un ajout mal écrit arrête tout ici, avant la PR.
node outils/ranger-ajouts.mjs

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
branche="version-$nouvelle"
git checkout -q -b "$branche"
git commit -qam "Version $nouvelle"
git push -q -u origin "$branche"
gh pr create -R "$DEPOT" --head "$branche" --title "Version $nouvelle" --body "## Ce qui change

Version $nouvelle. Build de l'iPhone : $build1. Préparée par \`outils/preparer-version.sh\` : les notes, dans \`CHANGELOG.md\`, viennent des lignes « Pour les agents » des PR fusionnées depuis $dernier ; leurs titres en gras restent à écrire. Le guide et la recette ont reçu les lignes de \`docs/ajouts/\`.

Une PR fusionnée après cette préparation garde ses lignes dans \`docs/ajouts/\` jusqu'à la version suivante, même si son code part dans celle-ci. Les voir : \`git fetch origin && git ls-tree --name-only origin/main docs/ajouts/\`, comparé aux fichiers que cette PR efface.

Fusionner cette PR publie la version (version.yml pose le tag, build.yml publie)."
