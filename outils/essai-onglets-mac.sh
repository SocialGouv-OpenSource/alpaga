#!/bin/bash
# Version d'essai des onglets (branche jetable), sur un Mac jetable de GitHub : la lancer comme une
# personne, la laisser faire son parcours seule, puis lire son journal.
# S'inspire de outils/essai-demarrage-mac.sh et de outils/essai-onglets-windows.ps1.
#
# Usage : outils/essai-onglets-mac.sh <app.tar> <dossier-de-sortie>
set -uo pipefail
export LC_ALL=en_US.UTF-8

# Jamais sur le Mac de quelqu'un : l'app s'y lancerait, et ses données seraient effacées.
[ "${GITHUB_ACTIONS:-}" = true ] && [ "${RUNNER_ENVIRONMENT:-}" = github-hosted ] || { echo "seulement sur une machine de GitHub" >&2; exit 2; }

PAQUET=$1
SORTIE=$(mkdir -p "$2" && cd "$2" && pwd)
ID=fr.gouv.social.alpaga.essai-onglets
DONNEES="$HOME/Library/Application Support/$ID"
JOURNAUX="$HOME/Library/Logs/$ID"
JOURNAL="$JOURNAUX/alpaga.log"
RECU="$HOME/Downloads/sonde-onglets.txt"
echecs=0
# voir <quoi> <commande…> : note si la commande réussit.
voir() {
  local quoi=$1
  shift
  if "$@"; then echo "OK : $quoi"; else echo "::error::ÉCHEC : $quoi"; echecs=$((echecs + 1)); fi
}
non() { ! "$@"; }
photo() { screencapture -x "$SORTIE/$1.png" || echo "Capture impossible ($1)"; }

echo "=== La machine"
sw_vers
echo "Processeur : $(uname -m), $(sysctl -n machdep.cpu.brand_string)"
system_profiler SPDisplaysDataType 2>/dev/null | grep -E "Resolution|UI Looks like" || true

# Les fenêtres à l'écran d'un processus : cela se lit sans le droit d'enregistrer l'écran.
FENETRES=$(mktemp -d)/fenetres
cat > "$FENETRES.swift" <<'SWIFT'
import CoreGraphics
import Foundation
let pid = Int(CommandLine.arguments[1])!
let liste = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
print(liste.filter { ($0[kCGWindowOwnerPID as String] as? Int) == pid && ($0[kCGWindowLayer as String] as? Int) == 0 }.count)
SWIFT
swiftc -O -o "$FENETRES" "$FENETRES.swift" || { echo "::error::outil des fenêtres non compilé"; exit 1; }

echo "=== L'app"
voir "la version d'essai n'est pas déjà là" test ! -e "$DONNEES" -a ! -e "$JOURNAUX"
DOSSIER=$(cd "$(mktemp -d)" && pwd -P)
tar -xf "$PAQUET" -C "$DOSSIER"
APP=$(find "$DOSSIER" -maxdepth 1 -name '*.app' | head -1)
[ -n "$APP" ] || { echo "::error::aucune app dans $PAQUET"; exit 1; }
BINAIRE="$APP/Contents/MacOS/$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$APP/Contents/Info.plist")"
voir "le binaire est exécutable" test -x "$BINAIRE"
voir "l'app a son identifiant à elle" test "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/Contents/Info.plist")" = "$ID"
voir "la signature tient" codesign --verify --deep --strict "$APP"
lipo -info "$BINAIRE"

# Le numéro de notre app : le chemin entier de son binaire, dans un dossier neuf.
numero() { pgrep -f "^$BINAIRE" | head -1; }
# lancer [options de open…] : par LaunchServices, comme un double clic. Rend le numéro dans PID.
lancer() {
  PID=""
  open -n "$@" "$APP" || return 1
  local i
  for i in $(seq 1 60); do
    PID=$(numero)
    [ -n "$PID" ] && [ "$("$FENETRES" "$PID" 2>/dev/null || echo 0)" -gt 0 ] && return 0
    sleep 1
  done
  return 1
}
vit() { [ -n "$PID" ] && kill -0 "$PID" 2>/dev/null; }

echo "=== Premier lancement, comme une personne"
voir "l'app ouvre une fenêtre" lancer --stdout "$SORTIE/premier.log" --stderr "$SORTIE/premier.log"
sleep 12
photo 00-premier-lancement
voir "l'app vit encore après 12 s" vit
if vit; then
  kill "$PID"
  for _ in $(seq 1 10); do vit || break; sleep 1; done
  vit && kill -9 "$PID"
