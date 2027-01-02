#!/bin/bash
# Essai de démarrage de l'app Mac, avant la publication (#816) : de la 0.4.7 à la 0.4.10, l'app
# publiée ne s'ouvrait pas (binaire sans droit d'exécution, #756). Pour le .dmg (installation
# depuis le site) puis pour l'archive .app.tar.gz (mise à jour automatique), l'app est copiée
# comme le ferait l'agent, lancée par `open` (LaunchServices, comme un double clic), et doit
# vivre et ouvrir une fenêtre. Puis elle est fermée.
#
# Usage : outils/essai-demarrage-mac.sh dossier-de-sortie Alpaga.dmg [Alpaga.app.tar.gz]
# ARCHITECTURE=arm64 ou x86_64 : l'app, universelle, doit tourner dans cette moitié-là (#1648).
# Sortie : journal de l'app et capture de l'écran, pour chaque forme.
set -uo pipefail

SORTIE=$(mkdir -p "$1" && cd "$1" && pwd)
shift
[ "$#" -ge 1 ] || { echo "il faut au moins un .dmg" >&2; exit 2; }

# Les fenêtres à l'écran d'un processus : le nom du propriétaire et son pid se lisent sans le
# droit d'enregistrer l'écran.
FENETRES="$SORTIE/fenetres"
cat > "$FENETRES.swift" <<'SWIFT'
import CoreGraphics
import Foundation
let pid = Int(CommandLine.arguments[1])!
let liste = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
let siennes = liste.filter { ($0[kCGWindowOwnerPID as String] as? Int) == pid && ($0[kCGWindowLayer as String] as? Int) == 0 }
print(siennes.count)
SWIFT
swiftc -O -o "$FENETRES" "$FENETRES.swift" || { echo "ÉCHEC : compilation de l'outil des fenêtres"; exit 1; }

echec=0

