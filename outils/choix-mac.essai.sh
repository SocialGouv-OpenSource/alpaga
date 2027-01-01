#!/usr/bin/env bash
# Qui va sur le Mac de l'utilisateur, et comment se construit une version : lu dans les workflows
# eux-mêmes.
# - Seule la file de fusion va sur ce Mac : deux jobs de checks.yml, et l'étape « Choisir ».
# - Une version se construit sur des machines neuves, sans cache de Rust.
#
# Usage : outils/choix-mac.essai.sh
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rate=0
maintenant=$(date +%s)

verifier() { # nom, obtenu, attendu
  if [ "$2" = "$3" ]; then
    echo "ok    $1"
  else
    echo "RATÉ  $1 : « $2 », attendu « $3 »"
    rate=1
  fi
}

# --- Les jobs du Mac de l'utilisateur, dans tous les workflows, commentaires exclus.
jobs=$(grep -nE 'self-hosted|alpaga-mac([^o]|$)' .github/workflows/*.yml | grep -vE '^[^:]+:[0-9]+: *#|runner\.environment' |
  sed -E 's|^\.github/workflows/([^:]+):[0-9]+: *|\1 |')
verifier "deux jobs sur ce Mac, dans checks.yml" "$jobs" \
  "$(printf 'checks.yml runs-on: [self-hosted, alpaga-mac]\nchecks.yml runs-on: [self-hosted, alpaga-mac]')"

# La condition d'un job de checks.yml, sur une ligne.
condition() {
  awk -v job="  $1:" '$0 == job { dedans = 1; next }
       dedans && /^  [^ ]/ { exit }
       dedans && /^    if:/ { si = 1; print; next }
       si && /^    [^ ]/ { exit }
       si { print }' .github/workflows/checks.yml | tr -s ' \n' ' '
}
for job in choix-mac veille-mac mac-local navigateurs-mac-local; do
  evenements=$(condition "$job" | grep -oE "event_name [!=]= '[a-z_]+'" || true)
  verifier "$job : la file de fusion seulement" "$evenements" "event_name == 'merge_group'"
done

# --- L'étape « Choisir » : les lignes sous son « run: | », sans leur retrait.
awk '/^      - name: Choisir$/ { etape = 1 }
     etape && /^        run: \|$/ { script = 1; next }
     script && /[^ ]/ && !/^          / { exit }
     script { print substr($0, 11) }' .github/workflows/checks.yml > "$tmp/choisir.sh"
[ -s "$tmp/choisir.sh" ] || { echo "RATÉ  étape « Choisir » introuvable" >&2; exit 1; }

cas() { # nom, signal MAC_LOCAL, événement, ref, attendu
  : > "$tmp/sortie"
  MAC_LOCAL="$2" EVENEMENT="$3" REF="$4" GITHUB_STEP_SUMMARY=/dev/null GITHUB_OUTPUT="$tmp/sortie" \
    bash -e "$tmp/choisir.sh" > /dev/null
  verifier "choix, $1" "$(sed -n 's/^local=//p' "$tmp/sortie")" "$5"
}
file=refs/heads/gh-readonly-queue/main/pr-1-abc
libre="$maintenant 1 libre"
cas "file, libre" "$libre" merge_group "$file" oui
cas "file, occupé" "$maintenant 0 occupé" merge_group "$file" oui
cas "file, en pause" "$maintenant 0 pause" merge_group "$file" non
cas "file, signal périmé" "$((maintenant - 900)) 1 libre" merge_group "$file" non
cas "file, sans signal" "" merge_group "$file" non
cas "main, poussée" "$libre" push refs/heads/main non
cas "main, la nuit" "$libre" schedule refs/heads/main non
cas "main, à la demande" "$libre" workflow_dispatch refs/heads/main non
cas "tag" "$libre" workflow_dispatch refs/tags/v0.4.27 non
cas "PR" "$libre" pull_request refs/pull/1/merge non

# --- Une version sans cache de Rust : chaque étape rust-cache de build.yml est sautée sur un tag,
# et tui-version.yml n'en a pas.
sans_garde=$(awk '/uses: swatinem\/rust-cache@/ { getline suite
       if (suite !~ /if: \$\{\{ !startsWith\(github\.ref, .refs\/tags\/v.\) \}\}/) print NR }' .github/workflows/build.yml)
verifier "build.yml : aucun cache de Rust sur un tag" "$sans_garde" ""
verifier "tui-version.yml : aucun cache" "$(grep -cE 'rust-cache@|actions/cache' .github/workflows/tui-version.yml || true)" 0
# build.yml construit les binaires du Mac par une action du dépôt (#1647) : un cache y servirait aussi
# à une version, sans que les deux contrôles du dessus le voient. Aucun, dans aucune action.
verifier ".github/actions : aucun cache" \
  "$(grep -rnE 'rust-cache@|actions/cache|^ +cache(-[a-z-]+)?:' .github/actions | grep -vE '^[^:]+:[0-9]+: *#' || true)" ""

[ "$rate" -eq 0 ] || exit 1
echo "Mac de l'utilisateur et versions : tout est bon."
