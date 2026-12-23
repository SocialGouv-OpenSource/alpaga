#!/bin/bash
# Installe les bibliothèques système de Tauri sur un runner Linux de GitHub : webkit2gtk,
# appindicator, rsvg et xdo (libdbus, pour le trousseau du bureau, vient avec elles), plus les
# paquets donnés en arguments. checks.yml, build.yml, repeter.yml et couverture.yml s'en
# servent : la liste n'est qu'ici. apt-installer.sh les télécharge sous un délai, et change de
# miroir quand celui du runner traîne.
#
# Usage : outils/bibliotheques-tauri.sh [paquet supplémentaire…]
set -euo pipefail
exec "$(dirname "$0")/apt-installer.sh" \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev "$@"
