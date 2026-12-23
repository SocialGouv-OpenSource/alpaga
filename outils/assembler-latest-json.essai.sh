#!/usr/bin/env bash
# Essai de `outils/assembler-latest-json.sh` et de `outils/verifier-latest-json.sh` (#908) : ce
# que l'un écrit, l'autre l'accepte ; un latest.json faux est refusé, pour la bonne raison.
# Lancé par le workflow « Essais de la publication ».
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
cd "$D"

base=https://example.org/v1.2.3
mac=Alpaga-macOS.app.tar.gz exe=Alpaga-Windows-x64-setup.exe
msi=Alpaga-Windows-x64.msi img=Alpaga-Linux-x64.AppImage

# Une signature comme celle de Tauri, sans valeur : seul son commentaire est lu ici. La vraie
# vérification est l'affaire de verifier-signatures.sh.
signer() { # signer <fichier> <champ de version>
  printf 'untrusted comment: essai\nsignature-de-%s\ntrusted comment: timestamp:1\tfile:%s%s\nglobale\n' "$1" "$1" "$2" |
    base64 | tr -d '\n' > "v/$1.sig"
}
preparer() { # une version neuve, où tout est bon
  local f
  rm -rf v && mkdir v
  for f in "$mac" "$exe" "$msi" "$img"; do
    echo "contenu de $f" > "v/$f"
    signer "$f" "$(printf '\tversion:1.2.3')"
  done
  "$ici/assembler-latest-json.sh" v1.2.3 "$base" v > latest.json
  mv latest.json v/latest.json
}
changer() { jq "$1" v/latest.json > autre.json && mv autre.json v/latest.json; }
accepte() { # accepte <titre>
  if ! sortie=$("$ici/verifier-latest-json.sh" v1.2.3 "$base" v 2>&1); then echo "ÉCHEC ($1) : refusé"; echo "$sortie"; exit 1; fi
  echo "bon : $1"
}
refuse() { # refuse <titre> <texte attendu>
  if sortie=$("$ici/verifier-latest-json.sh" v1.2.3 "$base" v 2>&1); then echo "ÉCHEC ($1) : accepté"; echo "$sortie"; exit 1; fi
  if ! grep -qF -- "$2" <<< "$sortie"; then echo "ÉCHEC ($1) : « $2 » attendu"; echo "$sortie"; exit 1; fi
  echo "bon : $1"
}
attendre() { # attendre <filtre jq> <valeur>
  local lu; lu=$(jq -r "$1" v/latest.json)
  if [ "$lu" != "$2" ]; then echo "ÉCHEC : $1 vaut « $lu », « $2 » attendu"; exit 1; fi
}

# Ce que le script écrit.
preparer
attendre .version 1.2.3
attendre '.platforms | length' 9
attendre '.platforms["darwin-aarch64"].url' "$base/$mac"
attendre '.platforms["darwin-x86_64"].url' "$base/$mac"
attendre '.platforms["windows-x86_64"].url' "$base/$exe"
attendre '.platforms["windows-x86_64-msi"].url' "$base/$msi"
attendre '.platforms["linux-x86_64"].url' "$base/$img"
attendre '.platforms["linux-x86_64"].signature' "$(cat "v/$img.sig")"
accepte "latest.json assemblé par le script"

rm "v/$msi.sig"
if "$ici/assembler-latest-json.sh" v1.2.3 "$base" v > /dev/null 2>&1; then echo "ÉCHEC : assemblé sans la signature du .msi"; exit 1; fi
echo "bon : pas d'assemblage sans une signature"

# Ce que le contrôle refuse.
preparer && changer '.version = "1.2.2"'
refuse "version d'un autre tag" "la version est « 1.2.2 », le tag est v1.2.3"
preparer && mv "v/$exe" v/Alpaga-setup.exe
refuse "installateur renommé" "windows-x86_64 : « $exe » n'est pas joint à la version"
preparer && changer '.platforms["linux-x86_64"].url |= sub("v1.2.3"; "v1.2.2")'
refuse "adresse d'une autre version" "linux-x86_64 : l'adresse"
preparer && changer 'del(.platforms["darwin-x86_64"].url)'
refuse "adresse vide" "darwin-x86_64 : l'adresse"
preparer && changer 'del(.platforms["darwin-aarch64"])'
refuse "plateforme absente" "la plateforme darwin-aarch64 manque"
preparer && changer '.platforms["windows-x86_64-msi"].signature = .platforms["windows-x86_64"].signature'
refuse "signature d'un autre fichier" "windows-x86_64-msi : la signature n'est pas celle de « $msi »"
for cas in "1.2.2|$(printf '\tversion:1.2.2')" "(aucune)|"; do
  preparer && signer "$exe" "${cas#*|}" && changer ".platforms[\"windows-x86_64\"].signature = \"$(cat "v/$exe.sig")\" | .platforms[\"windows-x86_64-nsis\"].signature = \"$(cat "v/$exe.sig")\""
  refuse "archive signée pour la version ${cas%%|*}" "windows-x86_64 : « $exe » est signé pour la version « ${cas%%|*} », pas pour 1.2.3"
done
preparer && echo '{' > v/latest.json
refuse "JSON illisible" "absent ou illisible"
rm v/latest.json
refuse "pas de latest.json" "absent ou illisible"
echo "Tous les essais sont bons."
