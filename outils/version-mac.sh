#!/bin/bash
# Construit sur ce Mac l'app Mac d'une version (.dmg universel, signature ad hoc, comme le faisait
# la CI), la vérifie, puis la dépose dans le brouillon de cette version, dans les versions du
# dépôt alpaga, que le job « publication » a créé avec les fichiers Windows.
#
# Usage, depuis une copie propre au commit du tag :
#   outils/version-mac.sh v0.2.0            construit, vérifie et dépose
#   outils/version-mac.sh v0.2.0 --deposer  dépose le .dmg déjà construit et vérifié
#
# Prérequis : la cible Intel de Rust (rustup target add x86_64-apple-darwin) et gh connecté à
# un compte qui peut écrire dans le dépôt alpaga.
set -euo pipefail

TAG=${1:?Usage : outils/version-mac.sh vX.Y.Z [--deposer]}
MODE=${2:-}
DEPOT=SocialGouv-OpenSource/alpaga
LSREG=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

cd "$(git rev-parse --show-toplevel)"
SORTIE=src-tauri/target/universal-apple-darwin/release/bundle
PRET="$SORTIE/Alpaga-macOS.dmg"

erreur() { echo "Erreur : $*" >&2; exit 1; }

# Vérifie le .dmg : signature ad hoc valide sur les deux architectures, version du tag, macOS 11.
verifier() {
  local dmg=$1 point
  hdiutil verify -quiet "$dmg" || erreur "somme de contrôle du .dmg invalide"
  point=$(mktemp -d)
  hdiutil attach -nobrowse -readonly -noautoopen -quiet -mountpoint "$point" "$dmg"
  local app="$point/Alpaga.app" bin="$point/Alpaga.app/Contents/MacOS/alpaga" ok=1
  codesign --verify --deep --strict --all-architectures "$app" || ok=0
  # Sortie lue d'abord : avec pipefail, `codesign | grep -q` échoue au hasard (SIGPIPE).
  local infos
  infos=$(codesign -dv "$app" 2>&1)
  grep -q '^Signature=adhoc$' <<<"$infos" || { echo "signature pas ad hoc" >&2; ok=0; }
  local version
  version=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$app/Contents/Info.plist")
  [ "v$version" = "$TAG" ] || { echo "version de l'app : $version" >&2; ok=0; }
  # lipo -verify_arch n'accepte qu'une architecture à la fois.
  for arch in arm64 x86_64; do
    if lipo "$bin" -verify_arch "$arch"; then
      grep -q 'minos 11\.0$' <<<"$(vtool -arch "$arch" -show-build "$bin")" || { echo "minimum macOS de $arch" >&2; ok=0; }
    else
      echo "architecture $arch absente : $(lipo -archs "$bin")" >&2
      ok=0
    fi
  done
  hdiutil detach -quiet "$point"
  rmdir "$point"
  [ "$ok" = 1 ] || erreur "le .dmg ne passe pas les vérifications"
  echo "Vérifié : $dmg (version ${TAG#v}, x86_64 et arm64, ad hoc, macOS 11 minimum)"
  shasum -a 256 "$dmg"
}

if [ "$MODE" != "--deposer" ]; then
  # Copie propre au commit du tag.
  git fetch --quiet origin "refs/tags/$TAG:refs/tags/$TAG" || erreur "tag $TAG introuvable sur origin"
  [ "$(git rev-parse HEAD)" = "$(git rev-parse "$TAG^{commit}")" ] || erreur "la copie n'est pas au commit de $TAG"
  [ -z "$(git status --porcelain)" ] || erreur "la copie a des changements : partir d'une copie propre"
  [ "v$(node -p "require('./src-tauri/tauri.conf.json').version")" = "$TAG" ] ||
    erreur "le tag ne correspond pas à la version de src-tauri/tauri.conf.json"
  grep -qx x86_64-apple-darwin <<<"$(rustup target list --installed)" ||
    erreur "cible Intel absente : rustup target add x86_64-apple-darwin"

  npm ci
  rm -rf "$SORTIE"
  # CI=true : comme sur GitHub, le bundler ne fait pas mettre en page le .dmg par le Finder (pas de
  # demande d'automatisation). Signature ad hoc : le certificat Apple Development ne sert pas à
  # distribuer.
  CI=true APPLE_SIGNING_IDENTITY=- npm run tauri -- build --target universal-apple-darwin --bundles dmg

  # L'app intermédiaire est enregistrée par LaunchServices : elle capterait les liens
  # fr.gouv.social.alpaga://. On la retire.
  "$LSREG" -u "$SORTIE/macos/Alpaga.app" || true
  rm -rf "$SORTIE/macos"

  dmgs=("$SORTIE"/dmg/*.dmg)
  [ "${#dmgs[@]}" = 1 ] && [ -f "${dmgs[0]}" ] || erreur "il faut un seul .dmg dans $SORTIE/dmg"
  mv "${dmgs[0]}" "$PRET"
fi

[ -f "$PRET" ] || erreur "pas de .dmg construit : lancer d'abord sans --deposer"
verifier "$PRET"

# Le brouillon est créé par le job « publication » de la CI, avec les fichiers Windows.
if ! brouillon=$(gh release view "$TAG" -R "$DEPOT" --json isDraft -q .isDraft 2>/dev/null); then
  echo "Pas encore de brouillon $TAG dans $DEPOT : attendre la fin du job « publication »,"
  echo "puis lancer : outils/version-mac.sh $TAG --deposer"
  exit 0
fi
[ "$brouillon" = "true" ] || erreur "la version $TAG est déjà publiée : rien n'est remplacé"
gh release upload "$TAG" "$PRET" -R "$DEPOT" --clobber
gh release view "$TAG" -R "$DEPOT" --json assets -q '.assets[].name'
