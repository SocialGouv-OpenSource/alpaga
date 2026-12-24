#!/bin/bash
# Essai de la mise à jour de l'AppImage, avant la publication (#909) : la version candidate
# remplace le fichier de la version précédente, qui tourne. Le `.deb` ne se met pas à jour seul.
#
# Le fichier est remplacé comme par le greffon de mise à jour (`install_appimage`,
# tauri-plugin-updater) : l'ancien part dans un dossier temporaire, le nouveau est écrit au même
# endroit et reprend ses droits. Puis l'ancienne app se ferme, et le même chemin est relancé,
# comme Tauri le fait avec `APPIMAGE`.
#
# Ce que l'essai ne joue pas : la recherche, le téléchargement et la signature de la mise à jour ;
# la relance par l'app elle-même.
#
# Usage : outils/essai-mise-a-jour-linux.sh dossier-de-sortie Alpaga-N-1.AppImage Alpaga-N.AppImage X.Y.Z
#         X.Y.Z : la version attendue après la mise à jour.
# Prérequis : xvfb, xdotool, imagemagick (captures), dbus-x11, jq. FUSE non requis (extraction).
set -uo pipefail

[ "$#" -eq 4 ] && [ -f "$2" ] && [ -f "$3" ] || { echo "Usage : $0 dossier-de-sortie Alpaga-N-1.AppImage Alpaga-N.AppImage X.Y.Z" >&2; exit 2; }
SORTIE=$(mkdir -p "$1" && realpath "$1")
CANDIDAT=$(realpath "$3")
ATTENDUE=${4#v}
# Un compte jetable : ni données, ni réglages de la personne qui lance l'essai.
export HOME; HOME=$(mktemp -d)
APP="$HOME/Alpaga.AppImage"
cp "$2" "$APP" && chmod 755 "$APP"
DONNEES="$HOME/.local/share/fr.gouv.social.alpaga"

export DISPLAY=:98
Xvfb "$DISPLAY" -screen 0 1280x900x24 >"$SORTIE/xvfb.log" 2>&1 &
XVFB=$!
LANCEUR=""
FENETRE_PID=""
fermer() {
  # L'AppImage lance l'app dans un processus fils de son runtime : la fenêtre, puis le lanceur.
  kill ${FENETRE_PID:+"$FENETRE_PID"} ${LANCEUR:+"$LANCEUR"} 2>/dev/null
  [ -z "$LANCEUR" ] || wait "$LANCEUR" 2>/dev/null
  for _ in $(seq 1 20); do
    [ -n "$FENETRE_PID" ] && kill -0 "$FENETRE_PID" 2>/dev/null || break
    sleep 0.5
  done
  LANCEUR=""; FENETRE_PID=""
}
menage() { fermer; kill "$XVFB" ${DBUS_SESSION_BUS_PID:+"$DBUS_SESSION_BUS_PID"} 2>/dev/null; }
trap menage EXIT
journal=""
echec() {
  echo "ÉCHEC : $*"
  import -window root "$SORTIE/echec.png" 2>/dev/null || true
  [ -z "$journal" ] || { echo "--- fin du journal de l'app"; tail -n 40 "$journal"; }
  exit 1
}
sleep 2
eval "$(dbus-launch --sh-syntax)"

lancer() { # lancer <nom> : l'app au même chemin, sa fenêtre, puis dix secondes de vie
  local nom=$1 fenetre=""
  journal="$SORTIE/$nom.log"
  APPIMAGE_EXTRACT_AND_RUN=1 LIBGL_ALWAYS_SOFTWARE=1 RUST_LOG=info NO_AT_BRIDGE=1 "$APP" >"$journal" 2>&1 &
  LANCEUR=$!
  for _ in $(seq 1 60); do
    kill -0 "$LANCEUR" 2>/dev/null || echec "la version $nom s'est arrêtée au lancement"
    fenetre=$(xdotool search --onlyvisible --name "Alpaga" 2>/dev/null | head -1)
    [ -n "$fenetre" ] && break
    sleep 1
  done
  [ -n "$fenetre" ] || echec "la version $nom n'a ouvert aucune fenêtre en 60 s"
  FENETRE_PID=$(xdotool getwindowpid "$fenetre" 2>/dev/null || true)
  sleep 10
  kill -0 "$LANCEUR" 2>/dev/null || echec "la version $nom s'est arrêtée après l'ouverture de sa fenêtre"
  import -window root "$SORTIE/$nom.png" 2>/dev/null || true
  echo "Version $nom : fenêtre « $(xdotool getwindowname "$fenetre") », toujours là après 10 s."
}

echo "=== Version précédente : $2"
if cmp -s "$2" "$3"; then echec "les deux AppImage sont le même fichier : l'essai ne prouverait rien"; fi
lancer precedente
[ -d "$DONNEES" ] || echec "l'app n'a créé aucun dossier de données ($DONNEES) : rien à vérifier après la mise à jour"
echo "avant la mise à jour" > "$DONNEES/temoin-mise-a-jour.txt"

echo "=== Mise à jour, pendant qu'elle tourne : $3"
droits=$(stat -c %a "$APP")
ancienne=$(mktemp -d "$HOME/tauri_current_app.XXXXXX")
mv "$APP" "$ancienne/current_app.AppImage"
cat "$CANDIDAT" > "$APP" || echec "la nouvelle AppImage ne s'écrit pas"
chmod "$droits" "$APP"
kill -0 "$LANCEUR" 2>/dev/null || echec "l'ancienne version s'est arrêtée pendant son remplacement"
fermer
rm -rf "$ancienne"

lancer nouvelle
[ -f "$DONNEES/temoin-mise-a-jour.txt" ] || echec "donnée de l'agent perdue dans $DONNEES"
echo "Données gardées."
fermer

# Le mode d'essai de l'app (#836) : la version qui tourne vraiment, et l'interface affichée.
resultat="$SORTIE/essai.json"
journal="$SORTIE/essai.log"
ALPAGA_ESSAI_DEMARRAGE="$resultat" APPIMAGE_EXTRACT_AND_RUN=1 LIBGL_ALWAYS_SOFTWARE=1 NO_AT_BRIDGE=1 \
  timeout 90 "$APP" >"$journal" 2>&1
code=$?
echo "Mode d'essai : code $code, $(cat "$resultat" 2>/dev/null || echo 'aucun fichier')"
[ "$code" -eq 0 ] && jq -e --arg v "$ATTENDUE" '.pret == true and .version == $v' "$resultat" >/dev/null 2>&1 ||
  echec "la démo ne s'est pas affichée en $ATTENDUE"
echo "OK : l'AppImage est passée en $ATTENDUE"
