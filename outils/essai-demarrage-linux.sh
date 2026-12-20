#!/bin/bash
# Essai de démarrage de l'AppImage d'Alpaga sous xvfb (#525, #501) : l'app démarre, puis
# « Se connecter » demande bien d'ouvrir un navigateur. Un faux `xdg-open`, en tête du PATH,
# enregistre l'adresse demandée : le crate `open` lance xdg-open détaché, un échec passerait
# sans erreur ni journal.
#
# Usage : outils/essai-demarrage-linux.sh chemin/de/l.AppImage [dossier de sortie]
# Prérequis : xvfb, xdotool, imagemagick (captures), libfuse2 non requis (extraction).
# Sortie : journal de l'app, captures et adresses reçues, dans le dossier de sortie.
set -uo pipefail

[ -n "${1:-}" ] && [ -f "$1" ] || { echo "il faut une AppImage existante : [${1:-}]" >&2; find . -maxdepth 3 | head -30 >&2; exit 2; }
APPIMAGE=$(realpath "$1")
SORTIE=$(mkdir -p "${2:-essai-demarrage}" && realpath "${2:-essai-demarrage}")
mkdir -p "$SORTIE/bin"
HOME_ESSAI=$(mktemp -d)

# Le faux navigateur : il note l'adresse reçue et rend la main.
cat > "$SORTIE/bin/xdg-open" <<FAUX
#!/bin/sh
echo "\$@" >> "$SORTIE/adresses.txt"
FAUX
chmod +x "$SORTIE/bin/xdg-open"
: > "$SORTIE/adresses.txt"

echo "AppImage : [$APPIMAGE]"; ls -la "$APPIMAGE"
chmod +x "$APPIMAGE"
export DISPLAY=:99
Xvfb :99 -screen 0 1280x900x24 >"$SORTIE/xvfb.log" 2>&1 &
XVFB=$!
sleep 2

cleanup() { kill "$APP" "$XVFB" "${DBUS_SESSION_BUS_PID:-}" 2>/dev/null; wait 2>/dev/null; }
trap cleanup EXIT
capture() { import -window root "$SORTIE/$1.png" 2>/dev/null || true; }
echec() { echo "ÉCHEC : $*"; capture echec; echo "--- fin du journal de l'app"; tail -n 40 "$SORTIE/app.log"; exit 1; }

# Un bus de session, pour le trousseau et les notifications.
eval "$(dbus-launch --sh-syntax)"

# FUSE n'existe pas sur les runners : l'AppImage s'extrait seule. Pas de GPU : rendu logiciel.
HOME="$HOME_ESSAI" PATH="$SORTIE/bin:$PATH" APPIMAGE_EXTRACT_AND_RUN=1 \
  WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 LIBGL_ALWAYS_SOFTWARE=1 \
  RUST_LOG=info NO_AT_BRIDGE=1 "$APPIMAGE" >"$SORTIE/app.log" 2>&1 &
APP=$!

echo "1. L'app ouvre une fenêtre"
fenetre=""
for _ in $(seq 1 60); do
  kill -0 "$APP" 2>/dev/null || echec "l'app s'est arrêtée au démarrage"
  fenetre=$(xdotool search --onlyvisible --name "Alpaga" 2>/dev/null | head -1)
  [ -n "$fenetre" ] && break
  sleep 1
done
[ -n "$fenetre" ] || echec "aucune fenêtre « Alpaga » après 60 s"
sleep 8 # l'interface se charge
capture demarrage
kill -0 "$APP" 2>/dev/null || echec "l'app s'est arrêtée après l'ouverture de la fenêtre"

echo "2. « Se connecter » demande d'ouvrir un navigateur"
xdotool windowfocus "$fenetre" 2>/dev/null || true
# Écran de connexion : la liste des serveurs, puis le bouton. Quelques essais, de plus en plus
# de Tab, car le focus de départ dépend de l'écran.
for tabs in 2 1 3 4; do
  xdotool key --clearmodifiers $(yes Tab | head -n "$tabs") Return
  for _ in $(seq 1 10); do
    [ -s "$SORTIE/adresses.txt" ] && break 2
    sleep 1
  done
done
capture apres-clic
[ -s "$SORTIE/adresses.txt" ] || echec "« Se connecter » n'a demandé aucune ouverture de navigateur (xdg-open jamais appelé)"
echo "Adresse reçue par xdg-open :"
cat "$SORTIE/adresses.txt"
head -n1 "$SORTIE/adresses.txt" | grep -Eq '^https://' || echec "l'adresse reçue n'est pas un lien https"
echo "OK"
