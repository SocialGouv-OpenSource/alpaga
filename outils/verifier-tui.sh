#!/bin/bash
# Vérifie un binaire alpaga-tui avant de le joindre à une version (tui-version.yml, #1180) : il se
# lance, et répond le numéro attendu. Ni « --version » ni l'aide n'ouvrent de session.
#
# Usage : outils/verifier-tui.sh chemin/du/binaire 1.2.3
#
# Un binaire arm64 construit sur un Mac Intel ne peut pas s'y lancer : son numéro est alors cherché
# dans le fichier.
set -euo pipefail

erreur() { echo "::error::alpaga-tui : $*" >&2; exit 1; }

[ $# -eq 2 ] && [ -f "$1" ] && [ -n "$2" ] || erreur "il faut un binaire et un numéro de version : $*"
binaire=$1
numero=$2

if [ "$(uname -sm)" = "Darwin x86_64" ] && file -b "$binaire" | grep -q arm64; then
  LC_ALL=C grep -aqF "alpaga-tui $numero : " "$binaire" || erreur "le numéro $numero n'est pas dans $binaire."
  echo "::warning::alpaga-tui $numero : construit pour arm64 sur un Mac Intel, il n'a pas été lancé."
  exit 0
fi

chmod +x "$binaire"
version=$("$binaire" --version) || erreur "$binaire ne se lance pas."
[ "$version" = "alpaga-tui $numero" ] || erreur "« $version » au lieu de « alpaga-tui $numero »."
aide=$("$binaire" --help) || erreur "l'aide de $binaire échoue."
[[ "$aide" == "alpaga-tui $numero : "* ]] || erreur "l'aide ne donne pas le numéro $numero."
echo "Lancé sur $(uname -sm) : $version, et son aide."
