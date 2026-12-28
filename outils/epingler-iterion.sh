#!/usr/bin/env bash
# Épingle une version d'iterion, le moteur que la synthèse télécharge et lance (#1019) : télécharge ses
# binaires, fait vérifier leur signature par le script d'iterion, puis écrit leur taille et leur
# empreinte SHA-384 dans `src-tauri/src/iterion/pin.rs`. Alpaga ne lance qu'un binaire qui a
# cette taille et cette empreinte.
#
#   outils/epingler-iterion.sh vX.Y.Z /chemin/vers/iterion [dossier]
#
# - `/chemin/vers/iterion` : un checkout d'iterion de confiance, sur sa branche principale. Son
#   `scripts/ci/verify-release-cli.sh` exige que chaque binaire soit signé (cosign) par le
#   workflow de publication, lancé sur le tag, et que ce tag soit bien une version publiée. Le
#   vérificateur ne vient jamais du tag qu'on épingle : un tag piégé apporterait le sien.
# - `dossier` : où garder les binaires (environ 650 Mo). Sans lui, un dossier temporaire neuf.
#   Le script n'y supprime rien, et reprend les fichiers déjà là.
#
# Il faut gh, avec GH_TOKEN ou GITHUB_TOKEN, cosign, sha256sum, sha384sum et od.
#
# Après un épinglage, lancer à la main l'essai du vrai binaire, sur chaque système : il prouve,
# pour cette version et ce système, qu'iterion se lance et ne lit pas le `.env` posé plus haut.
# Il ne voit une lecture qu'à l'avertissement d'iterion sur le mandataire que ce `.env` déclare ;
# son témoin, lancé sans la barrière, montre que cet avertissement existe encore.
#   cargo test --manifest-path src-tauri/Cargo.toml --locked --lib vrai_iterion -- --ignored
set -euo pipefail
unset CDPATH

DEPOT=iterion-cloud/iterion
# Système et processeur comme Rust les nomme (`std::env::consts`), puis le binaire d'iterion.
# Alpaga est publié pour ces quatre cibles ; sous Windows sur ARM, c'est l'app x86-64 qui tourne.
CIBLES=(
  "linux x86_64 iterion-linux-amd64"
  "macos aarch64 iterion-darwin-arm64"
  "macos x86_64 iterion-darwin-amd64"
  "windows x86_64 iterion-windows-amd64.exe"
)

arret() {
  echo "epingler-iterion : $*" >&2
  exit 1
}

