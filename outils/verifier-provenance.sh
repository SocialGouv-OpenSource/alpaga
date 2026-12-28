#!/usr/bin/env bash
# Vérifie l'attestation d'origine des fichiers d'une version (#1477), juste après l'avoir faite.
# Ne bloque jamais : aucune app installée ne lit cette attestation, et le service de signature peut
# être en panne le jour d'un correctif urgent. Un manque se voit dans un avertissement.
#
# Usage : outils/verifier-provenance.sh <attestation> <workflow> <fichier>…
#   attestation : le fichier que l'action a écrit, vide si elle a échoué
#   workflow    : le fichier du workflow qui a signé, par exemple build.yml
# Lit GITHUB_REPOSITORY et GITHUB_REF.
set -uo pipefail

[ $# -ge 3 ] || { echo "usage : verifier-provenance.sh <attestation> <workflow> <fichier>…" >&2; exit 2; }
attestation=$1
workflow=$2
shift 2

if [ -z "$attestation" ] || [ ! -s "$attestation" ]; then
  echo "::warning title=Version sans attestation d'origine::L'attestation a échoué : les fichiers sont publiés sans elle (docs/securite.md)."
  exit 0
fi
manque=0
for fichier in "$@"; do
  if gh attestation verify "$fichier" --bundle "$attestation" --repo "$GITHUB_REPOSITORY" \
    --signer-workflow "$GITHUB_REPOSITORY/.github/workflows/$workflow" --source-ref "$GITHUB_REF" >/dev/null; then
    echo "Origine attestée : $fichier"
  else
    echo "::warning title=Attestation d'origine refusée::$fichier"
    manque=$((manque + 1))
  fi
done
echo "$(($# - manque)) fichier(s) sur $# attesté(s)."
