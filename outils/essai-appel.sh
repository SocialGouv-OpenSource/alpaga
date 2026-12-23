#!/usr/bin/env bash
# Les appels, à l'essai (rien ici ne se distribue) : construit sur ce Mac la
# version d'essai d'Alpaga, qui rejoint un appel Tchap avec Element Call embarqué.
#
#   bash outils/essai-appel.sh
#
# - Element Call embarqué (AGPL) est téléchargé depuis npm, dans la version que
#   Tchap web utilise, vérifié par son empreinte, et posé dans
#   src-tauri/essai/element-call/ (hors de git). Il n'entre que dans l'app
#   construite ici, qui ne sort pas de ce Mac.
# - L'app porte son propre identifiant (fr.gouv.social.alpaga.essai-appel) :
#   son dossier de données, son trousseau et son lien de retour de connexion ne
#   sont pas ceux de l'app installée.
#
# La machine est partagée : CARGO_BUILD_JOBS=4, et on attend si la charge dépasse 40.
set -euo pipefail
cd "$(dirname "$0")/.."

paquet=@element-hq/element-call-embedded
version=0.30.2
# Empreinte publiée par le registre npm (`npm view $paquet@$version dist.integrity`).
empreinte='sha512-jAkOtvWTe+PQzOdQ7kPS/k9XzmnmifhX8h9pw5CMljy7TUhEgHru+YSR5iH0vOjFPXlACTz6YuU3A3SjhnSTOA=='
cible=src-tauri/essai/element-call

if [ ! -f "$cible/index.html" ] || [ "$(cat "$cible/.version" 2>/dev/null)" != "$version" ]; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  (cd "$tmp" && npm pack "$paquet@$version" --silent >/dev/null)
  archive=$(ls "$tmp"/*.tgz)
  lue="sha512-$(openssl dgst -sha512 -binary "$archive" | base64 | tr -d '\n')"
  if [ "$lue" != "$empreinte" ]; then
    echo "Empreinte inattendue pour $paquet@$version : $lue" >&2
    exit 1
  fi
  mkdir "$tmp/extrait"
  tar -xzf "$archive" -C "$tmp/extrait"
  rm -rf "$cible"
  mkdir -p "$cible"
  cp -R "$tmp/extrait/package/dist/." "$cible/"
  cp "$tmp/extrait/package/LICENSE-AGPL-3.0" "$cible/"
  # Les cartes de sources ne servent pas à l'app (13 Mo).
  find "$cible" -name '*.map' -delete
  echo "$version" > "$cible/.version"
  echo "Element Call embarqué $version : $(du -sh "$cible" | cut -f1) dans $cible"
fi

# `ESSAI_SANS_CONSTRUIRE=1` : seulement le paquet d'Element Call.
if [ -n "${ESSAI_SANS_CONSTRUIRE:-}" ]; then exit 0; fi

charge() { uptime | sed -E 's/.*load averages?: ([0-9]+)[.,].*/\1/'; }
while [ "$(charge)" -gt 40 ]; do
  echo "Charge de la machine : $(charge). On attend qu'elle repasse sous 40."
  sleep 60
done

CARGO_BUILD_JOBS=4 npm run tauri build -- \
  --features essai-appel \
  --config src-tauri/tauri.essai-appel.conf.json \
  --no-bundle

# L'app en place est peut-être en cours d'essai : on ne la remplace pas sous les doigts de
# la personne. Relancer le script plus tard ne recompile rien.
app="${CARGO_TARGET_DIR:-$PWD/src-tauri/target}/release/bundle/macos/Alpaga Essai Appel.app"
if pgrep -f "$app/Contents/MacOS" >/dev/null; then
  echo "L'app d'essai tourne : elle n'est pas remplacée. Le binaire est compilé, relancer ce script une fois l'app quittée." >&2
  exit 3
fi
npm run tauri bundle -- \
  --features essai-appel \
  --config src-tauri/tauri.essai-appel.conf.json \
  --bundles app
echo
echo "Version d'essai : $app"
codesign -d --entitlements - "$app" 2>/dev/null | grep -c "device\." | sed 's/^/Droits micro et caméra dans la signature : /'
