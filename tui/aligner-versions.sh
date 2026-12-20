#!/usr/bin/env bash
# Réaligne tui/Cargo.lock sur src-tauri/Cargo.lock (#635) : le moteur tourne dans la TUI avec
# les versions de l'app. Les dépendances propres à la TUI sont résolues de nouveau. Rien n'est
# compilé : cargo ne fait que résoudre les versions.
set -euo pipefail
cd "$(dirname "$0")"
cp ../src-tauri/Cargo.lock Cargo.lock
cargo metadata --format-version 1 >/dev/null
echo "tui/Cargo.lock réaligné sur src-tauri/Cargo.lock."
