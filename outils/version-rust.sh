#!/usr/bin/env bash
# version-rust.sh [FICHIER] : la version de Rust de rust-toolchain.toml. Échoue si elle n'est pas
# exacte (« stable », « 1.101 ») : une nouvelle version de Rust n'arrive que par une PR.
set -euo pipefail
fichier=${1:-$(dirname "$0")/../rust-toolchain.toml}
version=$(sed -n 's/^channel = "\([0-9]*\.[0-9]*\.[0-9]*\)"[[:space:]]*$/\1/p' "$fichier")
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "$fichier ne donne pas une version exacte de Rust, comme channel = \"1.101.0\"." >&2; exit 1; }
echo "$version"
