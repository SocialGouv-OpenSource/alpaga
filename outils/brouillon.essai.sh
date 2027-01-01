#!/usr/bin/env bash
# Ce que « Vérifications » essaie sur une PR en brouillon (#1807), lu dans les workflows eux-mêmes :
# l'étape « Fichiers changés par la PR » et la synthèse de checks.yml, jouées dans un dépôt jetable.
#
# Usage : outils/brouillon.essai.sh
set -euo pipefail
cd "$(dirname "$0")/.."
depot=$PWD
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rate=0
verifier() { # nom, obtenu, attendu
  if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "RATÉ  $1 : « $2 », attendu « $3 »"; rate=1; fi
}

# Les lignes sous le « run: | » d'une étape de checks.yml, sans leur retrait.
etape() {
  awk -v nom="      - name: $1" '$0 == nom { la = 1; next }
       la && /^        run: \|$/ { script = 1; next }
       script && /[^ ]/ && !/^          / { exit }
       script { print substr($0, 11) }' .github/workflows/checks.yml
}
etape "Fichiers changés par la PR" > "$tmp/liste.sh"
etape "Résultat des parties" > "$tmp/synthese.sh"
[ -s "$tmp/liste.sh" ] && [ -s "$tmp/synthese.sh" ] || { echo "RATÉ  étape introuvable dans checks.yml" >&2; exit 1; }

# Une PR qui touche le moteur et l'interface.
mkdir -p "$tmp/pr/outils" "$tmp/pr/src-tauri/src" "$tmp/pr/src"
cp outils/version-seule.sh "$tmp/pr/outils/"
cd "$tmp/pr"
git init -q
git config user.email essai@example.org
git config user.name Essai
git add . && git commit -qm un
echo un > src-tauri/src/a.rs && echo deux > src/a.ts
git add . && git commit -qm deux
# « vrai » : les parties à lancer.
lire() { # BROUILLON
  : > "$tmp/sortie"
  BROUILLON=$1 GITHUB_OUTPUT="$tmp/sortie" bash -e "$tmp/liste.sh" > /dev/null
  sed -n 's/=true$//p' "$tmp/sortie" | sort | paste -sd ' ' -
}
verifier "PR prête : ce qu'elle touche" "$(lire false)" "interface moteur tui"
verifier "hors d'une PR : pareil" "$(lire '')" "interface moteur tui"
verifier "brouillon : rien" "$(lire true)" "brouillon"
# Une réponse oubliée lancerait sa partie : les autres jobs testent « != 'false' ».
cd "$depot"
for sortie in $(grep -oE "needs\.changements\.outputs\.[a-z]+ [!=]= 'false'" .github/workflows/checks.yml | cut -d' ' -f1 | sed 's/.*\.//' | sort -u); do
  verifier "brouillon : « $sortie » répond false" "$(sed -n "s/^$sortie=//p" "$tmp/sortie")" false
done

synthese() { # BROUILLON, résultat du moteur
  local code=0
  : > "$tmp/resume"
  # shellcheck disable=SC2016 # les noms, pas leurs valeurs
  env $(grep -oE '\$[A-Z_]+' "$tmp/synthese.sh" | tr -d '$' | sort -u | grep -vE '^(GITHUB_STEP_SUMMARY|BROUILLON)$' | sed 's/$/=skipped/') \
    CHANGEMENTS=success MOTEUR="$2" BROUILLON="$1" GITHUB_STEP_SUMMARY="$tmp/resume" bash -e "$tmp/synthese.sh" > /dev/null || code=$?
  echo "$code $(grep -c "Rien n'a été essayé" "$tmp/resume" || true)"
}
verifier "synthèse d'un brouillon : verte, et elle le dit" "$(synthese true skipped)" "0 1"
verifier "synthèse d'une PR prête : verte, sans le dire" "$(synthese '' success)" "0 0"
verifier "synthèse d'une PR prête, moteur en échec : rouge" "$(synthese '' failure)" "1 0"

# La vérification exigée n'existe pas sur un brouillon non essayé.
verifier "nom de la synthèse" "$(awk '/^  verifier:$/ { la = 1 } la && /^    name:/ { print; exit }' .github/workflows/checks.yml)" \
  "    name: \${{ needs.changements.outputs.brouillon == 'true' && 'Brouillon, rien essayé' || 'npm run verifier' }}"

# Les quatre workflows : sortie du brouillon et étiquette, sous le même nom.
for w in checks tui voix couverture; do
  f=.github/workflows/$w.yml
  verifier "$w.yml part à la sortie du brouillon et à l'étiquette" \
    "$(grep -c '^    types: \[opened, synchronize, reopened, ready_for_review, labeled\]$' "$f")" 1
  verifier "$w.yml regarde l'étiquette" \
    "$(grep -c "contains(github.event.pull_request.labels.\*.name, 'verifier-brouillon')" "$f")" 1
done

[ "$rate" = 0 ] || exit 1
echo "Brouillons : tout est bon."
