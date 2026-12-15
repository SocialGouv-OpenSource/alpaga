#!/bin/bash
# Installe les bibliothèques système de Tauri sur un runner Linux de GitHub : webkit2gtk,
# appindicator, rsvg et xdo (libdbus, pour le trousseau du bureau, vient avec elles), plus les
# paquets donnés en arguments. checks.yml, build.yml, repeter.yml et couverture.yml s'en
# servent : la liste n'est qu'ici.
#
# Parfois, la connexion au miroir Ubuntu des runners s'effondre en plein téléchargement : les
# 80 Mo, qui passent d'habitude en quelques secondes, prennent alors de 5 à 19 minutes (le 14/12,
# 30 fois sur 423), alors que le reste du réseau du runner reste rapide. apt ne change de
# connexion que sur une erreur, jamais parce que le débit baisse (#479). Le script télécharge
# donc d'abord les paquets, sans les installer, sous un délai : trop lent, le téléchargement est
# coupé, puis relancé sur une nouvelle connexion. apt garde les paquets déjà reçus et reprend les
# fichiers partiels : couper ne perd rien. L'installation ne vient qu'ensuite, sans délai :
# dpkg n'est jamais interrompu.
#
# Usage : outils/bibliotheques-tauri.sh [paquet supplémentaire…]
# Prérequis : apt-get, timeout et sudo sans mot de passe, comme sur les runners Ubuntu de GitHub.
set -euo pipefail

paquets=(libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev "$@")
delai=120   # secondes par téléchargement ; d'habitude, il en prend moins de 10
relances=2  # nouvelles connexions au plus, après la première

sudo apt-get update
for essai in $(seq 0 "$relances"); do
  code=0
  # -k 10 : arrêt forcé si apt-get est encore là 10 s après le délai.
  sudo timeout -k 10 "$delai" apt-get install -y --no-install-recommends --download-only "${paquets[@]}" || code=$?
  # 124 : délai dépassé ; 137 : arrêt forcé. Une autre erreur, l'installation qui suit la dira.
  if [ "$code" -ne 124 ] && [ "$code" -ne 137 ]; then break; fi
  if [ "$essai" -lt "$relances" ]; then
    echo "::warning::Téléchargement apt trop lent, coupé après $delai s : nouvelle connexion ($((essai + 1)) sur $relances)."
  else
    echo "::warning::Téléchargement apt encore trop lent après $relances nouvelles connexions : la suite se télécharge pendant l'installation, sans délai."
  fi
done

sudo apt-get install -y --no-install-recommends "${paquets[@]}"
