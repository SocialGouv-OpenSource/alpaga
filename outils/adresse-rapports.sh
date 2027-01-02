#!/bin/bash
# L'adresse d'envoi des rapports d'erreur, donnée à la construction (#1698). docs/sentry.md dit qui
# la crée, et où.
#
# Usage :
#   ADRESSE=… outils/adresse-rapports.sh poser
#       Avant la compilation. Range l'adresse dans .cargo/rapports.toml, que .cargo/config.toml
#       inclut : cargo la donne au code comme ALPAGA_RAPPORTS_ADRESSE. Sans adresse, le fichier
#       n'existe pas, et l'app est exactement celle d'aujourd'hui.
#   outils/adresse-rapports.sh verifier <binaire, .apk ou .ipa>…
#       Après la compilation : l'adresse posée est bien dans ce qui est livré. Le moteur, lui, se
#       tait quand elle manque ou qu'elle est mal écrite.
#
# Un fichier, et non une variable d'environnement : pour les téléphones, Tauri appelle cargo par
# Gradle ou par Xcode, qui ne transmettent pas les variables qu'ils ne connaissent pas.
#
# L'adresse ne s'affiche jamais, même refusée : les journaux du dépôt sont publics.
# Essais : outils/adresse-rapports.essai.sh.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/.."

# Le seul serveur admis : une adresse collée par erreur enverrait les rapports des agents ailleurs.
serveur=sentry.fabrique.social.gouv.fr
fichier=.cargo/rapports.toml

erreur() { echo "::error::Rapports d'erreur : $*" >&2; exit 1; }

poser() {
  local adresse
  rm -f "$fichier"
  # Sans les retours à la ligne de la fin, qu'un copier-coller ajoute.
  adresse=$(printf '%s' "${ADRESSE:-}")
  if [ -z "$adresse" ]; then
    echo "Rapports d'erreur : éteints, aucune adresse donnée à cette construction."
    return
  fi
  # La forme que lit src-tauri/src/rapports/envoi.rs : une clé, un projet, rien d'autre.
  [[ "$adresse" =~ ^https://[A-Za-z0-9]+@${serveur//./\\.}/[A-Za-z0-9]+$ ]] ||
    erreur "l'adresse donnée n'a pas la forme https://<clé>@$serveur/<projet>. La recopier depuis « Client Keys (DSN) », sans la clé secrète."
  (umask 077 && printf '[env]\nALPAGA_RAPPORTS_ADRESSE = "%s"\n' "$adresse" > "$fichier")
  echo "Rapports d'erreur : adresse posée pour cette construction."
}

verifier() {
  local adresse livre ou
  [ $# -ge 1 ] || erreur "aucun fichier à vérifier."
  if [ ! -f "$fichier" ]; then
    echo "Rapports d'erreur : éteints, rien à vérifier."
    return
  fi
  adresse=$(sed -n 's/^ALPAGA_RAPPORTS_ADRESSE = "\(.*\)"$/\1/p' "$fichier")
  [ -n "$adresse" ] || erreur "$fichier ne porte pas d'adresse."
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  for livre in "$@"; do
    [ -f "$livre" ] || erreur "fichier absent : $livre"
    ou=$livre
    case "$livre" in
      *.apk | *.ipa) ou=$(mktemp -d "$tmp/XXXXXX"); unzip -q "$livre" -d "$ou" ;;
    esac
    # L'adresse par l'entrée standard : elle n'apparaît pas dans la liste des processus.
    printf '%s\n' "$adresse" | grep -raqF -f - -- "$ou" ||
      erreur "l'adresse posée n'est pas dans $livre : cette version n'enverrait rien, sans le dire."
    echo "Rapports d'erreur : adresse présente dans $livre."
  done
}

case "${1:-}" in
  poser) poser ;;
  verifier) shift; verifier "$@" ;;
  *) echo "usage : ADRESSE=… $0 poser | $0 verifier <fichier>…" >&2; exit 2 ;;
esac
