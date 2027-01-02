#!/bin/bash
# Fait notariser un .dmg par Apple, puis y agrafe le ticket (#1972).
#
#   APPLE_API_KEY=… APPLE_API_ISSUER=… APPLE_API_KEY_PATH=… outils/notariser-dmg.sh fichier.dmg
#
# Une seule demande est déposée ; son statut est ensuite redemandé jusqu'à la réponse d'Apple.
# Une coupure du réseau pendant cette attente ne compte pas : « notarytool submit --wait »
# s'arrêtait à la première, et la construction de la 0.4.36 a échoué ainsi.
# Échoue si Apple refuse, si la demande n'a pas pu être déposée, ou à la fin du délai.
#
# DELAI et PAUSE, en secondes, ne se changent que pour outils/notariser-dmg.essai.sh.
set -euo pipefail

dmg=${1:?usage : outils/notariser-dmg.sh fichier.dmg}
notaire=(--key "${APPLE_API_KEY_PATH:?}" --key-id "${APPLE_API_KEY:?}" --issuer "${APPLE_API_ISSUER:?}" --output-format json)
DELAI=${DELAI:-2700}
PAUSE=${PAUSE:-20}

# Un champ de la réponse ; rien si ce n'est pas du JSON.
champ() { jq -r ".$1 // empty" <<<"$2" 2>/dev/null || true; }

# Un numéro ne suffit pas : Apple le donne avant la fin de l'envoi du fichier.
depose=oui
reponse=$(xcrun notarytool submit "$dmg" "${notaire[@]}") || depose=non
id=$(champ id "$reponse")
if [ "$depose" = non ] || [ -z "$id" ]; then
  echo "::error::La demande de notarisation du .dmg n'a pas pu être déposée chez Apple."
  exit 1
fi
echo "Demande de notarisation déposée : $id"

statut="" fin=$((SECONDS + DELAI))
while :; do
  reponse=$(xcrun notarytool info "$id" "${notaire[@]}") || true
  lu=$(champ status "$reponse")
  if [ -n "$lu" ]; then statut=$lu; else echo "Statut non obtenu : nouvel essai dans $PAUSE s."; fi
  case "$lu" in
    Accepted) break ;;
    Invalid | Rejected)
      echo "::error::Apple a refusé de notariser le .dmg (statut : $lu)."
      xcrun notarytool log "$id" "${notaire[@]:0:6}" || true
      exit 1
      ;;
  esac
  if [ "$SECONDS" -ge "$fin" ]; then
    echo "::error::Apple n'a pas répondu en $((DELAI / 60)) min sur la notarisation du .dmg (demande $id, dernier statut : ${statut:-non obtenu})."
    exit 1
  fi
  sleep "$PAUSE"
done
echo "Apple a notarisé le .dmg."

# L'agrafe se télécharge aussi chez Apple.
for essai in 1 2 3 4 5; do
  if xcrun stapler staple "$dmg"; then exit 0; fi
  echo "Ticket non agrafé, essai $essai sur 5."
  [ "$essai" = 5 ] || sleep "$PAUSE"
done
echo "::error::Le .dmg est notarisé, mais son ticket n'a pas pu être agrafé."
exit 1
