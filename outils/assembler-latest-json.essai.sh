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
app_mac() { # app_mac <contenu de Info.plist> : l'archive de l'app Mac, avec un cadre embarqué
  rm -rf app && mkdir -p app/Alpaga.app/Contents/Frameworks/Autre.app/Contents
  plist 10.11 > app/Alpaga.app/Contents/Frameworks/Autre.app/Contents/Info.plist
  printf '%s\n' "$1" > app/Alpaga.app/Contents/Info.plist
  tar -czf "v/$mac" -C app Alpaga.app
}
plist() { # plist <macOS minimal>
  printf '<?xml version="1.0" encoding="UTF-8"?>\n<plist version="1.0"><dict><key>LSMinimumSystemVersion</key><string>%s</string></dict></plist>\n' "$1"
}
preparer() { # une version neuve, où tout est bon
  local f
  rm -rf v && mkdir v
  for f in "$mac" "$exe" "$msi" "$img"; do
    echo "contenu de $f" > "v/$f"
    signer "$f" "$(printf '\tversion:1.2.3')"
  done
  app_mac "$(plist 13.0)"
  "$ici/assembler-latest-json.sh" v1.2.3 "$base" v journal.md > latest.json
  mv latest.json v/latest.json
}
# Un journal de la forme de CHANGELOG.md.
cat > journal.md << 'FIN'
# Notes de version

<!--
Pour les contributeurs : ce mot ne part pas.
-->

## À venir

- Pas encore publié.

## 1.2.3 — 3 janvier 2027

- **Canaux.** La nouveauté de la 1.2.3. <!-- #123 -->

## 1.2.2 — 2 janvier 2027 (non publiée)

- Ses nouveautés sont dans la 1.2.3.

## 1.2.1 — 1 janvier 2027

Un paragraphe, avec des « guillemets » et un \ isolé.

