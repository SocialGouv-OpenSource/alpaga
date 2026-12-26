#!/usr/bin/env bash
# veille-mac.sh <clé>=<nom du job>=<étape qui juge>… : suit les jobs de ce lancement confiés au Mac de
# l'utilisateur, pour que la file ne reste jamais bloquée par un Mac qui s'endort (checks.yml,
# « veille-mac »). GitHub ne sait pas déplacer un job : celui qui attend une machine l'attendrait
# un jour entier.
#
# Rend la main quand chaque job est réglé :
# - réussi ou sauté : rien à faire ;
# - échoué à l'étape qui juge le code (clippy, les essais) : ce script échoue aussi, et la
#   synthèse avec lui ;
# - échoué ailleurs (copie du dépôt, téléchargements, machine perdue) : le code n'a pas été jugé.
#   Le même job part chez GitHub, comme ci-dessous, et c'est son résultat qui compte (#1364) ;
# - sans machine depuis SANS_MACHINE secondes, ou en cours depuis EN_COURS secondes : écrit
#   « <clé>=oui » dans GITHUB_OUTPUT, et le même job part chez GitHub ;
# - annulé : sur main, un commit plus récent l'a sans doute remplacé, un avertissement le dit ;
#   ailleurs, chez GitHub.
# Une réponse illisible de GitHub n'arrête rien : les délais, eux, courent toujours.
#
# Lit : DEPOT, LANCEMENT (github.run_id), EVENEMENT (github.event_name), GH_TOKEN.
set -euo pipefail

: "${DEPOT:?}" "${LANCEMENT:?}" "${EVENEMENT:?}"
sans_machine=${SANS_MACHINE:-600}
en_cours=${EN_COURS:-480}
pause=${PAUSE:-20}
sortie=${GITHUB_OUTPUT:-/dev/stdout}
resume=${GITHUB_STEP_SUMMARY:-/dev/null}
[ $# -gt 0 ] || { echo "Usage : $0 <clé>=<nom du job>=<étape qui juge>…" >&2; exit 2; }

depart=$SECONDS
echec=0
restants=("$@")
vus=" " # « clé:seconde » du premier passage en cours

basculer() { # <clé> <nom> <raison>
  echo "$1=oui" >> "$sortie"
  echo "::warning title=Mac de l'utilisateur::« $2 » repart chez GitHub : $3."
  echo "« $2 » repart chez GitHub : $3." >> "$resume"
}

while :; do
  etats=$(gh api "repos/$DEPOT/actions/runs/$LANCEMENT/jobs?per_page=100" \
    -q '.jobs[] | "\(.name)\t\(.status)\t\(.conclusion)\t|\([.steps[]? | select(.conclusion == "failure") | .name] | join("|"))|"' 2>/dev/null) || etats=""
  suite=()
  for element in "${restants[@]}"; do
    cle=${element%%=*}; nom=${element#*=}; juge=${nom#*=}; nom=${nom%%=*}
    etat=$(awk -F'\t' -v n="$nom" '$1 == n { print $2 " " $3; exit }' <<< "$etats")
    ratees=$(awk -F'\t' -v n="$nom" '$1 == n { print $4; exit }' <<< "$etats") # « |étape|étape| »
    # Déjà vu en cours : une réponse illisible ne le remet pas en attente.
    if [ -z "$etat" ]; then case "$vus" in *" $cle:"*) etat="in_progress null" ;; esac; fi
    case "$etat" in
      "completed success" | "completed skipped") echo "« $nom » : ${etat#completed }" ;;
      "completed cancelled")
        if [ "$EVENEMENT" = push ]; then
          echo "::warning title=Mac de l'utilisateur::« $nom » annulé, sans doute remplacé par un commit plus récent : rien n'a été vérifié ici."
        else basculer "$cle" "$nom" "annulé sur le Mac de l'utilisateur"; fi ;;
      "completed failure")
        case "$ratees" in
          *"|$juge|"*) echo "::error::« $nom » a échoué sur le Mac de l'utilisateur, à l'étape « $juge »."; echec=1 ;;
          *)
            ratees=${ratees#|}; ratees=${ratees%|}
            basculer "$cle" "$nom" "arrêté sur le Mac de l'utilisateur avant d'avoir jugé le code (étape en échec : ${ratees:-aucune})" ;;
        esac ;;
      completed*) echo "::error::« $nom » a échoué sur le Mac de l'utilisateur (${etat#completed })."; echec=1 ;;
      in_progress*)
        case "$vus" in *" $cle:"*) ;; *) vus="$vus$cle:$SECONDS " ;; esac
        debut=${vus#*" $cle:"}; debut=${debut%% *}
        if [ $((SECONDS - debut)) -ge "$en_cours" ]; then
          basculer "$cle" "$nom" "commencé sur le Mac de l'utilisateur il y a ${en_cours} s, et pas fini"
        else suite+=("$element"); fi ;;
      *) # en attente d'une machine, pas encore créé, ou réponse illisible
        if [ $((SECONDS - depart)) -ge "$sans_machine" ]; then
          basculer "$cle" "$nom" "toujours pas commencé sur le Mac de l'utilisateur après ${sans_machine} s"
        else suite+=("$element"); fi ;;
    esac
  done
  [ ${#suite[@]} -gt 0 ] || break
  restants=("${suite[@]}")
  sleep "$pause"
done
exit "$echec"
