#!/bin/bash
# Construit l'APK des téléphones 64 bits, dans la CI (checks.yml, build.yml, cache-gradle.yml).
# Usage : outils/construire-apk.sh [--debug]
#
# Maven Central et les autres dépôts de Gradle refusent parfois les téléchargements des runners
# de GitHub (« 429 Too Many Requests », ou une erreur 5xx). Le cache de Gradle
# (outils/cle-gradle.sh) évite presque tous ces téléchargements ; pour le reste, deux nouveaux
# essais, après 30 s puis 90 s. Tout autre échec, une erreur de compilation d'abord, arrête tout
# de suite. Essais : outils/construire-apk.essai.sh.
set -euo pipefail

refus='Received status code (429|5[0-9][0-9]) from server|Server returned HTTP response code: (429|5[0-9][0-9])'
compilation='^e: |^error(\[E[0-9]+\])?: |could not compile|Compilation error'
journal=$(mktemp)
trap 'rm -f "$journal"' EXIT

for attente in 30 90 fin; do
  if npm run tauri android build -- --apk --target aarch64 "$@" 2>&1 | tee "$journal"; then exit 0; fi
  # Sans les couleurs, qui cachent le début des lignes.
  sed -i.brut $'s/\x1b\\[[0-9;]*m//g' "$journal" && rm -f "$journal.brut"
  if [ "$attente" = fin ] || grep -Eq "$compilation" "$journal" || ! grep -Eq "$refus" "$journal"; then exit 1; fi
  echo "::warning::Un dépôt de Gradle a refusé des téléchargements ($(grep -Eo "$refus" "$journal" | grep -Eo '(429|5[0-9][0-9])' | sort | uniq -c | awk '{print $2 ", " $1 " fois"}' | paste -sd ' ' -)) : nouvel essai dans $attente s."
  sleep "$attente"
done