[ $# -ge 2 ] && [ $# -le 3 ] || arret "usage : $0 vX.Y.Z /chemin/vers/iterion [dossier]"
tag=$1
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || arret "« $tag » n'est pas une version vX.Y.Z"
verificateur=$2/scripts/ci/verify-release-cli.sh
[ -f "$verificateur" ] || arret "pas de vérificateur à $verificateur"
for outil in gh cosign sha256sum sha384sum od; do
  command -v "$outil" >/dev/null || arret "$outil manque"
done
[ -n "${GH_TOKEN:-${GITHUB_TOKEN:-}}" ] || arret "GH_TOKEN manque : le vérificateur lit le commit du tag par l'API"

racine=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
sortie=$racine/src-tauri/src/iterion/pin.rs
[ -d "$(dirname "$sortie")" ] || arret "dossier absent : $(dirname "$sortie")"

if [ $# -eq 3 ]; then
  dossier=$3
  mkdir -p "$dossier"
else
  dossier=$(mktemp -d "${TMPDIR:-/tmp}/epingler-iterion.XXXXXX")
fi
dossier=$(cd "$dossier" && pwd)

binaires=()
motifs=()
for cible in "${CIBLES[@]}"; do
  read -r _ _ nom <<<"$cible"
  binaires+=("$nom")
  motifs+=(--pattern "$nom" --pattern "$nom.sig" --pattern "$nom.pem")
done

echo "epingler-iterion : $tag dans $dossier" >&2
gh release download "$tag" --repo "$DEPOT" --dir "$dossier" --skip-existing "${motifs[@]}"

# Les octets $3 à $3+$2 du fichier $1, en hexadécimal.
octets() {
  od -An -v -tx1 -j"$3" -N"$2" "$1" | tr -d ' \n'
}

# Le fichier $3 est bien un programme pour le système $1 et le processeur $2. La signature
# prouve qui a publié un binaire, pas pour quelle plateforme : deux fichiers échangés sous le
# nom l'un de l'autre passeraient le vérificateur.
pour_la_cible() {
  local debut
  case "$1 $2" in
    # ELF, système System V (EI_OSABI à 0, celui du vrai binaire Linux), processeur x86-64.
    "linux x86_64") [ "$(octets "$3" 4 0)" = 7f454c46 ] && [ "$(octets "$3" 1 7)" = 00 ] && [ "$(octets "$3" 2 18)" = 3e00 ] ;;
    "macos aarch64") [ "$(octets "$3" 8 0)" = cffaedfe0c000001 ] ;;
    "macos x86_64") [ "$(octets "$3" 8 0)" = cffaedfe07000001 ] ;;
    "windows x86_64")
      [ "$(octets "$3" 2 0)" = 4d5a ] || return 1
      # L'en-tête PE est à l'adresse écrite, petit-boutiste, à l'octet 60.
      debut=$(octets "$3" 4 60)
      debut=$((16#${debut:6:2}${debut:4:2}${debut:2:2}${debut:0:2}))
      [ "$(octets "$3" 6 "$debut")" = 504500006486 ]
      ;;
    *) return 1 ;;
  esac
}

# Une ligne par binaire, « <sha256>  <nom> » : l'empreinte de la copie que cosign a vérifiée.
verifies=$(bash "$verificateur" "$tag" "$dossier" "${binaires[@]}")

entrees=""
for cible in "${CIBLES[@]}"; do
  read -r os arch nom <<<"$cible"
  fichier=$dossier/$nom
  attendu=$(awk -v nom="$nom" '$2 == nom { print $1 }' <<<"$verifies")
  [[ $attendu =~ ^[0-9a-f]{64}$ ]] || arret "le vérificateur n'a rien dit de $nom"
  # Le fichier haché ici est celui que le vérificateur a lu : même SHA-256, avant et après.
  avant=$(sha256sum <"$fichier" | awk '{ print $1 }')
  taille=$(wc -c <"$fichier" | tr -d '[:space:]')
  sha384=$(sha384sum <"$fichier" | awk '{ print $1 }')
  apres=$(sha256sum <"$fichier" | awk '{ print $1 }')
  [ "$avant" = "$attendu" ] && [ "$apres" = "$attendu" ] || arret "$nom a changé depuis sa vérification"
  pour_la_cible "$os" "$arch" "$fichier" || arret "$nom n'est pas un programme pour $os $arch"
  [[ $sha384 =~ ^[0-9a-f]{96}$ ]] || arret "sha384sum a rendu « $sha384 » pour $nom"
  [[ $taille =~ ^[1-9][0-9]*$ ]] || arret "taille illisible pour $nom : « $taille »"
  entrees+="    Asset {
        os: \"$os\",
        arch: \"$arch\",
        name: \"$nom\",
        size: $taille,
        sha384: \"$sha384\",
    },
"
done

cat >"$sortie" <<EOF
//! Version d'iterion épinglée. Fichier écrit par \`outils/epingler-iterion.sh\`, jamais à la
//! main : la signature de chaque binaire est vérifiée avant le calcul de son empreinte.

use super::Asset;

/// Version d'iterion que cette version d'Alpaga télécharge et lance.
pub(super) const VERSION: &str = "$tag";

/// Les binaires de cette version, par système et par processeur.
pub(super) const ASSETS: &[Asset] = &[
$entrees];
EOF

echo "epingler-iterion : $sortie écrit pour $tag ; les binaires restent dans $dossier" >&2
