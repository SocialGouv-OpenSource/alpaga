#!/usr/bin/env bash
# Vérifie, avant la publication, que les apps installées accepteront la mise à jour (#907) :
# chaque archive est signée par la clé dont la version précédente porte la partie publique.
# C'est le contrôle que fait le greffon de Tauri au clic, chez l'agent.
# Usage : verifier-signatures.sh <dossier> <tauri.conf.json de la version précédente>
# Le dossier contient les archives sous leurs noms stables, et leurs .sig. Il faut minisign.
set -euo pipefail
dossier=${1:?le dossier des archives est requis}
conf=${2:?le tauri.conf.json de la version précédente est requis}

command -v minisign > /dev/null || { echo "::error::minisign n'est pas installé."; exit 1; }
travail=$(mktemp -d)
trap 'rm -rf "$travail"' EXIT

# Tauri garde la clé et les signatures au format de minisign, encodées une fois de plus en base64.
if ! jq -er .plugins.updater.pubkey "$conf" | base64 -d > "$travail/cle.pub" || [ ! -s "$travail/cle.pub" ]; then
  echo "::error::Clé publique illisible dans $conf (plugins.updater.pubkey)."
  exit 1
fi

echecs=0
for f in Alpaga-macOS.app.tar.gz Alpaga-Windows-x64-setup.exe Alpaga-Windows-x64.msi Alpaga-Linux-x64.AppImage; do
  if [ ! -s "$dossier/$f" ] || [ ! -s "$dossier/$f.sig" ]; then
    echo "::error::$f : archive ou signature absente."
    echecs=1
  elif ! base64 -d < "$dossier/$f.sig" > "$travail/$f.minisig"; then
    echo "::error::$f : signature illisible."
    echecs=1
  elif ! minisign -Vm "$dossier/$f" -x "$travail/$f.minisig" -p "$travail/cle.pub"; then
    echo "::error::$f : les apps installées refuseraient cette mise à jour, sa signature ne se vérifie pas avec la clé publique de la version précédente."
    echecs=1
  else
    echo "$f : signature acceptée."
  fi
done
exit "$echecs"
