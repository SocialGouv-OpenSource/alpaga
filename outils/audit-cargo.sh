#!/bin/bash
# L'audit des failles Rust, avec ses exceptions écrites. Lancé par audit.yml.
#
#   outils/audit-cargo.sh <Cargo.lock> [<liste d'exceptions>]   outils/audit-exceptions.txt par défaut
#
# cargo-audit sait ignorer un avis, mais pour toutes les versions et sans date. Ici un avis n'est
# ignoré que si chaque version qu'il touche dans ce Cargo.lock a son exception, encore valable.
# Sinon il ne l'est pas du tout, et l'audit échoue en montrant toutes ces versions.
# Code 1 : une faille reste. Code 2 : la liste ou le rapport ne se lit pas ; jamais un succès.
# Sur une PR, le script et la liste sont ceux de main (audit.yml).
set -euo pipefail

verrou=${1:?"usage : audit-cargo.sh <Cargo.lock> [<liste d'exceptions>]"}
liste=${2:-"$(cd "$(dirname "$0")" && pwd)/audit-exceptions.txt"}
aujourdhui=$(date -u +%F)

refuser() {
  echo "::error title=Audit des failles::$1" >&2
  exit 2
}
[ -f "$verrou" ] || refuser "« $verrou » est introuvable."
[ -f "$liste" ] || refuser "« $liste » est introuvable."

# Les exceptions encore valables, une par ligne : « avis paquet@version ».
valables=
numero=0
while IFS= read -r ligne || [ -n "$ligne" ]; do
  numero=$((numero + 1))
  [[ $ligne =~ ^[[:space:]]*(#|$) ]] && continue
  forme='^(RUSTSEC-[0-9]{4}-[0-9]{4}) \| ([A-Za-z0-9_-]+@[0-9][A-Za-z0-9.+-]*) \| ([0-9]{4}-[0-9]{2}-[0-9]{2}) \| [^[:space:]].*$'
  [[ $ligne =~ $forme ]] || refuser "ligne $numero de la liste : « avis | paquet@version | AAAA-MM-JJ | motif » attendu."
  avis=${BASH_REMATCH[1]} paquet=${BASH_REMATCH[2]} date=${BASH_REMATCH[3]}
  if [[ $date < $aujourdhui ]]; then
    echo "::warning title=Exception à revoir::$avis pour $paquet valait jusqu'au $date : elle ne compte plus."
    continue
  fi
  valables+="$avis $paquet"$'\n'
done < "$liste"

# cargo-audit sort en échec dès qu'il trouve une faille : c'est le rapport qui compte ici.
rapport=$(cargo-audit audit --json --file "$verrou") || true
trouvees=$(jq -er '
  .vulnerabilities | if (.list | type) == "array" then . else error("rapport inattendu") end
  | [.list[] | "\(.advisory.id) \(.package.name)@\(.package.version)"] | unique | join("\n")
' <<< "$rapport") || refuser "le rapport de cargo-audit ne se lit pas."

ignorer=()
for avis in $(cut -d' ' -f1 <<< "$trouvees" | sort -u); do
  restent=$(grep "^$avis " <<< "$trouvees" | grep -vxFf <(printf '%s' "$valables") || true)
  if [ -z "$restent" ]; then
    ignorer+=(--ignore "$avis")
    echo "::notice title=Faille connue, exception écrite::$(grep "^$avis " <<< "$trouvees" | tr '\n' ' ')"
  fi
done

# Le verdict reste celui de cargo-audit. (La forme `[@]+` : bash 3.2 du Mac refuse un tableau vide.)
cargo-audit audit --file "$verrou" ${ignorer[@]+"${ignorer[@]}"}
