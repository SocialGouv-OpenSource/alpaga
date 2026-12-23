#!/usr/bin/env bash
# Écrit sur la sortie standard le latest.json du greffon de mise à jour de Tauri (#598).
# Usage : assembler-latest-json.sh <tag vX.Y.Z> <adresse du dossier des fichiers> <dossier>
# Le dossier contient les fichiers sous leurs noms stables et leurs .sig (build.yml, job
# « publication »). Un système sans entrée dans `platforms` ne se met pas à jour.
set -euo pipefail
tag=${1:?le tag est requis}
base=${2:?l adresse des fichiers est requise}
dossier=${3:?le dossier est requis}

sig() { tr -d '\n' < "$dossier/$1.sig"; }
mac=Alpaga-macOS.app.tar.gz
exe=Alpaga-Windows-x64-setup.exe
msi=Alpaga-Windows-x64.msi
img=Alpaga-Linux-x64.AppImage

# Sans ce contrôle, une signature absente donnerait une signature vide, sans erreur : bash ne
# s'arrête pas sur un échec dans les arguments d'une commande.
for f in "$mac" "$exe" "$msi" "$img"; do
  if [ ! -s "$dossier/$f.sig" ]; then
    echo "::error::latest.json ne s'assemble pas : $f.sig est absent ou vide." >&2
    exit 1
  fi
done

jq -n \
  --arg version "${tag#v}" \
  --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg base "$base" \
  --arg mac "$mac" --arg macsig "$(sig $mac)" \
  --arg exe "$exe" --arg exesig "$(sig $exe)" \
  --arg msi "$msi" --arg msisig "$(sig $msi)" \
  --arg img "$img" --arg imgsig "$(sig $img)" \
  '
  def p($f; $s): {signature: $s, url: ($base + "/" + $f)};
  {
    version: $version,
    notes: "Version \($version) d’Alpaga.",
    pub_date: $date,
    platforms: {
      "darwin-aarch64": p($mac; $macsig),
      "darwin-aarch64-app": p($mac; $macsig),
      "darwin-x86_64": p($mac; $macsig),
      "darwin-x86_64-app": p($mac; $macsig),
      "windows-x86_64": p($exe; $exesig),
      "windows-x86_64-nsis": p($exe; $exesig),
      "windows-x86_64-msi": p($msi; $msisig),
      "linux-x86_64": p($img; $imgsig),
      "linux-x86_64-appimage": p($img; $imgsig)
    }
  }'
