#!/usr/bin/env bash
# version-seule.sh BASE TETE : réussit si TETE ne change, par rapport à BASE, que le numéro de
# version de l'app, le numéro de build de l'iPhone, le CHANGELOG, et le guide et la recette où les
# ajouts des PR se rangent (#1933), comme une PR de version (version.yml, #593). Lu par « Fichiers
# changés » (checks.yml) : une telle PR traverse la file sans les essais lourds.
# Chaque fichier changé doit être de la liste ci-dessous. Hors des textes, qu'aucun essai lourd ne
# lit, il doit redevenir identique au nouveau une fois l'ancien numéro remplacé par le nouveau.
set -euo pipefail

base=$1
tete=$2

fichiers=$(git diff --name-only "$base" "$tete")
[ -n "$fichiers" ] || exit 1
textes='^(CHANGELOG\.md|docs/(guide|recette)\.md|docs/ajouts/[0-9][0-9a-z-]*\.md)$'
autorises='^(package\.json|package-lock\.json|src-tauri/Cargo\.toml|src-tauri/Cargo\.lock|src-tauri/tauri\.conf\.json|src-tauri/tauri\.ios\.conf\.json|src-tauri/gen/apple/alpaga_iOS/Info\.plist)$'
if grep -Evq -e "$textes" -e "$autorises" <<< "$fichiers"; then exit 1; fi

ancienne=$(git show "$base:src-tauri/tauri.conf.json" | jq -er .version)
nouvelle=$(git show "$tete:src-tauri/tauri.conf.json" | jq -er .version)
[ "$ancienne" != "$nouvelle" ] || exit 1
build0=$(git show "$base:src-tauri/tauri.ios.conf.json" | jq -er .bundle.iOS.bundleVersion)
build1=$(git show "$tete:src-tauri/tauri.ios.conf.json" | jq -er .bundle.iOS.bundleVersion)

# Remplace, dans la ligne qui suit celle égale à $1, la ligne égale à $2 par $3 : le numéro
# d'un seul endroit, jamais celui d'une dépendance qui aurait le même.
apres() {
  awk -v cle="$1" -v avant="$2" -v apres="$3" \
    'prec == cle && $0 == avant { $0 = apres } { print; prec = $0 }'
}

# La version de l'ancien fichier remplacée par la nouvelle, à ses seules places.
corriger() {
  case "$1" in
    package.json | src-tauri/tauri.conf.json) jq -S --arg n "$nouvelle" '.version = $n' ;;
    package-lock.json) jq -S --arg n "$nouvelle" '.version = $n | .packages[""].version = $n' ;;
    src-tauri/tauri.ios.conf.json) jq -S --arg b "$build1" '.bundle.iOS.bundleVersion = $b' ;;
    src-tauri/Cargo.toml | src-tauri/Cargo.lock)
      apres 'name = "alpaga"' "version = \"$ancienne\"" "version = \"$nouvelle\"" ;;
    src-tauri/gen/apple/alpaga_iOS/Info.plist)
      apres $'\t<key>CFBundleShortVersionString</key>' $'\t<string>'"$ancienne"'</string>' $'\t<string>'"$nouvelle"'</string>' |
        apres $'\t<key>CFBundleVersion</key>' $'\t<string>'"$build0"'</string>' $'\t<string>'"$build1"'</string>' ;;
    *) return 1 ;;
  esac
}
normal() { # les fichiers JSON comparés triés ; les autres finis par un saut de ligne, comme awk
  case "$1" in *.json) jq -S . ;; *) awk '{ print }' ;; esac
}

while IFS= read -r f; do
  if [[ $f =~ $textes ]]; then continue; fi
  if ! diff -q <(git show "$base:$f" | corriger "$f") <(git show "$tete:$f" | normal "$f") >/dev/null; then
    echo "$f change autre chose que le numéro de version." >&2
    exit 1
  fi
done <<< "$fichiers"
echo "Seulement le numéro de version : $ancienne → $nouvelle."
