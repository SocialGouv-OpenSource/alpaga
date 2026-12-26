#!/usr/bin/env bash
# dependances-changees.sh AVANT APRES
# dependances-changees.sh --main FICHIER.yml : sur main, depuis le dernier lancement réussi de ce
# workflow. Après un échec, le cache reste ainsi à refaire au prochain envoi. Prérequis : gh, et
# AVANT_ENVOI, ce qu'était main avant l'envoi, si aucun lancement n'est trouvé.
#
# Réussit si les dépendances du moteur, ou la version de Rust, changent entre deux
# commits. Le numéro de version de l'app ne compte pas : swatinem/rust-cache l'ignore aussi, et une
# version ne doit rien reconstruire sur main. Dans le doute (commit illisible), il réussit : un
# build de trop vaut mieux qu'un cache périmé.
# Lu sur main par « Fichiers changés » (checks.yml) et « Dépendances changées » (build.yml), pour
# refaire les caches de Rust (#1223).
set -euo pipefail

if [ "$1" = --main ]; then
  avant=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/$2/runs?branch=main&event=push&status=success&per_page=1" \
    --jq '.workflow_runs[0].head_sha // empty' || true)
  avant=${avant:-$AVANT_ENVOI}
  apres=HEAD
  echo "Dépendances comparées à celles de $avant." >&2
  # Le commit manque dans la copie partielle de la CI. Jamais « --depth » dans une copie complète :
  # il couperait l'historique du dépôt, et celui de toutes ses worktrees.
  if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
    git fetch -q --depth=1 origin "$avant" || true
  fi
else
  avant=$1
  apres=$2
fi

# Ce qui décide des dépendances : les paquets venus d'ailleurs dans Cargo.lock, puis Cargo.toml
# sans la version de l'app, la version de Rust, et la configuration de cargo si elle existe.
empreinte() {
  git show "$1:src-tauri/Cargo.lock" | awk 'BEGIN { RS = ""; ORS = "\n\n" } /\n(source|checksum) = /'
  git show "$1:src-tauri/Cargo.toml" | sed '/^\[package\]/,/^\[[^p]/{/^version = /d;}'
  git show "$1:.cargo/config.toml" 2>/dev/null || true
  git show "$1:rust-toolchain.toml" 2>/dev/null | grep '^channel' || true
}

if ! a=$(empreinte "$avant" 2>/dev/null) || ! b=$(empreinte "$apres" 2>/dev/null); then
  echo "Commit illisible : les dépendances sont tenues pour changées." >&2
  exit 0
fi
[ "$a" != "$b" ]
