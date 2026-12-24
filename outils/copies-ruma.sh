#!/bin/bash
# Les copies de ruma (`src-tauri/ruma-*`) sont prises par git, à un commit fixe de ce dépôt
# (#1177) : cargo les garde ainsi en cache, au lieu de recompiler le SDK Matrix à chaque
# lancement. Ce script vérifie que le code compilé est bien celui des dossiers relus ici :
# - l'app et la TUI citent le même commit, en entier, pour les trois copies ;
# - leurs deux Cargo.lock aussi ;
# - à ce commit, les trois dossiers sont identiques, fichier par fichier, à ceux d'ici, sauf leur
#   COPIE.md, une notice que rien ne compile.
# GitHub sert aussi, à l'adresse du dépôt, les commits de ses forks : c'est le contenu qui compte.
# Pour changer une copie : src-tauri/ruma-common/COPIE.md, « Changer une copie ».
# Usage : outils/copies-ruma.sh. Essais : outils/copies-ruma.essai.sh.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
depot=https://github.com/SocialGouv-OpenSource/alpaga
copies="ruma-common ruma-events ruma-html"
erreur() { echo "${GITHUB_ACTIONS:+::error::}Copies de ruma : $*" >&2; exit 1; }

commit=""
for fichier in src-tauri/Cargo.toml tui/Cargo.toml; do
  for copie in $copies; do
    ligne=$(grep -E "^$copie = " "$fichier" || true)
    [[ "$ligne" =~ ^$copie\ =\ \{\ git\ =\ \"$depot\",\ rev\ =\ \"([0-9a-f]{40})\"\ \}$ ]] ||
      erreur "$fichier ne prend pas $copie à un commit entier de $depot : « ${ligne:-absent} »."
    [ "${commit:=${BASH_REMATCH[1]}}" = "${BASH_REMATCH[1]}" ] ||
      erreur "$fichier prend $copie à un autre commit (${BASH_REMATCH[1]:0:8}) que les autres copies (${commit:0:8})."
  done
done

for fichier in src-tauri/Cargo.lock tui/Cargo.lock; do
  for copie in $copies; do
    source=$(tr -d '\r' < "$fichier" | grep -A2 -E "^name = \"$copie\"$" | sed -n 's/^source = "\(.*\)"$/\1/p')
    [ "$source" = "git+$depot?rev=$commit#$commit" ] ||
      erreur "$fichier prend $copie ailleurs : « ${source:-dossier} ». Lancer « cargo metadata » dans src-tauri, puis dans tui."
  done
done

# « --depth » seulement dans la copie partielle de la CI : ailleurs, il couperait l'historique du
# dépôt, et celui de toutes ses worktrees.
profondeur=()
[ "$(git rev-parse --is-shallow-repository)" = false ] || profondeur=(--depth 1)
git cat-file -e "$commit^{commit}" 2>/dev/null ||
  git fetch -q ${profondeur[@]+"${profondeur[@]}"} "$depot" "$commit" ||
  erreur "commit $commit introuvable dans $depot."
for copie in $copies; do
  dossier=src-tauri/$copie
  git cat-file -e "$commit:$dossier" 2>/dev/null || erreur "$dossier n'existe pas au commit ${commit:0:8}."
  code=("$dossier" ":(exclude)$dossier/COPIE.md")
  if ! git diff --quiet "$commit" -- "${code[@]}" || [ -n "$(git ls-files --others --exclude-standard -- "${code[@]}")" ]; then
    git diff --stat "$commit" -- "${code[@]}" >&2
    erreur "$dossier diffère de ce que cargo compile (commit ${commit:0:8}). Voir « Changer une copie » dans src-tauri/ruma-common/COPIE.md."
  fi
done
echo "Copies de ruma : identiques au commit ${commit:0:8}, pris par l'app et la TUI."
