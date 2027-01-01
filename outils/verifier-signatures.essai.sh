#!/usr/bin/env bash
# Essai de `outils/verifier-signatures.sh` (#907), avec des clés jetables. Il faut minisign.
# Lancé par le workflow « Essais de la publication ».
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/verifier-signatures.sh
# Même règle que l'essai des contenus interdits : sauté sur un poste sans l'outil, jamais dans la CI.
if ! command -v minisign > /dev/null; then
  if [ -n "${CI:-}" ]; then echo "minisign manque : l'essai ne peut pas tourner." >&2; exit 1; fi
  echo "minisign n'est pas installé : essai des signatures sauté." >&2
  exit 0
fi
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
cd "$D"

coder() { base64 < "$1" | tr -d '\n'; }
for cle in bonne autre; do
  minisign -G -W -p "$cle.pub" -s "$cle.key" > /dev/null
  jq -n --arg c "$(coder "$cle.pub")" '{plugins: {updater: {pubkey: $c}}}' > "$cle.json"
done
echo '{}' > sans-cle.json

mac=Alpaga-macOS.app.tar.gz exe=Alpaga-Windows-x64-setup.exe
msi=Alpaga-Windows-x64.msi img=Alpaga-Linux-x64.AppImage
signer() { # signer <clé> <fichier>
  minisign -S -W -s "$1.key" -m "$2" -x brut.minisig > /dev/null
  coder brut.minisig > "$2.sig"
}
preparer() { # un dossier neuf, où tout est bon
  local f
  rm -rf v && mkdir v
  for f in "$mac" "$exe" "$msi" "$img"; do
    echo "contenu de $f" > "v/$f"
    signer bonne "v/$f"
  done
}
accepte() { # accepte <titre> <conf>
  if ! sortie=$("$script" v "$2" 2>&1); then echo "ÉCHEC ($1) : refusé"; echo "$sortie"; exit 1; fi
  echo "bon : $1"
}
refuse() { # refuse <titre> <conf> <texte attendu>
  if sortie=$("$script" v "$2" 2>&1); then echo "ÉCHEC ($1) : accepté"; echo "$sortie"; exit 1; fi
  if ! grep -qF -- "$3" <<< "$sortie"; then echo "ÉCHEC ($1) : « $3 » attendu"; echo "$sortie"; exit 1; fi
  echo "bon : $1"
}

preparer
accepte "quatre archives bien signées" bonne.json
refuse "clé publique changée depuis la version précédente" autre.json "::error::$mac : les apps installées refuseraient"
refuse "pas de clé publique" sans-cle.json "Clé publique illisible"
for f in "$mac" "$exe" "$msi" "$img"; do
  preparer && signer autre "v/$f"
  refuse "$f signé par une autre clé" bonne.json "::error::$f : les apps installées refuseraient"
  preparer && echo "un octet de plus" >> "v/$f"
  refuse "$f modifié après sa signature" bonne.json "::error::$f : les apps installées refuseraient"
  preparer && rm "v/$f.sig"
  refuse "$f sans signature" bonne.json "::error::$f : archive ou signature absente"
done
preparer && cp "v/$exe.sig" "v/$msi.sig"
refuse "signature d'une autre archive" bonne.json "::error::$msi : les apps installées refuseraient"
echo "Tous les essais sont bons."
