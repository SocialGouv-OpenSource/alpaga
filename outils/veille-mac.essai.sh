#!/usr/bin/env bash
# Essais de veille-mac.sh, avec un faux gh qui rejoue des états fabriqués, un par appel.
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin"
cat > "$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
n=$(($(cat "$ETATS/n" 2>/dev/null || echo 0) + 1)); echo "$n" > "$ETATS/n"
while [ "$n" -gt 1 ] && [ ! -e "$ETATS/$n" ]; do n=$((n - 1)); done
[ "$(cat "$ETATS/$n")" != PANNE ] || exit 1
cat "$ETATS/$n"
GH
chmod +x "$tmp/bin/gh"
rates=0
# essai <nom> <événement> <code attendu> <sorties attendues> <états successifs…>
essai() {
  local nom=$1 evenement=$2 code=$3 attendu=$4 i=0 obtenu recu=0; shift 4
  rm -rf "$tmp/e"; mkdir "$tmp/e"; : > "$tmp/sortie"
  for e in "$@"; do i=$((i + 1)); printf '%b\n' "$e" > "$tmp/e/$i"; done
  PATH="$tmp/bin:$PATH" ETATS="$tmp/e" DEPOT=d/d LANCEMENT=1 EVENEMENT=$evenement \
    SANS_MACHINE=3 EN_COURS=${EN_COURS:-3} PAUSE=1 GITHUB_OUTPUT="$tmp/sortie" GITHUB_STEP_SUMMARY=/dev/null \
    timeout 30 "$ici/veille-mac.sh" "clippy=Clippy=clippy strict" "navigateurs=Navigateurs=essais (WebKit)" > "$tmp/journal" 2>&1 || recu=$?
  obtenu=$(sort "$tmp/sortie" | tr '\n' ' ')
  if [ "$recu" = "$code" ] && [ "$obtenu" = "$attendu" ]; then echo "ok    $nom"
  else echo "RATÉ  $nom : code $recu (attendu $code), sorties « $obtenu » (attendu « $attendu »)"; sed 's/^/        /' "$tmp/journal"; rates=$((rates + 1)); fi
}
ok='completed\tsuccess'; att='queued\tnull'; cours='in_progress\tnull'
essai "les deux réussissent" merge_group 0 "" "Clippy\t$att\nNavigateurs\t$att" "Clippy\t$cours\nNavigateurs\t$att" "Clippy\t$ok\nNavigateurs\t$ok"
essai "un job sauté" push 0 "" "Clippy\t$ok\nNavigateurs\tcompleted\tskipped"
essai "Mac endormi : aucun ne commence" merge_group 0 "clippy=oui navigateurs=oui " "Clippy\t$att\nNavigateurs\t$att"
essai "Mac endormi après le premier" merge_group 0 "navigateurs=oui " "Clippy\t$ok\nNavigateurs\t$att"
essai "Mac endormi pendant un job" merge_group 0 "navigateurs=oui " "Clippy\t$ok\nNavigateurs\t$cours"
juge='completed\tfailure\t|clippy strict|'
essai "un échec reste un échec" merge_group 1 "" "Clippy\t$juge\nNavigateurs\t$ok"
essai "un échec et une bascule" merge_group 1 "navigateurs=oui " "Clippy\t$juge\nNavigateurs\t$att"
# Le code n'a pas été jugé : le job repart chez GitHub (#1364).
essai "sans réseau : la copie du dépôt échoue" merge_group 0 "clippy=oui " "Clippy\tcompleted\tfailure\t|Run actions/checkout@3d3c|\nNavigateurs\t$ok"
essai "sans réseau, sur main" push 0 "clippy=oui " "Clippy\tcompleted\tfailure\t|Run actions/checkout@3d3c|\nNavigateurs\tcompleted\tskipped"
essai "machine perdue : aucune étape en échec" merge_group 0 "navigateurs=oui " "Clippy\t$ok\nNavigateurs\tcompleted\tfailure\t||"
essai "sans réseau d'un côté, vrai échec de l'autre" merge_group 1 "clippy=oui " "Clippy\tcompleted\tfailure\t|Dépendances|\nNavigateurs\tcompleted\tfailure\t|essais (WebKit)|"
essai "l'étape qui juge échoue, puis une autre" merge_group 1 "" "Clippy\tcompleted\tfailure\t|clippy strict|Complete runner|\nNavigateurs\t$ok"
essai "délai dépassé par le runner" merge_group 1 "" "Clippy\tcompleted\ttimed_out\nNavigateurs\t$ok"
essai "annulé dans la file" merge_group 0 "clippy=oui " "Clippy\tcompleted\tcancelled\nNavigateurs\t$ok"
essai "annulé sur main" push 0 "" "Clippy\tcompleted\tcancelled\nNavigateurs\tcompleted\tskipped"
essai "GitHub en panne un instant" merge_group 0 "" "PANNE" "Clippy\t$ok\nNavigateurs\t$ok"
essai "GitHub en panne tout du long" merge_group 0 "clippy=oui navigateurs=oui " "PANNE"
essai "jobs absents de la liste" merge_group 0 "clippy=oui navigateurs=oui " "Autre\t$ok"
# Un job déjà commencé, puis des réponses illisibles au-delà de SANS_MACHINE : il reste en cours.
c="Clippy\t$cours\nNavigateurs\t$ok"
EN_COURS=20 essai "panne pendant un job, puis un échec" merge_group 1 "" "$c" "$c" PANNE PANNE PANNE PANNE "Clippy\t$juge\nNavigateurs\t$ok"
EN_COURS=20 essai "panne pendant un job, puis une réussite" merge_group 0 "" "$c" "$c" PANNE PANNE PANNE PANNE "Clippy\t$ok"
essai "panne pendant un job, et le Mac s'endort" merge_group 0 "clippy=oui " "$c" PANNE
# Les jobs et les étapes nommés dans checks.yml y existent : renommer l'étape qui juge sans le dire
# à la veille ferait repartir chez GitHub tout vrai échec.
checks="$ici/../.github/workflows/checks.yml"
suivis=$(sed -n 's/^ *"[a-z]*=\([^=]*Mac de l.utilisateur\)=\(.*\)"$/    name: \1\n      - name: \2/p' "$checks")
[ "$(grep -c . <<< "$suivis")" -eq 4 ] || { echo "RATÉ  jobs suivis illisibles dans checks.yml"; rates=$((rates + 1)); }
while IFS= read -r ligne; do
  if [ "$(grep -cFx -- "$ligne" "$checks")" -eq 1 ]; then echo "ok    checks.yml : « ${ligne#*name: } »"
  else echo "RATÉ  checks.yml n'a pas, ou pas une seule fois : « $ligne »"; rates=$((rates + 1)); fi
done <<< "$suivis"
[ "$rates" -eq 0 ] || { echo "$rates essai(s) raté(s)."; exit 1; }
