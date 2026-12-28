#!/bin/bash
# Essai de `outils/audit-cargo.sh`, avec un faux cargo-audit : ni réseau, ni base des avis.
# Lancé par le job « Essais des exceptions » d'audit.yml, à part du verdict.
#
#   outils/audit-cargo.essai.sh
set -euo pipefail

outils=$(cd "$(dirname "$0")" && pwd)
dossier=$(mktemp -d)
trap 'rm -rf "$dossier"' EXIT
cd "$dossier"

# Le faux cargo-audit lit les failles dans le « Cargo.lock » : une ligne « avis paquet version ».
# Comme le vrai, il échoue s'il reste une faille qu'on ne lui a pas dit d'ignorer.
mkdir faux
cat > faux/cargo-audit <<'FAUX'
#!/bin/bash
json=non ignores=" " fichier=
shift
while [ $# -gt 0 ]; do
  case $1 in
    --json) json=oui ;;
    --file) fichier=$2; shift ;;
    --ignore) ignores+="$2 "; shift ;;
  esac
  shift
done
if [ "$json" = oui ]; then
  if grep -q illisible "$fichier"; then echo "erreur"; exit 1; fi
  if grep -q sans-liste "$fichier"; then echo '{}'; exit 1; fi
  jq -Rn '[inputs | split(" ") | {advisory: {id: .[0]}, package: {name: .[1], version: .[2]}}]
    | {vulnerabilities: {found: (length > 0), list: .}}' < "$fichier"
fi
code=0
while read -r avis reste; do
  [[ $ignores == *" $avis "* ]] || { [ "$json" = oui ] || echo "FAILLE $avis $reste"; code=1; }
done < "$fichier"
exit "$code"
FAUX
chmod +x faux/cargo-audit
export PATH="$dossier/faux:$PATH"

cas=0
echecs=0
# attendu <nom> <code voulu> <failles> <exceptions> [<texte attendu dans la sortie>]
attendu() {
  local nom=$1 voulu=$2 code=0 sortie
  cas=$((cas + 1))
  printf '%s' "$3" > Cargo.lock
  printf '%s' "$4" > liste.txt
  sortie=$(bash "$outils/audit-cargo.sh" Cargo.lock liste.txt 2>&1) || code=$?
  if [ "$code" != "$voulu" ] || ! grep -qF -- "${5:-}" <<< "$sortie"; then
    echo "ÉCHEC, $nom : code $code, attendu $voulu, avec « ${5:-} »." >&2
    echo "$sortie" >&2
    echecs=$((echecs + 1))
  fi
}

A=RUSTSEC-2099-0001 B=RUSTSEC-2099-0002 n=$'\n'
loin="| 2999-01-01 | motif$n"
passe="| 2020-01-01 | motif$n"

attendu "rien à signaler" 0 "" ""
attendu "faille sans exception" 1 "$A zbus 5.0.0$n" "" "FAILLE $A"
attendu "faille avec son exception" 0 "$A zbus 5.0.0$n" "# note$n$n$A | zbus@5.0.0 $loin" "exception écrite"
attendu "le dernier jour compte encore" 0 "$A zbus 5.0.0$n" "$A | zbus@5.0.0 | $(date -u +%F) | motif"
attendu "exception dépassée" 1 "$A zbus 5.0.0$n" "$A | zbus@5.0.0 $passe" "ne compte plus"
attendu "autre version" 1 "$A zbus 5.0.1$n" "$A | zbus@5.0.0 $loin" "FAILLE $A"
attendu "version qui commence pareil" 1 "$A zbus 5.0.01$n" "$A | zbus@5.0.0 $loin" "FAILLE $A"
attendu "une version sur deux" 1 "$A zbus 4.0.0$n$A zbus 5.0.0$n" "$A | zbus@5.0.0 $loin" "FAILLE $A zbus 4.0.0"
attendu "les deux versions" 0 "$A zbus 4.0.0$n$A zbus 5.0.0$n" "$A | zbus@5.0.0 $loin$A | zbus@4.0.0 $loin"
attendu "autre avis, même version" 1 "$A zbus 5.0.0$n$B zbus 5.0.0$n" "$A | zbus@5.0.0 $loin" "FAILLE $B"
attendu "autre paquet" 1 "$A autre 5.0.0$n" "$A | zbus@5.0.0 $loin" "FAILLE $A"
attendu "exception sans objet" 0 "" "$A | zbus@5.0.0 $loin"
attendu "sans motif" 2 "" "$A | zbus@5.0.0 | 2999-01-01 | " "ligne 1"
attendu "sans version" 2 "" "$A | zbus $loin" "ligne 1"
attendu "sans date" 2 "" "$A | zbus@5.0.0 | bientôt | motif" "ligne 1"
attendu "rapport illisible" 2 "illisible" "" "ne se lit pas"
attendu "rapport sans liste" 2 "sans-liste" "" "ne se lit pas"
rm liste.txt
if bash "$outils/audit-cargo.sh" Cargo.lock liste.txt > /dev/null 2>&1; then
  echo "ÉCHEC, liste absente : devait échouer." >&2
  echecs=$((echecs + 1))
fi

if [ "$echecs" -gt 0 ]; then
  echo "$echecs échec(s) sur $((cas + 1)) cas." >&2
  exit 1
fi
echo "$((cas + 1)) cas passés."
