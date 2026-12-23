#!/bin/bash
# Écran de secours (#1186) sur l'app construite (#1189), Mac et Linux : ce code tourne à chaque
# ouverture, chez tout le monde. L'app est lancée comme par un agent, sans variable d'essai ; le
# journal dit si le moteur est lancé, et la note ce que ce lancement a compté
# (`src-tauri/src/launches.rs`).
#
#   1. trois ouvertures fermées normalement : le moteur est lancé à chaque fois ;
#   2. deux ouvertures arrêtées de force, puis une troisième : le moteur attend ;
#   3. « Ouvrir quand même » (Linux) ou la note effacée (Mac) : le moteur est lancé ;
#   4. une note illisible : le moteur est lancé.
#
# Usage : outils/essai-ouvertures.sh mac|linux <programme> <dossier de sortie>
# Appelé par essai-demarrage-mac.sh et essai-demarrage-linux.sh, qui préparent l'app, l'écran et
# le bus de session. Dans la CI seulement : il écrit dans les données de l'app.
set -uo pipefail

[ "${CI:-}" = true ] || { echo "essai-ouvertures.sh ne tourne que dans la CI : il écrit dans les données de l'app" >&2; exit 2; }
[ "$#" -eq 3 ] || { echo "usage : essai-ouvertures.sh mac|linux <programme> <dossier de sortie>" >&2; exit 2; }
SYSTEME=$1 PROGRAMME=$2 SORTIE=$3
ID=fr.gouv.social.alpaga
case "$SYSTEME" in
  mac) DONNEES="$HOME/Library/Application Support/$ID" ;;
  linux)
    # Un dossier personnel jetable : ni session, ni note des essais précédents.
    HOME=$(mktemp -d)
    export HOME APPIMAGE_EXTRACT_AND_RUN=1 LIBGL_ALWAYS_SOFTWARE=1 NO_AT_BRIDGE=1
    DONNEES="$HOME/.local/share/$ID"
    unset XDG_DATA_HOME
    ;;
  *) echo "système inconnu : $SYSTEME" >&2; exit 2 ;;
esac
NOTE="$DONNEES/ouvertures.txt"
LANCE="moteur lancé"
ATTEND="le moteur attend"
SECOURS="ouvert normalement"
JOURNAL="" LANCEUR="" PID="" FENETRE=""

capture() {
  if [ "$SYSTEME" = mac ]; then screencapture -x "$SORTIE/$1.png"; else import -window root "$SORTIE/$1.png"; fi 2>/dev/null || true
}
echec() {
  echo "ÉCHEC (ouvertures) : $*"
  capture ouvertures-echec
  cp "$NOTE" "$SORTIE/ouvertures-note.txt" 2>/dev/null || true
  echo "note : [$(cat "$NOTE" 2>/dev/null || echo absente)]"
  [ -z "$JOURNAL" ] || { echo "--- fin du journal de l'app"; tail -n 40 "$JOURNAL"; }
  [ -z "$PID" ] || kill -9 "$PID" 2>/dev/null
  exit 1
}
# Mac : ce que le système sait de l'app, par son numéro de processus.
app_mac() { osascript -l JavaScript -e "ObjC.import('AppKit'); \$.NSRunningApplication.runningApplicationWithProcessIdentifier($PID).$1"; }
titre() { xdotool getwindowname "$FENETRE" 2>/dev/null; }

