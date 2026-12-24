#!/bin/bash
# Essai de démarrage d'Alpaga sous xvfb (#525, #501), d'une AppImage ou d'un .deb : l'app démarre,
# « Se connecter » demande bien d'ouvrir un navigateur, puis le retour de la connexion arrive.
# Un faux `xdg-open`, dans l'environnement de l'app seulement, enregistre l'adresse demandée :
# le crate `open` lance xdg-open détaché, un échec passerait sans erreur ni journal.
# Le retour : le lien fr.gouv.social.alpaga:// est déclaré comme ouvert par le .desktop d'Alpaga
# (xdg-mime), et le VRAI xdg-open l'envoie à l'app déjà ouverte (greffon deep-link et
# single-instance) : avec un faux jeton, l'app répond « lien de connexion ignoré » dans son
# journal, ce qui prouve qu'il est arrivé. S'il casse, personne ne peut se connecter sous Linux.
# Le processus WebKit reçoit le rendu DMA-BUF désactivé sans que l'essai le pose (#759), et la
# saisie dans le mode démo s'affiche.
#
# Usage : outils/essai-demarrage-linux.sh chemin/de/l.AppImage|le.deb [dossier de sortie]
# Prérequis : xvfb, xdotool, imagemagick (captures), xdg-utils, dbus-x11 ; libfuse2 non requis
# (extraction). Un .deb s'installe avec sudo apt-get (le runner de GitHub).
# Sortie : journal de l'app, captures et adresses reçues, dans le dossier de sortie.
set -uo pipefail

[ -n "${1:-}" ] && [ -f "$1" ] || { echo "il faut une AppImage existante : [${1:-}]" >&2; find . -maxdepth 3 | head -30 >&2; exit 2; }
APPIMAGE=$(realpath "$1")
SCHEMA=fr.gouv.social.alpaga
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

echo "Paquet : [$APPIMAGE]"; ls -la "$APPIMAGE"
case "$APPIMAGE" in
  *.deb)
    # Installé par apt, avec ses dépendances : la liste du paquet est elle aussi essayée.
    # Départ sans desktop-file-utils : le .deb doit l'amener (Depends), sinon xdg-mime ne voit pas
    # le lien de retour de la connexion.
    if dpkg -s desktop-file-utils >/dev/null 2>&1; then echo "ÉCHEC : desktop-file-utils est déjà là, l'essai ne prouverait rien"; exit 1; fi
    # Les listes sont à jour : l'étape d'avant les a lues.
    APT_A_JOUR=1 "$(dirname "$0")/apt-installer.sh" "$APPIMAGE" || { echo "ÉCHEC : apt n'a pas installé le .deb"; exit 1; }
    dpkg -s desktop-file-utils >/dev/null 2>&1 || { echo "ÉCHEC : apt install du .deb n'a pas installé desktop-file-utils (Depends manquant)"; exit 1; }
    echo "desktop-file-utils installé par le .deb"
    paquet=$(dpkg-deb --field "$APPIMAGE" Package)
    desktop=$(dpkg -L "$paquet" | grep -m1 '\.desktop$')
    LANCEUR=$(grep -m1 '^Exec=' "$desktop" | cut -d= -f2- | awk '{print $1}')
    command -v "$LANCEUR" >/dev/null || { echo "ÉCHEC : lanceur introuvable après l'installation : $LANCEUR"; exit 1; }
    ;;
  *)
    chmod +x "$APPIMAGE"
    LANCEUR="$APPIMAGE"
    ;;
esac
export DISPLAY=:99
Xvfb :99 -screen 0 1280x900x24 >"$SORTIE/xvfb.log" 2>&1 &
XVFB=$!
sleep 2

cleanup() {
  kill "$APP" "$XVFB" "${DBUS_SESSION_BUS_PID:-}" 2>/dev/null
  [ -z "${APP_PID:-}" ] || kill "$APP_PID" 2>/dev/null
  wait 2>/dev/null
}
trap cleanup EXIT
capture() { import -window root "$SORTIE/$1.png" 2>/dev/null || true; }
echec() { echo "ÉCHEC : $*"; capture echec; echo "--- fin du journal de l'app"; tail -n 40 "${JOURNAL:-$SORTIE/app.log}"; exit 1; }

# Un bus de session, pour le trousseau et les notifications.
eval "$(dbus-launch --sh-syntax)"

