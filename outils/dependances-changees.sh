#!/usr/bin/env bash
# dependances-changees.sh AVANT APRES
# dependances-changees.sh --main FICHIER.yml : sur main, le cache de ce workflow est-il à refaire ?
# Oui si les dépendances ont changé et qu'aucun lancement, depuis, ne l'a refait ni n'est en train de
# le refaire : plusieurs envois rapprochés ne le refont qu'une fois. Un renouvellement raté ou annulé
# est repris à l'envoi suivant. Prérequis : gh, GITHUB_RUN_NUMBER (ce lancement, qui ne regarde que
# les précédents : deux lancements ne s'attendent jamais l'un l'autre), et AVANT_ENVOI, ce qu'était
# main avant l'envoi, si aucun lancement n'est trouvé.
#
# Réussit si les dépendances du moteur, ou la version de Rust, changent entre deux
# commits. Le numéro de version de l'app ne compte pas : swatinem/rust-cache l'ignore aussi, et une
# version ne doit rien reconstruire sur main. Dans le doute (commit illisible), il réussit : un
# build de trop vaut mieux qu'un cache périmé.
# Lu sur main par « Fichiers changés » (checks.yml) et « Dépendances changées » (build.yml), pour
# refaire les caches de Rust (#1223).
set -euo pipefail

# Ce qui décide des dépendances : les paquets venus d'ailleurs dans Cargo.lock, puis Cargo.toml
# sans la version de l'app, la version de Rust, et la configuration de cargo si elle existe.
empreinte() {
  git show "$1:src-tauri/Cargo.lock" | awk 'BEGIN { RS = ""; ORS = "\n\n" } /\n(source|checksum) = /'
  git show "$1:src-tauri/Cargo.toml" | sed '/^\[package\]/,/^\[[^p]/{/^version = /d;}'
  git show "$1:.cargo/config.toml" 2>/dev/null || true
  git show "$1:rust-toolchain.toml" 2>/dev/null | grep '^channel' || true
}

# Les jobs qui refont le cache, tous à la même condition dans leur workflow.
renouvellement() {
  case "$1" in
    checks.yml) echo '["Moteur (Linux)", "Code de Windows (clippy)", "Android (Kotlin)"]' ;;
    build.yml) echo '["windows", "linux"]' ;;
    *) echo "Workflow inconnu : $1" >&2; return 1 ;;
  esac
}

# « fait » (ou en cours), « raté », ou « sauté » : ce que ce lancement a fait du cache. Un job qui en
# attend un autre n'est pas encore dans la liste : le lancement en cours décidera comme celui-ci.
cache_du_lancement() { # numéro du lancement, son état, les jobs
  gh api "repos/$GITHUB_REPOSITORY/actions/runs/$1/jobs?per_page=100" | jq -er --arg etat "$2" --argjson noms "$3" '
    [.jobs[] | select(.name | IN($noms[]))] as $jobs
    | [$jobs[] | if .status == "completed" then .conclusion else "en cours" end | select(. != "skipped")] as $partis
    | if any($partis[]; . != "success" and . != "en cours") then "raté"
      elif $partis != [] or ($jobs == [] and $etat != "completed") then "fait"
      else "sauté" end'
}

if [ "$1" = --main ]; then
  jobs=$(renouvellement "$2")
  lancements=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/$2/runs?branch=main&event=push&per_page=30" |
    jq -r --argjson moi "${GITHUB_RUN_NUMBER:-0}" '.workflow_runs[] | select(.run_number < $moi) | "\(.id) \(.status) \(.head_sha)"') || lancements=""
  if [ -n "$lancements" ]; then
    # Ces commits manquent dans la copie partielle de la CI. Jamais « --depth » dans une copie
    # complète : il couperait l'historique du dépôt, et celui de toutes ses worktrees.
    if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
      # shellcheck disable=SC2046 # un commit par mot
      git fetch -q --depth=1 origin $(cut -d' ' -f3 <<< "$lancements" | sort -u) || true
    fi
    actuelle=$(empreinte HEAD) || { echo "Commit illisible : le cache se refait." >&2; exit 0; }
    # Du plus récent au plus ancien, les lancements aux mêmes dépendances que HEAD.
    memes=() change=non
    while read -r numero etat commit; do
      if ! celle=$(empreinte "$commit" 2>/dev/null) || [ "$celle" != "$actuelle" ]; then change=oui; break; fi
      memes=("$numero $etat" ${memes[@]+"${memes[@]}"})
    done <<< "$lancements"
    if [ "$change" = non ]; then echo "Aucun changement dans les derniers lancements." >&2; exit 1; fi
    # Le premier d'entre eux a dû refaire le cache ; s'il l'a raté, un suivant.
    for lancement in ${memes[@]+"${memes[@]}"}; do
      cache=$(cache_du_lancement "${lancement% *}" "${lancement#* }" "$jobs") || { echo "Jobs illisibles : le cache se refait." >&2; exit 0; }
      echo "Lancement ${lancement% *}, mêmes dépendances : cache $cache." >&2
      [ "$cache" != fait ] || exit 1
    done
    echo "Dépendances changées, et aucun lancement n'a refait le cache depuis." >&2
    exit 0
  fi
  avant=$AVANT_ENVOI
  apres=HEAD
  echo "Aucun lancement trouvé : dépendances comparées à celles de $avant." >&2
  if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
    git fetch -q --depth=1 origin "$avant" || true
  fi
else
  avant=$1
  apres=$2
fi

if ! a=$(empreinte "$avant" 2>/dev/null) || ! b=$(empreinte "$apres" 2>/dev/null); then
  echo "Commit illisible : les dépendances sont tenues pour changées." >&2
  exit 0
fi
[ "$a" != "$b" ]
