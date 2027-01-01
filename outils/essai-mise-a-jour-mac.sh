#!/bin/bash
# Essai de la mise à jour Mac, avant la publication (#909) : la version candidate remplace la
# version précédente, qui tourne. Une app neuve qui s'ouvre (essai-demarrage-mac.sh) ne dit pas
# que l'app mise à jour s'ouvre : #756 laissait un binaire sans droit d'exécution.
#
# L'app est remplacée comme par le greffon de mise à jour (`install_inner`,
# tauri-plugin-updater) : l'archive extraite dans un dossier temporaire du même disque, puis
# échangée d'un coup avec l'app en place, pendant que celle-ci tourne. Puis l'ancienne se ferme,
# et `open -n -g` lance la nouvelle, comme la relance de Tauri.
#
# À la fin, la version candidate se relance d'elle-même (#1901), comme elle le fera après la mise à
# jour suivante : le code qui relance est celui de la version en place (#1899).
#
# Ce que l'essai ne joue pas : la recherche, le téléchargement et la signature de la mise à jour ;
# une session ouverte sur un vrai serveur ; le trousseau, sans session ici. Quand la signature change
# d'identité (de la 0.4.17, ad hoc, à la 0.4.18, Developer ID), macOS demande une fois l'accès au
# trousseau : c'est prévu (`storage.rs`), et seule la recette le montre.
#
# Usage : outils/essai-mise-a-jour-mac.sh dossier-de-sortie Alpaga-N-1.dmg Alpaga-N.app.tar.gz X.Y.Z
#         X.Y.Z : la version attendue après la mise à jour.
#         EXIGER_RELANCE=oui : échouer si la version candidate ne connaît pas l'essai de la relance.
set -uo pipefail

