#!/bin/bash
# L'index des commandes, Taskfile.yml, ne mène qu'à des scripts du dépôt (ADR 0010) : la CI n'appelle
# jamais go-task, et une commande écrite seulement dans l'index ne serait vérifiée par personne.
# Lancé par le workflow « Essais de la publication », sans go-task.
#
#   outils/taskfile.essai.sh
#
# Seules les formes connues passent : tout autre réglage de go-task (deps, vars, sh, includes, une
# commande sur plusieurs lignes…) est refusé, car il pourrait porter une commande.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

controler() { # un Taskfile ; écrit chaque écart, et échoue s'il y en a un
  local ligne tache="" decrite=oui nb=0 ecarts=0 cible
  ecart() { echo "$1"; ecarts=$((ecarts + 1)); }
  finie() { [ "$decrite" = oui ] || ecart "« $tache » n'a pas de description."; }
  while IFS= read -r ligne || [ -n "$ligne" ]; do
    if [[ $ligne =~ ^[[:space:]]*(#.*)?$ || $ligne == 'version: "3"' || $ligne == tasks: ]]; then continue
    elif [[ $ligne =~ ^\ \ ([a-z][a-z:-]*):$ ]]; then
      finie
      tache=${BASH_REMATCH[1]} decrite=non nb=$((nb + 1))
      if [ "$tache" = default ]; then decrite=oui; fi
    elif [[ $ligne =~ ^\ \ \ \ desc:\ [^\|\>] ]]; then decrite=oui
    elif [[ $ligne == '    cmds:' || $ligne == '    silent: true' ]]; then continue
    elif [ "$tache" = default ] && [ "$ligne" = '      - task --list --sort none' ]; then continue
    elif [[ $ligne =~ ^\ {6}-\ bash\ (outils/[a-z-]+\.sh)(\ [A-Za-z/.-]+)*(\ \{\{\.CLI_ARGS\}\})?$ ]]; then
      cible=${BASH_REMATCH[1]}
      [ -f "$cible" ] || ecart "« $tache » appelle $cible, qui n'existe pas."
    elif [[ $ligne =~ ^\ {6}-\ npm\ run\ ([a-z:]+)(\ [a-z]+)*$ ]]; then
      cible=${BASH_REMATCH[1]}
      jq -e --arg s "$cible" '.scripts | has($s)' package.json > /dev/null ||
        ecart "« $tache » appelle « npm run $cible », absent de package.json."
    else ecart "« $tache » : ligne refusée, une commande appelle un script de outils/ ou de package.json : $ligne"
    fi
  done < "$1"
  finie
  [ "$nb" -gt 1 ] || ecart "Aucune tâche lue."
  [ "$ecarts" = 0 ]
}

D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
echecs=0
refuse() { # titre, texte attendu ; la fin du Taskfile à refuser sur l'entrée standard
  { printf 'version: "3"\ntasks:\n  bonne:\n    desc: Une tâche\n    cmds:\n      - bash outils/verifier.sh\n'; cat; } > "$D/Taskfile.yml"
  local sortie code=0
  sortie=$(controler "$D/Taskfile.yml") || code=$?
  if [ "$code" != 0 ] && [ "$(wc -l <<< "$sortie")" = 1 ] && [[ $sortie == *"$2"* ]]; then echo "ok  refusé : $1"
  else echo "ÉCHEC  $1 (code $code) : $sortie"; echecs=$((echecs + 1)); fi
}
refuse "un script absent" "outils/absent.sh, qui n'existe pas" <<< $'  t:\n    desc: x\n    cmds:\n      - bash outils/absent.sh'
refuse "un script npm absent" "absent de package.json" <<< $'  t:\n    desc: x\n    cmds:\n      - npm run absent'
refuse "une commande propre à l'index" "ligne refusée" <<< $'  t:\n    desc: x\n    cmds:\n      - cargo audit'
refuse "une commande à la suite d'un script" "ligne refusée" <<< $'  t:\n    desc: x\n    cmds:\n      - bash outils/verifier.sh tui && cargo doc'
refuse "une commande sur plusieurs lignes" "ligne refusée" <<< $'  t:\n    desc: x\n    cmds:\n      - |'
refuse "un réglage inconnu" "ligne refusée" <<< $'  t:\n    desc: x\n    deps: [bonne]'
refuse "une tâche sans description" "n'a pas de description" <<< $'  t:\n    cmds:\n      - bash outils/verifier.sh'

if ecarts=$(controler Taskfile.yml); then echo "ok  Taskfile.yml"
else printf 'ÉCHEC  Taskfile.yml :\n%s\n' "$ecarts"; echecs=$((echecs + 1)); fi
[ "$echecs" = 0 ]
