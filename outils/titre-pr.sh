#!/usr/bin/env bash
# Contrôle du titre d'une PR (ADR 0009) : « type(zone): phrase (#N) ».
#
#   outils/titre-pr.sh TITRE [OUVERTE_LE]
#
# OUVERTE_LE est la date d'ouverture de la PR, comme GitHub l'écrit (2026-12-28T21:19:36Z) : une PR
# ouverte avant la règle garde son titre.
# Code 0 si le titre convient, 1 sinon, avec ce qui ne va pas. Seule la forme se contrôle : ni le
# choix du type, ni la langue. Le numéro n'est pas exigé : GitHub ajoute celui de la PR à la
# fusion, et les PR de Dependabot n'ont pas de ticket.
# Lancé par .github/workflows/titre.yml, depuis la copie de main. Essai : outils/titre-pr.essai.sh.
set -euo pipefail
export LC_ALL=C # [a-z] ne prend ainsi ni majuscule ni lettre accentuée

[ $# -ge 1 ] || { echo "Usage : outils/titre-pr.sh TITRE [OUVERTE_LE]" >&2; exit 2; }
titre=${1//[$'\r\n']/ }
ouverte=${2:-}

regle_le=2026-12-28T21:19:36Z # la fusion de l'ADR 0009
types='feat|fix|docs|test|refactor|perf|build|ci|chore|revert'
zone='[a-z0-9]([a-z0-9 ,/._-]*[a-z0-9])?'

# Derrière un mot : au début d'une ligne, un titre qui commence par « :: » serait une commande pour GitHub.
echo "Titre : $titre"

# Deux titres sont écrits par des outils : la PR de version, et le retour arrière de GitHub.
version='^Version [0-9]+\.[0-9]+\.[0-9]+$'
retour='^Revert ".+"'
if [[ $titre =~ $version || $titre =~ $retour ]]; then
  echo "Titre écrit par un outil : accepté."
  exit 0
fi

forme="^($types)\\($zone\\)!?: [^ ]"
if [[ $titre =~ $forme ]]; then
  echo "Titre au bon format."
  exit 0
fi

if [ -n "$ouverte" ] && [[ $ouverte < $regle_le ]]; then
  echo "PR ouverte avant la règle : elle garde son titre."
  exit 0
fi

# La première chose qui manque, dans l'ordre du titre.
if [[ $titre =~ ^($types)\($zone\)!?\ +: ]]; then
  cause="Pas d'espace avant les deux-points."
elif [[ $titre =~ ^($types)\($zone\)!?: ]]; then
  cause="Il faut une espace, puis la phrase, après les deux-points."
elif [[ $titre =~ ^($types)\($zone\) ]]; then
  cause="Il manque les deux-points juste après la zone."
elif [[ $titre =~ ^($types)\( ]]; then
  cause="La zone s'écrit en minuscules, sans accent, entre parenthèses."
elif [[ $titre =~ ^($types)!?\ *: ]]; then
  cause="Il manque la zone, entre parenthèses, après le type."
elif [[ $titre =~ ^[A-Za-z]+(\(.*\))?!?: ]]; then
  cause="« ${BASH_REMATCH[0]%%[(!:]*} » n'est pas un type connu."
else
  cause="Le titre ne commence pas par un type."
fi

cat <<FIN_AIDE
$cause

La forme attendue : type(zone): phrase (#N)
Par exemple :       fix(recherche): le focus revient dans le champ (#123)

- type : ${types//|/, }
- zone : la partie de l'app ou du dépôt, en minuscules et sans accent
- phrase : en français
- N : le numéro du ticket
Une rupture prend un « ! » avant les deux-points.
Corriger le titre suffit : ce contrôle se relance seul. Détails : CONTRIBUTING.md, « Une PR ».
FIN_AIDE
exit 1