# lancer <nom> : l'app est ouverte, et son journal dit ce que devient le moteur. Pose PID.
lancer() {
  JOURNAL="$SORTIE/ouverture-$1.log" PID="" FENETRE=""
  "$PROGRAMME" >"$JOURNAL" 2>&1 &
  LANCEUR=$!
  for _ in $(seq 1 120); do
    grep -q -e "$LANCE" -e "$ATTEND" "$JOURNAL" && break
    kill -0 "$LANCEUR" 2>/dev/null || echec "$1 : l'app s'est arrêtée au lancement"
    sleep 0.5
  done
  grep -q -e "$LANCE" -e "$ATTEND" "$JOURNAL" || echec "$1 : rien sur le moteur dans le journal en 60 s"
  if [ "$SYSTEME" = mac ]; then
    PID=$LANCEUR
    for _ in $(seq 1 60); do [ "$(app_mac finishedLaunching 2>/dev/null)" = true ] && break; sleep 0.5; done
    [ "$(app_mac finishedLaunching)" = true ] || echec "$1 : l'app n'a pas fini de s'ouvrir en 30 s"
  else
    # L'AppImage lance l'app dans un processus fils : c'est celui de la fenêtre qui compte. La page
    # est chargée quand elle a donné son titre.
    for _ in $(seq 1 60); do
      FENETRE=$(xdotool search --onlyvisible --name " – Alpaga" 2>/dev/null | head -1)
      [ -n "$FENETRE" ] && break
      sleep 0.5
    done
    [ -n "$FENETRE" ] || echec "$1 : la page n'a pas donné de titre en 30 s"
    PID=$(xdotool getwindowpid "$FENETRE") || echec "$1 : processus de la fenêtre inconnu"
  fi
  kill -0 "$PID" 2>/dev/null || echec "$1 : l'app s'est arrêtée après son ouverture"
}
# compte <nombre> : ce que dit la note.
compte() {
  local lu
  lu=$(awk '{print $2}' "$NOTE" 2>/dev/null)
  [ "$lu" = "$1" ] || echec "la note devait compter $1 ouverture(s) mal finie(s), elle dit [$lu]"
}
moteur_lance() {
  grep -q "$LANCE" "$JOURNAL" || echec "$1 : le moteur n'est pas lancé"
  ! grep -q "$ATTEND" "$JOURNAL" || echec "$1 : le moteur devait être lancé tout de suite"
}
disparu() { # disparu <pourquoi> : l'app et son lanceur sont terminés.
  for _ in $(seq 1 40); do
    if ! kill -0 "$PID" 2>/dev/null && ! kill -0 "$LANCEUR" 2>/dev/null; then PID=""; return 0; fi
    sleep 0.5
  done
  echec "$1 : l'app tourne encore après 20 s"
}
# Une fermeture normale : ce que demande le Dock ou l'arrêt du Mac ; Ctrl+Q sous Linux.
quitter() {
  if [ "$SYSTEME" = mac ]; then
    [ "$(app_mac terminate)" = true ] ||
      echec "l'app n'a pas reçu la demande de fermeture"
  else
    xdotool windowfocus "$FENETRE" 2>/dev/null || true
    xdotool key --clearmodifiers ctrl+q
  fi
  disparu "fermeture normale"
}
arreter() { kill -9 "$PID"; disparu "arrêt forcé"; }

echo "=== Ouvertures sur l'app construite : $PROGRAMME"
rm -f "$NOTE"

for i in 1 2 3; do
  lancer "normale-$i"
  moteur_lance "ouverture normale $i"
  compte 1
  quitter
  compte 0
done
echo "1. Trois ouvertures fermées normalement : le moteur est lancé à chaque fois."

for i in 1 2; do
  lancer "arretee-$i"
  moteur_lance "ouverture arrêtée $i"
  arreter
  compte "$i"
done
lancer secours
# Mac : le titre de la fenêtre ne se lit pas sans le droit d'enregistrer l'écran. La page a trois
# secondes pour s'afficher sur la capture, qu'aucune vérification ne lit.
[ "$SYSTEME" = linux ] || sleep 3
capture ouvertures-secours
grep -q "$ATTEND" "$JOURNAL" || echec "après deux arrêts forcés, le moteur devait attendre"
! grep -q "$LANCE" "$JOURNAL" || echec "après deux arrêts forcés, le moteur est lancé quand même"
if [ "$SYSTEME" = linux ]; then
  case "$(titre)" in *"$SECOURS"*) ;; *) echec "l'écran de secours ne s'affiche pas : titre [$(titre)]" ;; esac
fi
echo "2. Deux ouvertures arrêtées de force : la troisième montre l'écran de secours, moteur non lancé."

if [ "$SYSTEME" = linux ]; then
  # Le titre de l'écran a le focus : « Mettre à jour Alpaga », puis « Ouvrir quand même ».
  xdotool windowfocus "$FENETRE" 2>/dev/null || true
  xdotool key --clearmodifiers Tab Tab space
  for _ in $(seq 1 40); do grep -q "$LANCE" "$JOURNAL" && break; sleep 0.5; done
  grep -q "$LANCE" "$JOURNAL" || echec "« Ouvrir quand même » n'a pas lancé le moteur"
  compte 2
  quitter
  compte 0
  echo "3. « Ouvrir quand même » lance le moteur, et la fermeture normale remet la note à zéro."
else
  quitter
  # Fermé sans avoir choisi : le lancement suivant attendrait encore. Un moteur lancé entre-temps
  # aurait remis la note à zéro.
  compte 2
  rm -f "$NOTE"
  lancer sans-note
  moteur_lance "note effacée"
  quitter
  echo "3. La note effacée : le moteur est lancé."
fi

printf '\377\376\000 abc' >"$NOTE"
lancer note-illisible
moteur_lance "note illisible"
quitter
compte 0
echo "4. Une note illisible : le moteur est lancé."
echo "OK (ouvertures)"
