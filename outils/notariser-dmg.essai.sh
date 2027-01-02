#!/usr/bin/env bash
# Cas fabriqués pour notariser-dmg.sh (#1972), avec un faux xcrun : rien ne part chez Apple.
# Usage : outils/notariser-dmg.essai.sh
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/notariser-dmg.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rate=0
mkdir "$tmp/bin"
# Chaque commande lit sa réponse suivante dans un fichier, une par ligne ; la dernière se répète.
# « coupure » : rien sur la sortie, et un échec, comme notarytool quand le réseau tombe. Ce qui suit
# « coupure » est écrit avant l'échec. Un appel aux mauvais arguments se note dans « faux-pas ».
cat > "$tmp/bin/xcrun" <<'FAUX'
#!/usr/bin/env bash
commande=$2; [ "$1" = stapler ] && commande=agrafe
echo "$commande $*" >> "$FAUX/appels"
cle="--key $APPLE_API_KEY_PATH --key-id CLE --issuer emetteur"
case "$*" in
  "notarytool submit app.dmg $cle --output-format json" | "notarytool info d-1 $cle --output-format json") ;;
  "notarytool log d-1 $cle" | "stapler staple app.dmg") ;;
  *) echo "$*" >> "$FAUX/faux-pas"; exit 64 ;;
esac
n=$(grep -c "^$commande " "$FAUX/appels")
total=$(grep -c . "$FAUX/$commande"); [ "$n" -le "$total" ] || n=$total
reponse=$(sed -n "${n}p" "$FAUX/$commande")
case "$reponse" in coupure*) echo "${reponse#coupure}"; echo "Error: The request timed out." >&2; exit 1 ;; esac
echo "$reponse"
FAUX
chmod +x "$tmp/bin/xcrun"
export FAUX=$tmp PATH="$tmp/bin:$PATH"
export APPLE_API_KEY=CLE APPLE_API_ISSUER=emetteur APPLE_API_KEY_PATH=$tmp/cle.p8 PAUSE=0 DELAI=5

depot='{"id":"d-1","message":"Successfully uploaded file"}'
en_cours='{"id":"d-1","status":"In Progress"}'
accepte='{"id":"d-1","status":"Accepted"}'
refuse='{"id":"d-1","status":"Invalid"}'
rejete='{"id":"d-1","status":"Rejected"}'

essayer() { # nom, code, texte attendu, réponses de submit, de info, de stapler (une par ligne)
  local sortie code=0
  : > "$tmp/appels"; rm -f "$tmp/faux-pas"
  printf '%s\n' "$4" > "$tmp/submit"; printf '%s\n' "$5" > "$tmp/info"; printf '%s\n' "$6" > "$tmp/agrafe"
  echo '{"issues":"le détail du refus"}' > "$tmp/log"
  sortie=$("$script" app.dmg 2>&1) || code=$?
  local depots; depots=$(grep -c '^submit ' "$tmp/appels")
  if [ "$code" = "$2" ] && grep -qF -- "$3" <<<"$sortie" && [ "$depots" = 1 ] && [ ! -e "$tmp/faux-pas" ]; then echo "ok    $1"; else
    echo "RATÉ  $1 : code $code, $depots dépôt(s), « $sortie »"; rate=1
    if [ -e "$tmp/faux-pas" ]; then echo "      mauvais arguments : $(head -1 "$tmp/faux-pas")"; fi
  fi
}
appels() { # nom, commande, nombre attendu au dernier essai
  local n; n=$(grep -c "^$2 " "$tmp/appels" || true)
  if [ "$n" = "$3" ]; then echo "ok    $1"; else echo "RATÉ  $1 : $n appel(s) à $2, attendu $3"; rate=1; fi
}

essayer "acceptée" 0 "Apple a notarisé" "$depot" "$en_cours"$'\n'"$accepte" agrafé
essayer "deux coupures, puis acceptée" 0 "Apple a notarisé" "$depot" $'coupure\ncoupure\n'"$accepte" agrafé
appels "deux coupures : trois demandes de statut" info 3
appels "deux coupures : le ticket est agrafé" agrafe 1
essayer "coupure après un premier statut" 0 "Apple a notarisé" "$depot" "$en_cours"$'\ncoupure\n'"$accepte" agrafé
essayer "refusée" 1 "Apple a refusé de notariser le .dmg (statut : Invalid)" "$depot" "$refuse" agrafé
appels "refusée : le détail est demandé" log 1
appels "refusée : rien n'est agrafé" agrafe 0
essayer "rejetée" 1 "Apple a refusé de notariser le .dmg (statut : Rejected)" "$depot" "$rejete" agrafé
essayer "une réponse illisible n'est pas un refus" 0 "Apple a notarisé" "$depot" $'<html>\n'"$accepte" agrafé
DELAI=0 essayer "délai passé, sans statut" 1 "dernier statut : non obtenu" "$depot" coupure agrafé
DELAI=0 essayer "délai passé, toujours en cours" 1 "dernier statut : In Progress" "$depot" "$en_cours" agrafé
appels "délai passé : rien n'est agrafé" agrafe 0
essayer "dépôt impossible" 1 "n'a pas pu être déposée" coupure "$accepte" agrafé
appels "dépôt impossible : aucun statut demandé" info 0
essayer "dépôt coupé après son numéro" 1 "n'a pas pu être déposée" "coupure$depot" "$accepte" agrafé
appels "dépôt coupé après son numéro : aucun statut demandé" info 0
essayer "agrafe coupée, puis posée" 0 "essai 1 sur 5" "$depot" "$accepte" $'coupure\nagrafé'
essayer "agrafe jamais posée" 1 "n'a pas pu être agrafé" "$depot" "$accepte" coupure
appels "agrafe jamais posée : cinq essais" agrafe 5

exit "$rate"
