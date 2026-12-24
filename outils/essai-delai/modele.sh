#!/usr/bin/env bash
# Télécharge le modèle du banc (Whisper « small », licence MIT), à une révision figée, et
# vérifie ses empreintes avant tout usage. Usage : modele.sh <dossier du modèle>
set -euo pipefail
dossier=$1
rm -rf "$dossier"
mkdir -p "$dossier"

prendre() { # fichier, empreinte
  local partiel="$dossier/$1.partiel"
  curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --retry 5 --retry-all-errors --max-time 300 \
    --output "$partiel" "https://huggingface.co/Systran/faster-whisper-small/resolve/536b0662742c02347bc0e980a01041f333bce120/$1"
  if [ "$(sha256sum < "$partiel" | cut -d ' ' -f 1)" != "$2" ]; then
    rm -f "$partiel"
    echo "ÉCHEC : l'empreinte de $1 n'est pas celle attendue" >&2
    exit 1
  fi
  mv "$partiel" "$dossier/$1"
  echo "$1 : empreinte vérifiée"
}

prendre config.json b55496ac7940a7ae47d2c01eab40edfd8701feec1229d9cce3b40014383fb828
prendre tokenizer.json fb7b63191e9bb045082c79fd742a3106a12c99513ab30df4a0d47fa6cb6fd0ab
prendre vocabulary.txt 34ce3fe1c5041027b3f8d42912270993f986dbc4bb34cf27f951e34a1e453913
prendre model.bin 3e305921506d8872816023e4c273e75d2419fb89b24da97b4fe7bce14170d671
