#!/usr/bin/env bash
# verifier-adr.sh [dossier] : refuse deux décisions d'architecture au même numéro, et tout ADR
# absent de la liste du README (#1321, suite de #1314). Deux équipes qui écrivent un ADR en même
# temps peuvent prendre le même numéro : leurs fichiers ont des noms différents, git ne voit rien.
# Lancé par « npm run verifier » (outils/verifier.sh) et par le job « Fichiers changés »
# (checks.yml), donc sur chaque PR et dans la file de fusion.
#
# Un ADR est un fichier « NNNN-titre.md » de docs/adr. Le modèle « 0000-modele.md » n'en est pas un :
# il n'a pas de ligne dans la liste. La liste est le tableau de docs/adr/README.md, où chaque ADR
# est un lien vers son fichier.
set -euo pipefail

dossier=${1:-"$(git rev-parse --show-toplevel)/docs/adr"}
readme="$dossier/README.md"
echec=0

shopt -s nullglob
# Une ligne « numéro fichier » par ADR, le modèle 0000 mis à part.
lignes=""
for chemin in "$dossier"/[0-9][0-9][0-9][0-9]-*.md; do
  fichier=${chemin##*/}
  numero=${fichier%%-*}
  [ "$numero" = 0000 ] && continue
  lignes="$lignes$numero $fichier"$'\n'
done

# Un numéro porté par plusieurs fichiers : le défaut que le mode d'emploi ne peut qu'empêcher à la
# main.
for numero in $(printf '%s' "$lignes" | awk 'NF {print $1}' | sort | uniq -d); do
  coupables=$(printf '%s' "$lignes" | awk -v n="$numero" '$1 == n {print $2}' | paste -sd, - | sed 's/,/, /g')
  echo "ADR : le numéro $numero est pris par plusieurs fichiers ($coupables). Changez-en le numéro (docs/adr/README.md dit comment)." >&2
  echec=1
done

# Chaque ADR a sa ligne dans la liste : un lien « (NNNN-titre.md) » dans le README.
while read -r numero fichier; do
  [ -n "$fichier" ] || continue
  if ! grep -qF -- "]($fichier)" "$readme"; then
    echo "ADR : « $fichier » n'est pas dans la liste de docs/adr/README.md. Ajoutez-y sa ligne." >&2
    echec=1
  fi
done <<< "$lignes"

exit "$echec"