# FUSE n'existe pas sur les runners : l'AppImage s'extrait seule. Pas de GPU : rendu logiciel.
# Les variables WebKit de l'environnement appelant sont retirées : seul l'app peut poser la
# sienne, vérifiée juste après (#759).
env -u WEBKIT_DISABLE_DMABUF_RENDERER -u WEBKIT_DISABLE_COMPOSITING_MODE \
  HOME="$HOME_ESSAI" PATH="$SORTIE/bin:$PATH" APPIMAGE_EXTRACT_AND_RUN=1 \
  LIBGL_ALWAYS_SOFTWARE=1 RUST_LOG=info NO_AT_BRIDGE=1 "$LANCEUR" >"$SORTIE/app.log" 2>&1 &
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
APP_PID=$(xdotool getwindowpid "$fenetre" 2>/dev/null || true)
capture demarrage
kill -0 "$APP" 2>/dev/null || echec "l'app s'est arrêtée après l'ouverture de la fenêtre"

echo "2. Le processus WebKit reçoit le rendu sans DMA-BUF (#759)"
webkit=""
for _ in $(seq 1 30); do
  for environ in /proc/[0-9]*/environ; do
    [ -r "$environ" ] || continue
    pid=${environ#/proc/}; pid=${pid%/environ}
    grep -qa 'WebKitWebProcess' "/proc/$pid/cmdline" 2>/dev/null || continue
    if ! contenu=$(tr '\0' '\n' <"$environ" 2>/dev/null); then continue; fi
    grep -Fqx "HOME=$HOME_ESSAI" <<<"$contenu" || continue
    if grep -Fqx 'WEBKIT_DISABLE_DMABUF_RENDERER=1' <<<"$contenu"; then webkit=$pid; break; fi
  done
  [ -n "$webkit" ] && break
  sleep 1
done
[ -n "$webkit" ] || echec "aucun processus WebKit d'Alpaga avec WEBKIT_DISABLE_DMABUF_RENDERER=1 dans son environnement"
echo "WebKitWebProcess $webkit : WEBKIT_DISABLE_DMABUF_RENDERER=1"

echo "3. « Se connecter » demande d'ouvrir un navigateur"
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

echo "4. Le lien $SCHEMA:// est déclaré comme ouvert par Alpaga"
gestionnaire=$(HOME="$HOME_ESSAI" xdg-mime query default "x-scheme-handler/$SCHEMA")
echo "xdg-mime : [$gestionnaire]"
if ! grep -Eqi '^[^ ]*alpaga[^ ]*\.desktop$' <<<"$gestionnaire"; then
  echo "--- diagnostic : ce que l'app a déclaré"
  grep -i "déclaration du lien" "$SORTIE/app.log" || echo "(aucun avertissement de déclaration dans le journal)"
  echo "XDG_CURRENT_DESKTOP=[${XDG_CURRENT_DESKTOP:-}] XDG_DATA_DIRS=[${XDG_DATA_DIRS:-}]"
  ls -la "$HOME_ESSAI/.local/share/applications" "$HOME_ESSAI/.config" 2>&1 | head -20
  cat "$HOME_ESSAI/.config/mimeapps.list" "$HOME_ESSAI/.local/share/applications/mimeapps.list" 2>&1 | head -20
  grep -rl "$SCHEMA" /usr/share/applications "$HOME_ESSAI/.local/share/applications" 2>/dev/null | head
  command -v update-desktop-database xdg-mime xdg-open gio gtk-launch || true
  echec "xdg-mime ne donne pas le .desktop d'Alpaga pour $SCHEMA:// : [$gestionnaire]"
fi

echo "5. Le retour de la connexion arrive à l'app ouverte (vrai xdg-open, faux jeton)"
# Le PATH d'ici n'a pas le faux xdg-open : il n'est que dans l'environnement de l'app.
lien="$SCHEMA://sso?state=00000000000000000000000000000000&loginToken=faux-jeton"
# Sans bureau (xvfb seul), xdg-open ne sait pas lancer un gestionnaire : on lui dit GNOME, où il passe par `gio open`.
HOME="$HOME_ESSAI" XDG_CURRENT_DESKTOP=GNOME APPIMAGE_EXTRACT_AND_RUN=1 timeout 60 xdg-open "$lien" >"$SORTIE/xdg-open.log" 2>&1 \
  || echo "xdg-open a rendu le code $? : $(cat "$SORTIE/xdg-open.log")"
recu=""
for _ in $(seq 1 30); do
  if grep -q "lien de connexion ignoré" "$SORTIE/app.log"; then recu=oui; break; fi
  sleep 1
done
capture apres-lien
if [ -z "$recu" ]; then
  # Un second essai, par gio : même gestionnaire, autre chemin.
  HOME="$HOME_ESSAI" APPIMAGE_EXTRACT_AND_RUN=1 timeout 60 gio open "$lien" >>"$SORTIE/xdg-open.log" 2>&1 || true
  for _ in $(seq 1 15); do
    if grep -q "lien de connexion ignoré" "$SORTIE/app.log"; then recu=oui; echo "reçu par gio open, pas par xdg-open"; break; fi
    sleep 1
  done
fi
[ -n "$recu" ] || echec "l'app déjà ouverte n'a pas reçu le lien de retour $SCHEMA:// (journal de xdg-open : $(cat "$SORTIE/xdg-open.log"))"
kill -0 "$APP" 2>/dev/null || echec "l'app s'est arrêtée à la réception du lien"
grep "lien de connexion ignoré" "$SORTIE/app.log" | head -1

echo "6. La saisie dans le mode démo (#759)"
# L'AppImage lance l'app dans un processus fils de son runtime : tuer la fenêtre, pas seulement
# le lanceur, et attendre qu'elle disparaisse avant de relancer.
app_pid=$(xdotool getwindowpid "$fenetre" 2>/dev/null || true)
kill "$APP" 2>/dev/null
[ -z "$app_pid" ] || kill "$app_pid" 2>/dev/null
wait "$APP" 2>/dev/null || true
arret=""
for _ in $(seq 1 20); do
  if [ -z "$(xdotool search --onlyvisible --name "Connexion" 2>/dev/null || true)" ]; then
    arret=oui
    break
  fi
  sleep 0.5
done
[ -n "$arret" ] || echec "la première instance n'a pas quitté après son arrêt"
HOME_DEMO=$(mktemp -d)
JOURNAL="$SORTIE/app-demo.log"
env -u WEBKIT_DISABLE_DMABUF_RENDERER -u WEBKIT_DISABLE_COMPOSITING_MODE \
  HOME="$HOME_DEMO" PATH="$SORTIE/bin:$PATH" APPIMAGE_EXTRACT_AND_RUN=1 \
  LIBGL_ALWAYS_SOFTWARE=1 RUST_LOG=info NO_AT_BRIDGE=1 "$LANCEUR" >"$JOURNAL" 2>&1 &
APP=$!
fenetre=""
for _ in $(seq 1 60); do
  kill -0 "$APP" 2>/dev/null || echec "l'app s'est arrêtée au second lancement"
  fenetre=$(xdotool search --onlyvisible --name "Connexion" 2>/dev/null | head -1)
  [ -n "$fenetre" ] && break
  sleep 1
done
[ -n "$fenetre" ] || echec "aucune fenêtre « Connexion » au second lancement"
sleep 8
APP_PID=$(xdotool getwindowpid "$fenetre" 2>/dev/null || true)
xdotool windowfocus "$fenetre" 2>/dev/null || true
# Le focus part du document : Tab passe la liste des serveurs, « Se connecter », puis
# « Mode démo » (troisième arrêt).
xdotool key --clearmodifiers Tab Tab Tab space
demo=""
for _ in $(seq 1 20); do
  case "$(xdotool getwindowname "$fenetre" 2>/dev/null)" in
    "#général – Alpaga") demo=oui; break ;;
  esac
  sleep 1
