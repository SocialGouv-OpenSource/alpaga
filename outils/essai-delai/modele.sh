#!/usr/bin/env bash
# Télécharge un modèle du banc, à une révision figée, et vérifie ses empreintes avant tout usage.
# Usage : modele.sh <small|base> <dossier des modèles>
# « base » se télécharge après « small ». Les empreintes de ses petits fichiers ne sont pas
# connues ici : il prend ceux de « small », déjà vérifiés. Le vocabulaire est le même, et de
# config.json le calcul ne lit que des listes de jetons (whisper.cc de CTranslate2).
set -euo pipefail
quoi=$1
dossier=$2/$1
rm -rf "$dossier"
mkdir -p "$dossier"

prendre() { # révision, fichier, empreinte
  local partiel="$dossier/$2.partiel"
  curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --retry 3 --max-time 600 \
    --output "$partiel" "https://huggingface.co/Systran/faster-whisper-$quoi/resolve/$1/$2"
  if [ "$(sha256sum < "$partiel" | cut -d ' ' -f 1)" != "$3" ]; then
    rm -f "$partiel"
    echo "ÉCHEC : l'empreinte de $quoi/$2 n'est pas celle attendue" >&2
    exit 1
  fi
  mv "$partiel" "$dossier/$2"
  echo "$quoi/$2 : empreinte vérifiée"
}

case $quoi in
  small)
    revision=536b0662742c02347bc0e980a01041f333bce120
    prendre $revision config.json b55496ac7940a7ae47d2c01eab40edfd8701feec1229d9cce3b40014383fb828
    prendre $revision tokenizer.json fb7b63191e9bb045082c79fd742a3106a12c99513ab30df4a0d47fa6cb6fd0ab
    prendre $revision vocabulary.txt 34ce3fe1c5041027b3f8d42912270993f986dbc4bb34cf27f951e34a1e453913
    prendre $revision model.bin 3e305921506d8872816023e4c273e75d2419fb89b24da97b4fe7bce14170d671
    ;;
  base)
    cp "$2/small/config.json" "$2/small/tokenizer.json" "$2/small/vocabulary.txt" "$dossier/"
    prendre ebe41f70d5b6dfa9166e2c581c45c9c0cfc57b66 model.bin d01c3014881c9c6f3133c182f3d2887eb6ca1c789a7538c5c007196857a0a6a9
    ;;
  *)
    echo "modèle inconnu : $quoi" >&2
    exit 2
    ;;
esac