fi
sleep 3

echo "=== Parcours automatique"
avant=$(wc -l < "$JOURNAL" 2>/dev/null || echo 0)
suite() { tail -n "+$((avant + 1))" "$JOURNAL" 2>/dev/null; }
voir "l'app se lance pour son parcours" lancer --env ESSAI_ONGLETS_AUTO=1 --stdout "$SORTIE/parcours.log" --stderr "$SORTIE/parcours.log"
prises=0
fin=$(($(date +%s) + 720))
while vit && [ "$(date +%s)" -lt "$fin" ]; do
  sleep 0.4
  # L'app s'arrête un moment à chaque « capture » : le temps d'une image de l'écran.
  voulues=$(suite | sed -n 's/.*auto | capture | \([^ ]*\).*/\1/p')
  total=$(printf '%s' "$voulues" | grep -c .)
  while [ "$prises" -lt "$total" ]; do
    prises=$((prises + 1))
    photo "$(printf '%02d' "$prises")-$(printf '%s\n' "$voulues" | sed -n "${prises}p")"
  done
done
if vit; then
  photo blocage
  voir "le parcours finit en 12 min" false
  kill -9 "$PID"
  sleep 2
fi
suite > "$SORTIE/journal.log"
[ -d "$JOURNAUX/captures" ] && cp -R "$JOURNAUX/captures" "$SORTIE/pages"
grep -E "auto \||sonde de l|interface \||panique|canal de l|coque : (vue|onglet|micro|navigation)" "$SORTIE/journal.log" || true

dit() { grep -qE "$1" "$SORTIE/journal.log"; }
nombre() { grep -cE "$1" "$SORTIE/journal.log"; }
echo "=== Ce que dit le journal"
voir "aucun échec" non dit "auto \| ÉCHEC"
voir "le bilan compte juste" dit "auto \| bilan \| [0-9]+ vérifications, 0 en échec, $(nombre 'auto \| NON JOUÉ') non jouées"
voir "seules les cinq parties non portées sont sautées" test "$(nombre 'auto \| NON JOUÉ')" -eq 5 -a "$(nombre 'auto \| NON JOUÉ .*pas porté sur Mac')" -eq 5
voir "chaque image de page est écrite" test "$(nombre 'auto \| image .*absente')" -eq 0 -a "$(nombre 'auto \| image \|')" -gt 5
# Le témoin joue en dernier, sans `micro.js` : lui seul, et pour la capture seule, doit rester
# sans réponse. Le parcours le vérifie.
voir "le témoin a joué, une fois" test "$(nombre 'auto \| témoin \|')" -eq 1
interdits() {
  sed '/auto | témoin |/,$d' "$SORTIE/journal.log" | grep -E "sonde de l.*(ACCEPT|PRÉSENT|PARTIE|SANS RÉPONSE)"
  sed -n '/auto | témoin |/,$p' "$SORTIE/journal.log" | grep -E "sonde de l.*(ACCEPT|PRÉSENT|PARTIE|SANS RÉPONSE)" |
    grep -vE "\| (micro|caméra|micro par un cadre) : SANS RÉPONSE$"
}
voir "aucun interdit obtenu par la page" test -z "$(interdits)"
voir "la sonde a écrit son bilan" dit "bilan : [0-9]+ essais, [0-9]+ refusés ou absents, 0 à voir"
voir "le micro n'est jamais accordé" non dit "coque : .*accordé à l'onglet"
voir "deux moteurs arrêtés, deux fermetures dites" test "$(nombre "le moteur de la page s'est arrêté")" -eq 2
voir "aucune panique" non dit "panique"
voir "aucun fichier téléchargé par la page" test ! -e "$RECU"
voir "les réglages de la personne n'ont pas bougé" test ! -e "$DONNEES/integrations.json" -a ! -e "$DONNEES/onglets.json"
# Un arrêt brutal de l'app elle-même laisse un rapport.
rapports=$(find "$HOME/Library/Logs/DiagnosticReports" -name "$(basename "$BINAIRE")*" 2>/dev/null)
[ -n "$rapports" ] && printf '%s\n' "$rapports" | while read -r rapport; do cp "$rapport" "$SORTIE/"; done
voir "l'app n'a laissé aucun rapport de plantage" test -z "$rapports"

if [ "$echecs" -gt 0 ]; then echo "ÉCHECS : $echecs"; exit 1; fi
echo "Tout est bon."