essayer() { # essayer <forme> <Alpaga.app copiée>
  local forme=$1 app=$2 journal="$SORTIE/$1.log"
  echo "=== $forme : $app"
  local executable binaire
  executable=$(/usr/libexec/PlistBuddy -c "Print :CFBundleExecutable" "$app/Contents/Info.plist") || { echo "ÉCHEC ($forme) : Info.plist illisible"; return 1; }
  binaire="$app/Contents/MacOS/$executable"
  ls -l "$binaire"
  [ -x "$binaire" ] || { echo "ÉCHEC ($forme) : le binaire n'est pas exécutable (#756)"; return 1; }
  lipo -info "$binaire"
  codesign --verify --deep --strict "$app" || { echo "ÉCHEC ($forme) : signature invalide"; return 1; }

  # -n : une nouvelle instance ; -W non : open rend la main, l'app vit seule.
  open -n --env RUST_LOG=info --stdout "$journal" --stderr "$journal" "$app" || { echo "ÉCHEC ($forme) : open a refusé l'app"; return 1; }

  local pid="" fenetres=0
  for _ in $(seq 1 60); do
    pid=$(pgrep -f "^$binaire" | head -1)
    if [ -n "$pid" ]; then
      fenetres=$("$FENETRES" "$pid" 2>/dev/null || echo 0)
      [ "$fenetres" -gt 0 ] && break
    fi
    sleep 1
  done
  if [ -z "$pid" ]; then echo "ÉCHEC ($forme) : aucun processus"; tail -n 40 "$journal"; return 1; fi
  if [ "$fenetres" -eq 0 ]; then echo "ÉCHEC ($forme) : aucune fenêtre en 60 s"; screencapture -x "$SORTIE/$forme-echec.png"; tail -n 40 "$journal"; kill "$pid"; return 1; fi
  echo "Fenêtre ouverte (pid $pid, $fenetres fenêtre(s))."
  # « Arch=ARM64 » ou « Arch=x86_64 », sur la ligne du processus.
  local moitie
  moitie=$(lsappinfo list | sed -n "s/^ *pid = $pid .*Arch=\([A-Za-z0-9_]*\).*/\1/p" | tr '[:upper:]' '[:lower:]')
  echo "Moitié de l'app en marche : ${moitie:-illisible}"
  if [ -n "${ARCHITECTURE:-}" ] && [ "$moitie" != "$ARCHITECTURE" ]; then
    echo "ÉCHEC ($forme) : l'app tourne en « ${moitie:-illisible} », attendu « $ARCHITECTURE »"; kill "$pid"; return 1
  fi

  # L'interface a le temps de se charger, puis l'app doit vivre encore.
  sleep 10
  screencapture -x "$SORTIE/$forme.png" || true
  if ! kill -0 "$pid" 2>/dev/null; then echo "ÉCHEC ($forme) : l'app s'est arrêtée"; tail -n 40 "$journal"; return 1; fi
  echo "L'app vit toujours après 10 s."
  kill "$pid"
  for _ in $(seq 1 10); do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
  kill -9 "$pid" 2>/dev/null || true

  # Le mode d'essai de l'app (#836) : lancée en direct avec ALPAGA_ESSAI_DEMARRAGE, elle ouvre la
  # démo, attend que canaux et messages soient affichés, écrit une ligne JSON et sort (0 si prête,
  # 1 sinon, 2 si le fichier ne s'écrit pas). Exigé dès qu'un binaire connaît la variable.
  if grep -aq ALPAGA_ESSAI_DEMARRAGE "$binaire"; then
    local resultat="$SORTIE/$forme-essai.json" code="" version
    version=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$app/Contents/Info.plist")
    ALPAGA_ESSAI_DEMARRAGE="$resultat" "$binaire" >"$SORTIE/$forme-essai.log" 2>&1 &
    local essai=$!
    # 60 s dans l'app, plus une marge.
    for _ in $(seq 1 90); do kill -0 "$essai" 2>/dev/null || break; sleep 1; done
    if kill -0 "$essai" 2>/dev/null; then
      kill -9 "$essai"
      echo "ÉCHEC ($forme) : le mode d'essai n'a pas fini en 90 s"; tail -n 40 "$SORTIE/$forme-essai.log"; return 1
    fi
    wait "$essai"; code=$?
    echo "Mode d'essai : code $code, $(cat "$resultat" 2>/dev/null || echo 'aucun fichier')"
    if [ "$code" -ne 0 ] || ! jq -e --arg v "$version" '.pret == true and .version == $v and .canaux > 0 and .messages > 0' "$resultat" >/dev/null 2>&1; then
      echo "ÉCHEC ($forme) : la démo ne s'est pas affichée (version attendue : $version)"; tail -n 40 "$SORTIE/$forme-essai.log"; return 1
    fi
  else
    echo "Ce binaire n'a pas le mode d'essai (#836) : fenêtre seulement."
  fi
  # L'écran de secours (#1186), une fois : les deux formes portent la même app.
  if [ "$forme" = dmg ] && [ "${CI:-}" != true ]; then
    echo "Écran de secours : sauté hors de la CI, l'essai écrit dans les données de l'app."
  elif [ "$forme" = dmg ]; then
    "$(dirname "$0")/essai-ouvertures.sh" mac "$binaire" "$SORTIE" || return 1
  fi
  echo "OK ($forme)"
}

for paquet in "$@"; do
  [ -f "$paquet" ] || { echo "ÉCHEC : fichier absent : $paquet"; echec=1; continue; }
  copie=$(cd "$(mktemp -d)" && pwd -P)
  case "$paquet" in
    *.dmg)
      forme=dmg
      point=$(mktemp -d)
      if ! hdiutil attach -nobrowse -readonly -mountpoint "$point" "$paquet" >/dev/null; then echo "ÉCHEC : le .dmg ne se monte pas"; echec=1; continue; fi
      source=$(find "$point" -maxdepth 1 -name '*.app' | head -1)
      # ditto garde les droits et les liens, comme le glisser-déposer du Finder.
      [ -n "$source" ] && ditto "$source" "$copie/$(basename "$source")"
      hdiutil detach "$point" >/dev/null || hdiutil detach -force "$point" >/dev/null
      ;;
    *.app.tar.gz)
      forme=mise-a-jour
      tar -xzf "$paquet" -C "$copie"
      ;;
    *) echo "ÉCHEC : forme inconnue : $paquet"; echec=1; continue ;;
  esac
  app=$(find "$copie" -maxdepth 1 -name '*.app' | head -1)
  if [ -z "$app" ]; then echo "ÉCHEC ($forme) : aucune app dans $paquet"; echec=1; continue; fi
  essayer "$forme" "$app" || echec=1
done

exit "$echec"
