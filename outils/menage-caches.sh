#!/usr/bin/env bash
# Efface les anciens exemplaires des caches de Rust écrits par main (#1223). Chaque changement de
# dépendances en écrit un nouveau, et l'ancien reste : les 10 Gio du dépôt se remplissent, et
# GitHub supprime alors les caches lus depuis le plus longtemps, ceux des builds de version.
#
# Un cache n'est effacé que si :
# - il a été écrit par main : jamais celui d'une branche, d'une PR ni d'un tag ;
# - c'est un cache de Rust, et un plus récent de la même famille existe. La famille est toute la
#   clé, sauf l'empreinte des dépendances, à la fin : deux jobs du même nom, comme « windows » de
#   checks.yml et de build.yml, restent distincts par l'empreinte de leur environnement ;
# - le plus récent vient d'être relu, présent, juste avant.
#
# Usage : outils/menage-caches.sh             la liste de ce qui serait effacé, sans rien effacer
#         outils/menage-caches.sh --effacer
# Prérequis : gh, avec le droit « actions: write » pour effacer. DEPOT : propriétaire/dépôt.
set -euo pipefail

DEPOT=${DEPOT:-SocialGouv-OpenSource/alpaga}
MAIN=refs/heads/main
effacer=non
case "${1:-}" in
  "") ;;
  --effacer) effacer=oui ;;
  *) echo "usage : menage-caches.sh [--effacer]" >&2; exit 2 ;;
esac

# Une ligne par cache : numéro, clé, ref, date d'écriture, octets.
lire() {
  gh api --paginate "repos/$DEPOT/actions/caches?ref=$MAIN&per_page=100$1" \
    --jq '.actions_caches[] | [.id, .key, .ref, .created_at, .size_in_bytes] | @tsv'
}

liste=$(lire "")
# Avec la famille en tête, la plus récente écriture d'abord dans chaque famille.
classee=$(while IFS=$'\t' read -r id cle ref date taille; do
  [ "$ref" = "$MAIN" ] || continue
  [[ "$cle" =~ ^(v0-rust-.+-[0-9a-f]{8})-[0-9a-f]{8}$ ]] || continue
  printf '%s\t%s\t%s\t%s\t%s\n' "${BASH_REMATCH[1]}" "$date" "$id" "$cle" "$taille"
done <<< "$liste" | sort -t $'\t' -k1,1 -k2,2r)

famille="" garde_id="" garde_cle="" nombre=0 total=0
while IFS=$'\t' read -r f date id cle taille; do
  [ -n "$f" ] || continue
  mo=$((taille / 1048576))
  if [ "$f" != "$famille" ]; then
    famille=$f garde_id=$id garde_cle=$cle
    echo "gardé    $cle ($mo Mo, $date)"
    continue
  fi
  [ "$cle" != "$garde_cle" ] || continue
  if [ "$effacer" = oui ]; then
    present=$(lire "&key=$garde_cle" | awk -F '\t' -v i="$garde_id" -v c="$garde_cle" '$1 == i && $2 == c' || true)
    if [ -z "$present" ]; then
      echo "::warning title=Ménage des caches::$garde_cle n'est plus là : $cle est gardé."
      continue
    fi
    if ! gh api -X DELETE "repos/$DEPOT/actions/caches/$id" > /dev/null; then
      echo "::warning title=Ménage des caches::$cle n'a pas pu être effacé."
      continue
    fi
    echo "effacé   $cle ($mo Mo, $date)"
  else
    echo "à effacer $cle ($mo Mo, $date)"
  fi
  nombre=$((nombre + 1)) total=$((total + mo))
done <<< "$classee"
if [ "$effacer" = oui ]; then echo "$nombre cache(s) effacé(s), $total Mo."; else echo "À blanc : $nombre cache(s) à effacer, $total Mo."; fi
