#!/usr/bin/env bash
# Cas fabriqués pour le choix de la machine du Mac : l'étape « Choisir » de build.yml et de
# tui-version.yml, prise dans les workflows eux-mêmes. Les binaires Mac d'une version se
# construisent sur une machine neuve, quel que soit le signal du Mac de l'utilisateur.
#
# Usage : outils/choix-mac.essai.sh
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rate=0
maintenant=$(date +%s)

# Le script de l'étape « Choisir » : les lignes sous son « run: | », sans leur retrait.
extraire() {
  awk '/^      - name: Choisir$/ { etape = 1 }
       etape && /^        run: \|$/ { script = 1; next }
       script && /[^ ]/ && !/^          / { exit }
       script { print substr($0, 11) }' ".github/workflows/$1" > "$tmp/$1.sh"
  [ -s "$tmp/$1.sh" ] || { echo "RATÉ  $1 : étape « Choisir » introuvable" >&2; exit 1; }
}

cas() { # workflow, nom, signal MAC_LOCAL, événement, ref, machine attendue
  : > "$tmp/sortie"
  MAC_LOCAL="$3" EVENEMENT="$4" REF="$5" GITHUB_STEP_SUMMARY=/dev/null GITHUB_OUTPUT="$tmp/sortie" \
    bash -e "$tmp/$1.sh" > /dev/null
  local obtenu
  obtenu=$(sed -n 's/^machine=//p' "$tmp/sortie")
  if [ "$obtenu" = "$6" ]; then
    echo "ok    $1, $2"
  else
    echo "RATÉ  $1, $2 : « $obtenu », attendu « $6 »"
    rate=1
  fi
}

local='["self-hosted","alpaga-mac"]'
intel='"macos-26-intel"'
arm='"macos-latest"'
tag=refs/tags/v0.4.27

for w in build.yml tui-version.yml; do
  extraire "$w"
  for signal in "$maintenant 1 libre" "$maintenant 2 libre" "$maintenant 0 occupé" "$maintenant 0 pause" "$((maintenant - 900)) 1 libre" ""; do
    cas "$w" "version, signal « ${signal#* } »" "$signal" workflow_dispatch "$tag" "$intel"
  done
  cas "$w" "main à la demande, libre" "$maintenant 1 libre" workflow_dispatch refs/heads/main "$local"
  cas "$w" "main à la demande, occupé" "$maintenant 0 occupé" workflow_dispatch refs/heads/main "$local"
done
cas build.yml "tag poussé" "$maintenant 1 libre" push "$tag" "$intel"
cas build.yml "main, en pause" "$maintenant 0 pause" workflow_dispatch refs/heads/main "$arm"
cas build.yml "une branche" "$maintenant 1 libre" workflow_dispatch refs/heads/essai "$arm"
cas tui-version.yml "une branche" "$maintenant 1 libre" workflow_dispatch refs/heads/essai "$intel"

[ "$rate" -eq 0 ] || exit 1
echo "Choix de la machine du Mac : tout est bon."
