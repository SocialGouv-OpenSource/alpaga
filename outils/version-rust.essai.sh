#!/usr/bin/env bash
# Essais de version-rust.sh, puis la règle elle-même : rust-toolchain.toml donne une version exacte,
# et aucun workflow n'installe Rust autrement que par .github/actions/rust.
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
echecs=0
verifie() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "RATÉ  $1 : « $2 », attendu « $3 »"; echecs=$((echecs + 1)); fi; }
lue() { printf '%b' "$1" > "$t/r.toml"; "$ici/version-rust.sh" "$t/r.toml" 2>/dev/null || echo refusée; }
verifie "version exacte" "$(lue '[toolchain]\nchannel = "1.101.0"\n')" 1.101.0
verifie "stable" "$(lue '[toolchain]\nchannel = "stable"\n')" refusée
verifie "version à deux nombres" "$(lue '[toolchain]\nchannel = "1.101"\n')" refusée
verifie "deux versions" "$(lue 'channel = "1.101.0"\nchannel = "1.100.1"\n')" refusée
verifie "aucune" "$(lue '[toolchain]\n')" refusée

# Les lignes qui installent Rust sans passer par l'action du dépôt.
autres() { grep -rnE '^[^#]*(rust-toolchain@|toolchain: |rustup (default|update|toolchain|install))' "$1" || true; }
mkdir "$t/w"
printf '      - uses: ./.github/actions/rust\n        with:\n          targets: x\n      # rustup default stable\n' > "$t/w/bon.yml"
verifie "l'action du dépôt" "$(autres "$t/w")" ""
printf '      - uses: dtolnay/rust-toolchain@abc # master\n        with:\n          toolchain: stable\n' > "$t/w/a.yml"
printf '      - run: rustup default stable\n' > "$t/w/b.yml"
verifie "trois autres façons" "$(autres "$t/w" | grep -c .)" 3

verifie "rust-toolchain.toml du dépôt" "$("$ici/version-rust.sh" > /dev/null && echo exacte)" exacte
verifie "aucun workflow n'installe Rust autrement" "$(autres "$ici/../.github/workflows")" ""
[ "$echecs" -eq 0 ] || { echo "$echecs essai(s) raté(s)."; exit 1; }
