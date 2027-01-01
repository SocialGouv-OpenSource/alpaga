#!/bin/bash
# Couverture des essais du moteur (#115) : la part de `src-tauri/src` que `cargo test` exerce,
# hors fichiers d'essais (*_tests.rs). Lancé par couverture.yml, et sur un poste par « task couverture ».
#
#   outils/couverture.sh
#
# Écrit dans src-tauri/target/llvm-cov (ou sous CARGO_TARGET_DIR) : `html/` (ligne par ligne), `resume.json` et `fichiers.txt`.
# Il faut cargo-llvm-cov et le composant llvm-tools-preview de Rust. La compilation mesurée ne
# reprend rien de l'autre : compter une dizaine de minutes la première fois.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)/src-tauri"
export PATH="$HOME/.cargo/bin:$PATH"
if ! cargo llvm-cov --version > /dev/null 2>&1; then
  echo "cargo-llvm-cov n'est pas installé : lancer « rustup component add llvm-tools-preview », puis « cargo install cargo-llvm-cov --locked »." >&2
  exit 1
fi

cargo llvm-cov --no-report --locked
dossier=${CARGO_TARGET_DIR:-target}/llvm-cov
ignorer='_tests\.rs$'
cargo llvm-cov report --ignore-filename-regex "$ignorer" --html
cargo llvm-cov report --ignore-filename-regex "$ignorer" --json --summary-only --output-path "$dossier/resume.json"
cargo llvm-cov report --ignore-filename-regex "$ignorer" > "$dossier/fichiers.txt"
echo "Rapports : $(cd "$dossier" && pwd)/html/index.html"