- **Messages.** La nouveauté de la 1.2.1.
FIN
assembler() { # assembler <version> [journal] : les notes écrites
  "$ici/assembler-latest-json.sh" "v$1" "$base" v ${2+"$2"} | jq -r .notes
}
egal() { # egal <titre> <obtenu> <attendu>
  if [ "$2" != "$3" ]; then echo "ÉCHEC ($1) : « $3 » attendu, obtenu :"; echo "$2"; exit 1; fi
  echo "bon : $1"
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
attendre .minimumMacOS 13.0
attendre '.platforms | length' 9
attendre '.platforms["darwin-aarch64"].url' "$base/$mac"
attendre '.platforms["darwin-x86_64"].url' "$base/$mac"
attendre '.platforms["windows-x86_64"].url' "$base/$exe"
attendre '.platforms["windows-x86_64-msi"].url' "$base/$msi"
attendre '.platforms["linux-x86_64"].url' "$base/$img"
attendre '.platforms["linux-x86_64"].signature' "$(cat "v/$img.sig")"
accepte "latest.json assemblé par le script"

# Les notes (#1340).
preparer
egal "les sections publiées, sans « À venir » ni le mot aux contributeurs" "$(assembler 1.2.3 journal.md)" "## 1.2.3 — 3 janvier 2027

- **Canaux.** La nouveauté de la 1.2.3.

## 1.2.1 — 1 janvier 2027

Un paragraphe, avec des « guillemets » et un \\ isolé.

- **Messages.** La nouveauté de la 1.2.1."
egal "rien de plus récent que la version publiée" "$(assembler 1.2.1 journal.md | head -1)" "## 1.2.1 — 1 janvier 2027"
egal "section absente : la phrase seule" "$(assembler 1.2.4 journal.md)" "Version 1.2.4 d’Alpaga."
egal "version dite non publiée : la phrase seule" "$(assembler 1.2.2 journal.md)" "Version 1.2.2 d’Alpaga."
egal "pas de journal : la publication n'échoue pas" "$(assembler 1.2.3 absent.md 2> /dev/null)" "Version 1.2.3 d’Alpaga."
# Deux mille versions : les plus récentes seulement, entières.
for i in $(seq 2000 -1 1); do printf '## 1.0.%s — 1 janvier 2027\n\n- La nouveauté numéro %s, à répéter.\n\n' "$i" "$i"; done > long.md
assembler 1.0.2000 long.md > notes.md
taille=$(wc -c < notes.md)
if [ "$taille" -gt 30001 ] || [ "$taille" -lt 29000 ]; then echo "ÉCHEC : $taille octets de notes"; exit 1; fi
egal "notes bornées : la plus récente en tête" "$(head -1 notes.md)" "## 1.0.2000 — 1 janvier 2027"
egal "notes bornées : la dernière section est entière" "$(tail -1 notes.md | sed 's/[0-9][0-9]*/N/')" "- La nouveauté numéro N, à répéter."
{ printf '## 1.0.1 — 1 janvier 2027\n\n- '; head -c 40000 /dev/zero | tr '\0' a; printf '\n'; } > enorme.md
egal "une section trop grosse à elle seule : la phrase seule" "$(assembler 1.0.1 enorme.md)" "Version 1.0.1 d’Alpaga."
# Le vrai journal, à sa place par défaut.
derniere=$(sed -n 's/^## \([0-9][0-9.]*\) — [^(]*$/\1/p' "$ici/../CHANGELOG.md" 2> /dev/null | head -1)
if [ -n "$derniere" ]; then
  egal "CHANGELOG.md, lu sans le nommer" "$(assembler "$derniere" | head -1 | cut -d' ' -f1,2)" "## $derniere"
fi

# Le macOS minimal (#1431) : sans lui, pas d'assemblage, et le message dit le fichier et la clé.
sans_macos() { # sans_macos <titre> <texte attendu>
  if sortie=$("$ici/assembler-latest-json.sh" v1.2.3 "$base" v journal.md 2>&1); then echo "ÉCHEC ($1) : assemblé"; exit 1; fi
  for texte in "$mac" LSMinimumSystemVersion "$2"; do
    grep -qF -- "$texte" <<< "$sortie" || { echo "ÉCHEC ($1) : « $texte » attendu"; echo "$sortie"; exit 1; }
  done
  echo "bon : $1"
}
preparer && echo "pas une archive" > "v/$mac"
sans_macos "archive du Mac illisible" "archive illisible"
preparer && head -c 60 "v/$mac" > coupee && mv coupee "v/$mac"
sans_macos "archive du Mac coupée" "archive illisible"
preparer && app_mac "pas un plist"
sans_macos "Info.plist illisible" "Info.plist illisible"
preparer && app_mac '<plist version="1.0"><dict></dict></plist>'
sans_macos "clé absente de l'app" "vaut « None »"
preparer && app_mac "$(plist "macOS 13")"
sans_macos "numéro illisible dans l'app" "vaut « macOS 13 »"

# Un avertissement de Python, sur sa sortie d'erreur, n'entre pas dans la valeur et n'arrête rien.
mkdir faux
printf '#!/bin/sh\necho "DeprecationWarning: essai" >&2\nexec "%s" "$@"\n' "$(command -v python3)" > faux/python3
chmod +x faux/python3
avant=$PATH; PATH=$D/faux:$PATH
preparer 2> avertissements
grep -q DeprecationWarning avertissements || { echo "ÉCHEC : le faux python3 n'a pas servi"; exit 1; }
attendre .minimumMacOS 13.0
accepte "avertissement de Python : la valeur reste juste"
PATH=$avant

preparer
rm "v/$msi.sig"
if "$ici/assembler-latest-json.sh" v1.2.3 "$base" v journal.md > /dev/null 2>&1; then echo "ÉCHEC : assemblé sans la signature du .msi"; exit 1; fi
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
preparer && changer 'del(.minimumMacOS)'
refuse "macOS minimal absent" "la clé minimumMacOS manque"
preparer && changer '.minimumMacOS = "macOS 13"'
refuse "macOS minimal illisible" "la clé minimumMacOS vaut « macOS 13 »"
preparer && changer '.minimumMacOS = "12.0"'
refuse "macOS minimal d'une autre app" "vaut « 12.0 », l'app Mac jointe demande « 13.0 »"
preparer && echo présent > "v/$mac"
refuse "app Mac illisible" "$mac : archive illisible"
if ! sortie=$("$ici/verifier-latest-json.sh" --sans-archives v1.2.3 "$base" v 2>&1); then echo "ÉCHEC (sans les archives) : refusé"; echo "$sortie"; exit 1; fi
echo "bon : sans les archives, leur contenu n'est pas lu"
# Les versions jusqu'à la 0.4.28 n'ont pas ce champ.
for cas in 0.4.9 0.4.28 0.4.29 0.5.0; do
  preparer
  for f in "$mac" "$exe" "$msi" "$img"; do signer "$f" "$(printf '\tversion:%s' "$cas")"; done
  "$ici/assembler-latest-json.sh" "v$cas" "$base" v journal.md | jq 'del(.minimumMacOS)' > autre.json && mv autre.json v/latest.json
  if "$ici/verifier-latest-json.sh" "v$cas" "$base" v > /dev/null 2>&1; then lu=accepté; else lu=refusé; fi
  case "$cas" in 0.4.9 | 0.4.28) voulu=accepté ;; *) voulu=refusé ;; esac
  egal "sans macOS minimal, $cas" "$lu" "$voulu"
done
preparer && echo '{' > v/latest.json
refuse "JSON illisible" "absent ou illisible"
rm v/latest.json
refuse "pas de latest.json" "absent ou illisible"
echo "Tous les essais sont bons."
