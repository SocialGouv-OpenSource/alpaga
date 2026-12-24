#!/bin/bash
# La clé du cache des paquets de Gradle : elle change avec ce qui décide des téléchargements, les
# réglages de Gradle et les versions des crates qui apportent un projet Android. Pas avec tout le
# Cargo.lock, qui change à chaque version. Le cache n'est écrit que sur main (cache-gradle.yml).
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
{
  git ls-files -s -- 'src-tauri/gen/android/*.gradle.kts' 'src-tauri/gen/android/*.gradle' \
    src-tauri/gen/android/gradle.properties src-tauri/gen/android/gradle/wrapper/gradle-wrapper.properties
  grep -A1 -E '^name = "(tauri|tauri-plugin-.*|wry|rustls-platform-verifier-android)"$' src-tauri/Cargo.lock
} | git hash-object --stdin | sed 's/^/gradle-/'