[ "$#" -eq 4 ] && [ -f "$2" ] && [ -f "$3" ] || { echo "Usage : $0 dossier-de-sortie Alpaga-N-1.dmg Alpaga-N.app.tar.gz X.Y.Z" >&2; exit 2; }
SORTIE=$(mkdir -p "$1" && cd "$1" && pwd)
PRECEDENT=$2
CANDIDAT=$3
ATTENDUE=${4#v}
IDENTIFIANT=fr.gouv.social.alpaga
DONNEES=("$HOME/Library/Application Support/$IDENTIFIANT" "$HOME/Library/WebKit/$IDENTIFIANT")
# L'essai ouvre Alpaga avec les données de ce compte : jamais sur un Mac où l'on s'en sert.
for d in "${DONNEES[@]}"; do
  [ ! -e "$d" ] || { echo "Alpaga a déjà des données sur ce Mac ($d) : l'essai y toucherait." >&2; exit 2; }
done

OUTIL="$SORTIE/outil"
cat > "$OUTIL.swift" <<'SWIFT'
import CoreGraphics
import Darwin
import Foundation
let a = CommandLine.arguments
switch a[1] {
case "fenetres": // les fenêtres à l'écran d'un processus
  let pid = Int(a[2])!
  let liste = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
  print(liste.filter { ($0[kCGWindowOwnerPID as String] as? Int) == pid && ($0[kCGWindowLayer as String] as? Int) == 0 }.count)
case "echanger": // l'échange d'un coup du greffon (`swap_bundle`)
  if renamex_np(a[2], a[3], UInt32(RENAME_SWAP)) != 0 { perror("renamex_np"); exit(1) }
default: exit(2)
}
SWIFT
swiftc -O -o "$OUTIL" "$OUTIL.swift" || { echo "ÉCHEC : compilation de l'outil d'essai"; exit 1; }

journal=""
echec() {
  echo "ÉCHEC : $*"
  screencapture -x "$SORTIE/echec.png" || true
  echo "--- processus d'Alpaga"; pgrep -fl "$IDENTIFIANT|Alpaga.app" || true
  [ -z "$journal" ] || { echo "--- fin du journal de l'app"; tail -n 40 "$journal"; }
  exit 1
}
lire() { /usr/libexec/PlistBuddy -c "Print :$2" "$1/Contents/Info.plist"; }

# attendre-fenetre <quoi> <binaire> <pid à ignorer> : pose PID, puis dix secondes de vie.
PID=""
attendre_fenetre() {
  local quoi=$1 binaire=$2 autre=$3 fenetres=0
  PID=""
  for _ in $(seq 1 60); do
    PID=$(pgrep -f "^$binaire" | grep -vx "${autre:-aucun}" | head -1)
    if [ -n "$PID" ]; then
      fenetres=$("$OUTIL" fenetres "$PID" 2>/dev/null || echo 0)
      [ "$fenetres" -gt 0 ] && break
    fi
    sleep 1
  done
  [ -n "$PID" ] || echec "$quoi : aucun processus en 60 s"
  [ "$fenetres" -gt 0 ] || echec "$quoi : aucune fenêtre en 60 s"
  sleep 10
  kill -0 "$PID" 2>/dev/null || echec "$quoi s'est arrêtée après l'ouverture de sa fenêtre"
  echo "$quoi : fenêtre ouverte (pid $PID), toujours là après 10 s."
}
fermer() { # fermer <pid>
  kill "$1" 2>/dev/null
  for _ in $(seq 1 10); do kill -0 "$1" 2>/dev/null || return 0; sleep 1; done
  kill -9 "$1" 2>/dev/null || true
}

echo "=== Version précédente : $PRECEDENT"
DOSSIER=$(cd "$(mktemp -d)" && pwd -P)
point=$(mktemp -d)
hdiutil attach -nobrowse -readonly -mountpoint "$point" "$PRECEDENT" >/dev/null || echec "le .dmg ne se monte pas"
source=$(find "$point" -maxdepth 1 -name '*.app' | head -1)
[ -n "$source" ] && ditto "$source" "$DOSSIER/$(basename "$source")"
hdiutil detach "$point" >/dev/null || hdiutil detach -force "$point" >/dev/null
APP=$(find "$DOSSIER" -maxdepth 1 -name '*.app' | head -1)
[ -n "$APP" ] || echec "aucune app dans $PRECEDENT"
avant=$(lire "$APP" CFBundleShortVersionString)
binaire="$APP/Contents/MacOS/$(lire "$APP" CFBundleExecutable)"
journal="$SORTIE/precedente.log"
open -n --env RUST_LOG=info --stdout "$journal" --stderr "$journal" "$APP" || echec "open a refusé la version précédente"
attendre_fenetre "La $avant" "$binaire" ""
ancien=$PID
# Les données de l'agent : un témoin dans chaque dossier que l'app a créé. La nouvelle version peut
# en créer d'autres (0.4.24) : seuls les témoins posés ici sont vérifiés après la mise à jour.
temoins=()
for d in "${DONNEES[@]}"; do
  [ -d "$d" ] || continue
  echo "avant la mise à jour" > "$d/temoin-mise-a-jour.txt" || echec "témoin impossible à poser dans $d"
  temoins+=("$d/temoin-mise-a-jour.txt")
  echo "Témoin posé dans $d"
done
[ "${#temoins[@]}" -gt 0 ] || echec "l'app n'a créé aucun dossier de données : rien à vérifier après la mise à jour"

echo "=== Mise à jour, pendant que la $avant tourne : $CANDIDAT"
extrait=$(mktemp -d)
tar -xzf "$CANDIDAT" --strip-components 1 -C "$extrait" || echec "l'archive ne s'extrait pas"
chmod 755 "$extrait"
"$OUTIL" echanger "$APP" "$extrait" || echec "l'app n'a pas pu être remplacée"
touch "$APP"
kill -0 "$ancien" 2>/dev/null || echec "la $avant s'est arrêtée pendant son remplacement"
fermer "$ancien"
rm -rf "$extrait"

apres=$(lire "$APP" CFBundleShortVersionString) || echec "Info.plist illisible après la mise à jour"
[ "$apres" != "$avant" ] || echec "les deux paquets sont à la même version ($avant) : l'essai ne prouverait rien"
[ "$apres" = "$ATTENDUE" ] || echec "l'app est passée en $apres, attendue : $ATTENDUE"
binaire="$APP/Contents/MacOS/$(lire "$APP" CFBundleExecutable)"
[ -x "$binaire" ] || echec "le binaire de la $apres n'est pas exécutable (#756)"
codesign --verify --deep --strict "$APP" || echec "signature invalide après la mise à jour"
echo "Signature : $(codesign -dv --verbose=2 "$APP" 2>&1 | grep -E '^(Authority=Developer|Signature=adhoc)' | head -1)"

journal="$SORTIE/nouvelle.log"
open -n -g --env RUST_LOG=info --stdout "$journal" --stderr "$journal" "$APP" || echec "open a refusé la $apres : l'agent reste sans Alpaga"
attendre_fenetre "La $apres" "$binaire" "$ancien"
screencapture -x "$SORTIE/nouvelle.png" || true
for temoin in "${temoins[@]}"; do
  [ -f "$temoin" ] || echec "donnée de l'agent perdue : $temoin"
  echo "Témoin gardé dans $(dirname "$temoin")"
done
echo "Données gardées : ${#temoins[@]} dossier(s)."
fermer "$PID"

# Le mode d'essai de l'app (#836) : la version qui tourne vraiment, et l'interface affichée.
if grep -aq ALPAGA_ESSAI_DEMARRAGE "$binaire"; then
  resultat="$SORTIE/essai.json"
  journal="$SORTIE/essai.log"
  ALPAGA_ESSAI_DEMARRAGE="$resultat" "$binaire" >"$journal" 2>&1 &
  essai=$!
  for _ in $(seq 1 90); do kill -0 "$essai" 2>/dev/null || break; sleep 1; done
  if kill -0 "$essai" 2>/dev/null; then kill -9 "$essai"; echec "le mode d'essai n'a pas fini en 90 s"; fi
  wait "$essai"; code=$?
  echo "Mode d'essai : code $code, $(cat "$resultat" 2>/dev/null || echo 'aucun fichier')"
  [ "$code" -eq 0 ] && jq -e --arg v "$apres" '.pret == true and .version == $v' "$resultat" >/dev/null 2>&1 ||
    echec "la démo ne s'est pas affichée en $apres"
fi

# La relance par l'app elle-même (#1901, `essai_relance.rs`). Trois fois : le blocage du #1899 ne
# venait pas à chaque fois. Le délai est sous les 15 s du secours de l'app (`updates.rs`), qui
# cacherait sinon une sortie figée.
DELAI_RELANCE=10
if grep -aq ALPAGA_ESSAI_RELANCE "$binaire"; then
  for tour in 1 2 3; do
    echo "=== La $apres se relance d'elle-même, $tour sur 3"
    signal="$SORTIE/relance-$tour.signal"
    journal="$SORTIE/relance-$tour.log"
    open -n --env RUST_LOG=info --env ALPAGA_ESSAI_RELANCE="$signal" --stdout "$journal" --stderr "$journal" "$APP" ||
      echec "open a refusé la $apres"
    attendre_fenetre "La $apres" "$binaire" ""
    ancien=$PID
    nouveau=""
    debut=$SECONDS
    touch "$signal"
    while [ $((SECONDS - debut)) -le "$DELAI_RELANCE" ]; do
      nouveau=$(pgrep -f "^$binaire" | grep -vx "$ancien" | head -1)
      [ -z "$nouveau" ] || break
      sleep 0.2
    done
    [ -n "$nouveau" ] || echec "la $apres ne s'est pas relancée en $DELAI_RELANCE s : après une mise à jour, l'agent resterait devant une app figée (#1899)"
    echo "Nouvelle app (pid $nouveau) $((SECONDS - debut)) s après la demande."
    attendre_fenetre "L'app relancée" "$binaire" "$ancien"
    kill -0 "$ancien" 2>/dev/null && echec "l'ancienne app (pid $ancien) est encore là après la relance"
    fermer "$PID"
  done
elif [ "${EXIGER_RELANCE:-}" = oui ]; then
  echec "la $apres ne connaît pas ALPAGA_ESSAI_RELANCE : sa relance n'est pas essayée"
else
  echo "La $apres, d'avant le #1901, ne connaît pas l'essai de la relance : rien d'essayé."
fi
echo "OK : $avant → $apres"
