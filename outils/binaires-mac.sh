#!/usr/bin/env bash
# Construit le binaire de l'app pour une ou plusieurs architectures du Mac, en même temps (#1233).
# Sur le Mac de l'utilisateur, les dépendances sont déjà compilées : il ne reste que l'app, dont
# l'optimisation finale (LTO complet, une seule unité) n'occupe guère qu'un cœur par architecture.
#
# Usage : outils/binaires-mac.sh aarch64-apple-darwin x86_64-apple-darwin
# Chaque binaire va dans binaires-mac/<architecture>/alpaga, une fois son architecture vérifiée.
# CIBLES_MAC : dossier où garder les compilations, un sous-dossier par architecture. Sans lui,
# src-tauri/target, où deux builds s'attendraient : une seule architecture alors.
set -euo pipefail
cd "$(dirname "$0")/.."

[ $# -ge 1 ] || { echo "usage : binaires-mac.sh <architecture>…" >&2; exit 2; }
if [ $# -gt 1 ] && [ -z "${CIBLES_MAC:-}" ]; then
  echo "Plusieurs architectures : CIBLES_MAC doit donner un dossier à chacune." >&2
  exit 2
fi

construire() {
  local cible=$1 dossier=src-tauri/target attendue=arm64 obtenue
  [ "$cible" != x86_64-apple-darwin ] || attendue=x86_64
  if [ -n "${CIBLES_MAC:-}" ]; then
    dossier=$CIBLES_MAC/app-$cible
    export CARGO_TARGET_DIR=$dossier
  fi
  # L'interface est déjà construite : deux builds de Vite à la fois écriraient dans le même dist/.
  # Sans paquet : le job « macos » les fait, avec les signatures.
  npm run tauri build -- --no-bundle --target "$cible" --config '{"build":{"beforeBuildCommand":null}}' || return 1
  obtenue=$(lipo -archs "$dossier/$cible/release/alpaga") || return 1
  [ "$obtenue" = "$attendue" ] || { echo "$cible : binaire « $obtenue », attendu « $attendue »." >&2; return 1; }
  mkdir -p "binaires-mac/$cible"
  cp "$dossier/$cible/release/alpaga" "binaires-mac/$cible/alpaga"
  echo "binaire prêt en $SECONDS s ($obtenue)"
}

rm -rf binaires-mac
npm run build
jobs=()
for cible in "$@"; do
  # L'architecture devant chaque ligne : les deux journaux se mêlent.
  (construire "$cible" 2>&1 | sed -l "s/^/[${cible%%-*}] /") &
  jobs+=($!)
done
echec=0
for job in "${jobs[@]}"; do wait "$job" || echec=1; done
exit "$echec"