done
[ -n "$demo" ] || echec "le mode démo ne s'est pas ouvert : titre [$(xdotool getwindowname "$fenetre" 2>/dev/null)]"
eval "$(xdotool getwindowgeometry --shell "$fenetre")"
# La zone de saisie est en bas de la fenêtre ; le pointeur sort de la zone pour ne pas y
# laisser de bulle. Seule la ligne de saisie est comparée : la zone des messages au-dessus
# change encore pendant le chargement de l'historique, et la barre d'outils en dessous aussi.
xdotool mousemove --window "$fenetre" $((WIDTH / 2)) $((HEIGHT - 90)) click 1
xdotool mousemove --window "$fenetre" 5 5
cadre="600x40+$((X + WIDTH / 4 + 20))+$((Y + HEIGHT - 110))"
# Le curseur clignote dans la ligne : 20 pixels d'écart entre deux captures sont tolérés.
stable=""
for _ in $(seq 1 20); do
  capture saisie-stable-1
  convert "$SORTIE/saisie-stable-1.png" -crop "$cadre" +repage "$SORTIE/saisie-stable-1-crop.png"
  sleep 1
  capture saisie-stable-2
  convert "$SORTIE/saisie-stable-2.png" -crop "$cadre" +repage "$SORTIE/saisie-stable-2-crop.png"
  ecart=$(compare -metric AE "$SORTIE/saisie-stable-1-crop.png" "$SORTIE/saisie-stable-2-crop.png" null: 2>&1 || true)
  ecart=${ecart%% *}
  if [[ "$ecart" =~ ^[0-9]+$ ]] && [ "$ecart" -le 20 ]; then
    stable=oui
    break
  fi
