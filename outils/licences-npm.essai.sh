#!/bin/bash
# Essai de `outils/licences-npm.sh` (#1373), sur de petits fichiers de verrouillage fabriqués.
# Lancé par le job « Licences des dépendances » d'audit.yml, avant le vrai fichier.
#
#   outils/licences-npm.essai.sh
#
# Les cas : des licences permises ; GPL, AGPL et LGPL seules, sous plusieurs écritures, en
# minuscules aussi ; « OR » avec une licence permise, qui passe ; « AND », qui ne passe pas ;
# des parenthèses et la priorité de « AND » sur « OR » ; `WITH` ; un paquet de développement ;
# un paquet sans licence, `UNLICENSED` et `SEE LICENSE IN`, signalés sans échouer ; une
# expression illisible, refusée si elle cite une licence GNU ; l'ancienne forme en objet ; la
# racine et un lien, qui ne comptent pas ; des caractères de contrôle, qui n'écrivent aucune
# ligne à eux ; enfin les fichiers qui ne se lisent pas, qui doivent échouer et jamais réussir.
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/licences-npm.sh"
dossier=$(mktemp -d)
trap 'rm -rf "$dossier"' EXIT
cd "$dossier"

cas=0
echecs=0
sortie=

# verrou <fichier> <nom>=<licence en JSON>… : un fichier de verrouillage au format 3, dont
# chaque paquet est en version 1.0.0. `-` à la place de la licence : aucun champ `license`.
verrou() {
  local fichier=$1 paquets='{"":{"name":"essai","version":"0.0.0","license":"MIT"}}' paire nom licence
  shift
  for paire; do
    nom=${paire%%=*}
    licence=${paire#*=}
    if [ "$licence" = - ]; then
      paquets=$(jq -c --arg nom "node_modules/$nom" '. + {($nom): {version: "1.0.0"}}' <<< "$paquets")
    else
      paquets=$(jq -c --arg nom "node_modules/$nom" --argjson licence "$licence" \
        '. + {($nom): {version: "1.0.0", license: $licence}}' <<< "$paquets")
    fi
  done
  jq -n --argjson paquets "$paquets" \
    '{name: "essai", version: "0.0.0", lockfileVersion: 3, requires: true, packages: $paquets}' > "$fichier"
}

# attendu <nom du cas> <code attendu> <fichier> [<ligne attendue dans la sortie>…]
attendu() {
  local nom=$1 code_voulu=$2 fichier=$3 code=0 ligne
  shift 3
  cas=$((cas + 1))
  sortie=$(bash "$script" "$fichier" 2>&1) || code=$?
  if [ "$code" != "$code_voulu" ]; then
    echo "ÉCHEC, $nom : code $code, attendu $code_voulu." >&2
    echo "$sortie" >&2
    echecs=$((echecs + 1))
    return
  fi
  for ligne; do
    if ! printf '%s\n' "$sortie" | grep -q -F -x -- "$ligne"; then
      echo "ÉCHEC, $nom : « $ligne » n'est pas dans la sortie." >&2
      echo "$sortie" >&2
      echecs=$((echecs + 1))
    fi
  done
}

# absent <nom du cas> <motif> : aucune ligne de la dernière sortie ne répond au motif.
absent() {
  if printf '%s\n' "$sortie" | grep -q -E -- "$2"; then
    echo "ÉCHEC, $1 : une ligne répond à « $2 »." >&2
    echo "$sortie" >&2
    echecs=$((echecs + 1))
  fi
}

sain="Aucun paquet npm sous GPL, AGPL ou LGPL."
complet="Aucun paquet sans licence déclarée."

verrou permises.json a='"MIT"' b='"MIT"' c='"Apache-2.0"' d='"ISC"' e='"MPL-2.0"'
attendu "licences permises" 0 permises.json "5 paquet(s) npm. Licences déclarées :" \
  "     2  MIT" "     1  Apache-2.0" "$complet" "$sain"

verrou gpl.json a='"MIT"' gpl='"GPL-3.0-only"'
attendu "une GPL" 1 gpl.json "refusé : node_modules/gpl 1.0.0 : GPL-3.0-only" \
  "::error title=Licence npm refusée::1 paquet(s) npm sous GPL, AGPL ou LGPL."
absent "une GPL" "^refusé : node_modules/a "

verrou gnu.json agpl='"AGPL-3.0-or-later"' lgpl='"LGPL-2.1"' vieux='"GPL-2.0+"' libre='"GPLv3"' minuscules='"lgpl-3.0"'
attendu "AGPL, LGPL et autres écritures" 1 gnu.json \
  "refusé : node_modules/agpl 1.0.0 : AGPL-3.0-or-later" \
  "refusé : node_modules/lgpl 1.0.0 : LGPL-2.1" \
  "refusé : node_modules/vieux 1.0.0 : GPL-2.0+" \
  "refusé : node_modules/libre 1.0.0 : GPLv3" \
  "refusé : node_modules/minuscules 1.0.0 : lgpl-3.0" \
  "::error title=Licence npm refusée::5 paquet(s) npm sous GPL, AGPL ou LGPL."

# « OR » laisse le choix : le paquet se prend sous la licence permise.
verrou ou.json a='"(MIT OR GPL-3.0)"' b='"GPL-2.0-only OR MIT"' c='"LGPL-2.1-or-later OR MIT OR Apache-2.0"' d='"mit or gpl-3.0"'
attendu "OR avec une licence permise" 0 ou.json "     1  (MIT OR GPL-3.0)" "$sain"

# « AND » impose les deux.
verrou et.json a='"(MIT AND GPL-3.0)"'
attendu "AND avec une GPL" 1 et.json "refusé : node_modules/a 1.0.0 : (MIT AND GPL-3.0)"

verrou choix-gnu.json a='"GPL-2.0-only OR LGPL-2.1-only"'
attendu "OR entre deux licences GNU" 1 choix-gnu.json "refusé : node_modules/a 1.0.0 : GPL-2.0-only OR LGPL-2.1-only"

# Parenthèses, et « AND » avant « OR ».
verrou melees.json \
  a='"MIT AND (GPL-2.0 OR BSD-3-Clause)"' \
  b='"MIT OR GPL-2.0 AND LGPL-2.1"' \
  c='"(MIT OR GPL-2.0) AND (Apache-2.0 OR AGPL-3.0)"' \
  d='"((MIT))"'
attendu "expressions mêlées qui passent" 0 melees.json "$sain"

verrou melees-refusees.json a='"(MIT OR Apache-2.0) AND LGPL-3.0"' b='"MIT AND GPL-2.0 OR LGPL-2.1"' c='"MIT"'
attendu "expressions mêlées refusées" 1 melees-refusees.json \
  "refusé : node_modules/a 1.0.0 : (MIT OR Apache-2.0) AND LGPL-3.0" \
  "refusé : node_modules/b 1.0.0 : MIT AND GPL-2.0 OR LGPL-2.1" \
  "::error title=Licence npm refusée::2 paquet(s) npm sous GPL, AGPL ou LGPL."

# Une exception ne change pas la famille de la licence.
verrou avec.json a='"Apache-2.0 WITH LLVM-exception"'
attendu "WITH sur une licence permise" 0 avec.json "$sain"
verrou avec-gpl.json a='"GPL-2.0-only WITH Classpath-exception-2.0"'
attendu "WITH sur une GPL" 1 avec-gpl.json "refusé : node_modules/a 1.0.0 : GPL-2.0-only WITH Classpath-exception-2.0"

# Un paquet de développement compte aussi, et le dit.
jq '.packages["node_modules/gpl"].dev = true' gpl.json > dev.json
attendu "GPL de développement" 1 dev.json "refusé : node_modules/gpl 1.0.0 (développement) : GPL-3.0-only"

# Sans licence lisible : signalé, sans échouer.
verrou sans.json a='"MIT"' sans=- prive='"UNLICENSED"' ailleurs='"SEE LICENSE IN LICENCE.md"'
attendu "paquets sans licence" 0 sans.json \
  "::warning title=Licences npm à relire::3 paquet(s) sans licence déclarée ou lisible : à relire à la main." \
  "à relire : node_modules/sans 1.0.0 : aucune licence déclarée" \
  "à relire : node_modules/prive 1.0.0 : UNLICENSED" \
  "à relire : node_modules/ailleurs 1.0.0 : licence illisible, « SEE LICENSE IN LICENCE.md »" \
  "$sain"
absent "paquets sans licence" "^$complet\$"

# Une expression qui ne se lit pas : refusée dès qu'elle cite une licence GNU.
verrou illisibles.json a='"GNU GPL v3"' b='"(MIT OR GPL-3.0"' c='"GNU General Public License v3 or MIT"' d='"MIT OR"'
attendu "expressions illisibles" 1 illisibles.json \
  "refusé : node_modules/a 1.0.0 : GNU GPL v3" \
  "refusé : node_modules/b 1.0.0 : (MIT OR GPL-3.0" \
  "refusé : node_modules/c 1.0.0 : GNU General Public License v3 or MIT" \
  "à relire : node_modules/d 1.0.0 : licence illisible, « MIT OR »" \
  "::error title=Licence npm refusée::3 paquet(s) npm sous GPL, AGPL ou LGPL."

# L'ancienne forme en objet, et une valeur qui n'est ni un texte ni cet objet.
verrou objets.json a='{"type":"MIT","url":"https://example.org/licence"}'
attendu "licence en objet, permise" 0 objets.json "     1  MIT" "$sain"
verrou objets-gpl.json a='{"type":"GPL-2.0","url":"https://example.org/licence"}' b='["MIT","GPL-2.0"]'
attendu "licence en objet ou en liste, GPL" 1 objets-gpl.json \
  "refusé : node_modules/a 1.0.0 : GPL-2.0" \
  'refusé : node_modules/b 1.0.0 : ["MIT","GPL-2.0"]'

# La racine est le projet lui-même, et un lien renvoie à un paquet du dépôt : ni l'un ni l'autre
# n'est une dépendance.
jq '.packages[""].license = "GPL-3.0" | .packages["node_modules/lien"] = {resolved: "paquets/lien", link: true}' \
  permises.json > racine.json
attendu "racine et lien" 0 racine.json "5 paquet(s) npm. Licences déclarées :" "$complet" "$sain"

# Le fichier vient de la PR et le journal est public : un saut de ligne ou un caractère
# d'échappement dans une valeur n'écrit aucune ligne à lui, donc aucune commande pour le runner.
jq -n '{lockfileVersion: 3, packages: {
  "": {name: "essai"},
  "node_modules/pi\u001b[2Kege\n::error::faux": {version: "1.0.0\n::warning::faux", license: "MIT\n::error::faux"},
  "node_modules/gpl": {version: "1.0.0", license: "GPL-3.0\n::notice::faux"}}}' > controle.json
attendu "caractères de contrôle" 1 controle.json \
  "à relire : node_modules/pi?[2Kege?::error::faux 1.0.0?::warning::faux : licence illisible, « MIT?::error::faux »" \
  "refusé : node_modules/gpl 1.0.0 : GPL-3.0?::notice::faux"
absent "caractères de contrôle" "^[[:space:]]*::(error|warning|notice)::faux"
absent "caractères de contrôle" "$(printf '\033')"

# Ce qui ne se lit pas échoue, et autrement qu'une licence refusée.
echo '{"lockfileVersion": 1, "dependencies": {"a": {"version": "1.0.0"}}}' > format-1.json
attendu "format 1, sans table des paquets" 2 format-1.json
echo '{"lockfileVersion": 3, "packages": {"": {"name": "essai"}}}' > vide.json
attendu "aucun paquet" 2 vide.json
echo '{"lockfileVersion": 3, "packages": {' > casse.json
attendu "JSON invalide" 2 casse.json
attendu "fichier absent" 2 absent.json

if [ "$echecs" != 0 ]; then
  exit 1
fi
echo "outils/licences-npm.sh : $cas cas, comme attendu."
