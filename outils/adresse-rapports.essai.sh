#!/bin/bash
# Essai de `outils/adresse-rapports.sh` (#1698), dans un dossier jetable, avec des clés fictives :
# ce qui est accepté, ce qui est refusé sans être affiché, ce que cargo en fait, et ce qui est
# retrouvé dans un binaire. Lancé par le workflow « Essais de la publication ».
set -euo pipefail
depot=$(cd "$(dirname "$0")/.." && pwd)
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
mkdir "$D/outils" "$D/.cargo" "$D/src"
cp "$depot/outils/adresse-rapports.sh" "$D/outils/"
cp "$depot/.cargo/config.toml" "$D/.cargo/"
cd "$D"
serveur=sentry.fabrique.social.gouv.fr
bonne="https://cle0fictive@$serveur/42"

rate() { echo "ÉCHEC : $1"; cat sortie 2>/dev/null || true; exit 1; }

# essai <titre> <code attendu> <adresse> : le fichier n'existe qu'avec une bonne adresse, et rien
# de ce qui est donné ne s'affiche.
essai() {
  local code=0
  ADRESSE=$3 outils/adresse-rapports.sh poser > sortie 2>&1 || code=$?
  [ "$code" = "$2" ] || rate "$1 : code $code, attendu $2"
  if grep -qi fictive sortie; then rate "$1 : l'adresse s'affiche"; fi
  echo "bon : $1"
}
refusee() { essai "$1" 1 "$2"; [ ! -e .cargo/rapports.toml ] || rate "$1 : un fichier reste"; }

essai "bonne adresse" 0 "$bonne"
grep -qxF "ALPAGA_RAPPORTS_ADRESSE = \"$bonne\"" .cargo/rapports.toml || rate "adresse mal rangée"
# Une mauvaise adresse, ou aucune, efface celle d'avant.
refusee "sans clé" "https://$serveur/fictive"
essai "bonne adresse, avec un retour à la ligne" 0 "$bonne"$'\n'
grep -qxF "ALPAGA_RAPPORTS_ADRESSE = \"$bonne\"" .cargo/rapports.toml || rate "retour à la ligne gardé"
essai "aucune adresse" 0 ""
[ ! -e .cargo/rapports.toml ] || rate "aucune adresse : un fichier reste"
refusee "sans HTTPS" "http://cle0fictive@$serveur/42"
refusee "autre serveur" "https://cle0fictive@exemple.invalid/42"
refusee "serveur qui commence pareil" "https://cle0fictive@$serveur.exemple.invalid/42"
refusee "point du nom remplacé" "https://cle0fictive@${serveur/./x}/42"
refusee "avec la clé secrète" "https://cle0fictive:secrete@$serveur/42"
refusee "sans projet" "https://cle0fictive@$serveur/"
refusee "avec un paramètre" "https://cle0fictive@$serveur/42?fictive=1"
refusee "un guillemet et un second réglage" "$bonne"$'"\n[build]\nrustc = "fictive'
refusee "une ligne avant" $'fictive\n'"$bonne"

# Ce que cargo donne au code, et ce que le script retrouve dans le binaire.
printf '[package]\nname = "essai"\nversion = "0.0.0"\nedition = "2021"\n' > Cargo.toml
printf 'fn main() { println!("{:?}", option_env!("ALPAGA_RAPPORTS_ADRESSE")); }\n' > src/main.rs
cp "$depot/rust-toolchain.toml" .
binaire=target/debug/essai
compiler() { cargo build -q --offline > sortie 2>&1 || rate "cargo"; "$binaire"; }
[ "$(compiler)" = None ] || rate "sans adresse, le code en voit une"
outils/adresse-rapports.sh verifier "$binaire" > sortie 2>&1 || rate "éteint : rien à vérifier"
ADRESSE=$bonne outils/adresse-rapports.sh poser > /dev/null
if outils/adresse-rapports.sh verifier "$binaire" > sortie 2>&1; then rate "adresse absente du binaire, et acceptée"; fi
[ "$(env -i HOME="$HOME" PATH="$PATH" cargo run -q --offline)" = "Some(\"$bonne\")" ] || rate "avec adresse, le code ne la voit pas"
outils/adresse-rapports.sh verifier "$binaire" > sortie 2>&1 || rate "adresse présente, et refusée"
if grep -qi fictive sortie; then rate "la vérification affiche l'adresse"; fi
echo "bon : cargo et le binaire"

# Un paquet de téléphone est une archive.
mkdir -p lib/arm64-v8a vide && cp "$binaire" lib/arm64-v8a/libessai.so && echo rien > vide/rien
zip -qr bon.apk lib && zip -qr bon.ipa lib && zip -qr mauvais.apk vide
outils/adresse-rapports.sh verifier bon.apk bon.ipa > sortie 2>&1 || rate "adresse non trouvée dans un paquet"
if outils/adresse-rapports.sh verifier bon.apk mauvais.apk > sortie 2>&1; then rate "paquet sans adresse accepté"; fi
if outils/adresse-rapports.sh verifier absent.apk > sortie 2>&1; then rate "fichier absent accepté"; fi
echo "bon : paquets de téléphone"
echo "Tous les essais sont bons."