done
[ -n "$stable" ] || echec "la ligne de saisie ne se stabilise pas avant la frappe"
# Deux morceaux pour ne pas compter la disparition du texte indicatif comme une frappe :
# la seconde moitié doit modifier une ligne où le texte indicatif a déjà disparu.
xdotool type --delay 65 "Alpaga essai "
premier=""
pixels1=""
for _ in $(seq 1 20); do
  capture saisie-1
  convert "$SORTIE/saisie-1.png" -crop "$cadre" +repage "$SORTIE/saisie-1-crop.png"
  sleep 0.25
  capture saisie-2
  convert "$SORTIE/saisie-2.png" -crop "$cadre" +repage "$SORTIE/saisie-2-crop.png"
  ecart=$(compare -metric AE "$SORTIE/saisie-1-crop.png" "$SORTIE/saisie-2-crop.png" null: 2>&1 || true)
  ecart=${ecart%% *}
  pixels1=$(compare -metric AE "$SORTIE/saisie-stable-2-crop.png" "$SORTIE/saisie-2-crop.png" null: 2>&1 || true)
  pixels1=${pixels1%% *}
  if [[ "$ecart" =~ ^[0-9]+$ ]] && [ "$ecart" -le 20 ] &&
    [[ "$pixels1" =~ ^[0-9]+$ ]] && [ "$pixels1" -gt 200 ]; then
    premier=oui
    break
  fi
done
[ -n "$premier" ] || echec "la première moitié de la saisie ne s'affiche pas (pixels changés : ${pixels1:-inconnu})"
xdotool type --delay 65 "de saisie"
pixels=""
for _ in $(seq 1 20); do
  capture saisie-3
  convert "$SORTIE/saisie-3.png" -crop "$cadre" +repage "$SORTIE/saisie-3-crop.png"
  sleep 0.25
  capture saisie-4
  convert "$SORTIE/saisie-4.png" -crop "$cadre" +repage "$SORTIE/saisie-4-crop.png"
  ecart=$(compare -metric AE "$SORTIE/saisie-3-crop.png" "$SORTIE/saisie-4-crop.png" null: 2>&1 || true)
  ecart=${ecart%% *}
  pixels=$(compare -metric AE "$SORTIE/saisie-2-crop.png" "$SORTIE/saisie-4-crop.png" null: 2>&1 || true)
  pixels=${pixels%% *}
  if [[ "$ecart" =~ ^[0-9]+$ ]] && [ "$ecart" -le 20 ] &&
    [[ "$pixels" =~ ^[0-9]+$ ]] && [ "$pixels" -gt 200 ]; then
    break
  fi
done
kill -0 "$APP" 2>/dev/null || echec "l'app s'est arrêtée pendant la saisie"
[[ "$pixels" =~ ^[0-9]+$ ]] && [ "$pixels" -gt 200 ] ||
  echec "le texte saisi n'apparaît pas dans la zone de saisie (pixels changés : ${pixels:-inconnu})"
echo "Saisie affichée : $pixels pixels changés"

echo "7. L'écran de secours (#1186)"
if [ "${CI:-}" = true ]; then
  # L'app de l'étape 6 doit avoir disparu : encore ouverte, elle recevrait le premier lancement
  # (single-instance).
  kill "$APP" 2>/dev/null
  [ -z "$APP_PID" ] || kill "$APP_PID" 2>/dev/null
  wait "$APP" 2>/dev/null || true
  for _ in $(seq 1 40); do [ -n "$APP_PID" ] && kill -0 "$APP_PID" 2>/dev/null || break; sleep 0.5; done
  if [ -n "$APP_PID" ] && kill -0 "$APP_PID" 2>/dev/null; then echec "l'app de l'étape 6 tourne encore après 20 s"; fi
  "$(dirname "$0")/essai-ouvertures.sh" linux "$LANCEUR" "$SORTIE" || exit 1
else
  echo "Sautée hors de la CI : l'essai écrit dans les données de l'app."
fi
echo "OK"
