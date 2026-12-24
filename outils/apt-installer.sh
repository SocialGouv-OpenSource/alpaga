#!/bin/bash
# Installe des paquets Ubuntu sur un runner de GitHub, sans jamais attendre un miroir qui traîne.
#
# Le miroir du runner s'effondre parfois en plein téléchargement : ce qui prend 3 à 5 s en prend
# alors 900, et retient toute la file de fusion (22 et 23/12). apt ne change de miroir que sur
# une erreur, jamais parce que le débit baisse, et une nouvelle connexion au même miroir n'a pas
# suffi (#479). Le script télécharge donc d'abord, sous un délai, et change de miroir à chaque
# dépassement. apt garde les paquets reçus et vérifie les signatures d'Ubuntu quel que soit le
# miroir. L'installation ne vient qu'ensuite, sans délai : dpkg n'est jamais interrompu.
#
# Relevé du 23/12, 135 à 212 Mo : miroir du runner, 3 à 5 s (45 une fois) ; les deux autres, 5 à
# 58 s. Au pire : 6 min 30, puis un échec qui le dit.
#
# Usage : outils/apt-installer.sh [--mettre-a-jour] [paquet…]
#   --mettre-a-jour : seulement les listes de paquets. Un appel suivant avec APT_A_JOUR=1 ne les
#   relit pas.
# Prérequis : apt-get, timeout et sudo sans mot de passe, comme sur les runners Ubuntu de GitHub.
set -euo pipefail

miroirs=("" https://archive.ubuntu.com/ubuntu/ https://mirrors.edge.kernel.org/ubuntu/)
delais=("${APT_PREMIER_DELAI:-40}" 120 120)
liste_miroirs=/etc/apt/apt-mirrors.txt
a_jour=${APT_A_JOUR:-}
[ "${1:-}" != --mettre-a-jour ] || shift
paquets=("$@")

# borne <délai> <commande…> : 1 si le délai est dépassé ; toute autre erreur arrête le script.
borne() {
  local delai=$1 code=0; shift
  # -k 10 : arrêt forcé si apt-get est encore là 10 s après le délai (code 137, sinon 124).
  sudo timeout -k 10 "$delai" "$@" || code=$?
  case "$code" in
    0) ;;
    124 | 137) return 1 ;;
    *) echo "::error::Échec d'apt (code $code) : $*"; exit 1 ;;
  esac
}
telecharger() {
  [ -n "$a_jour" ] || borne "$1" apt-get update || return 1
  a_jour=1
  [ ${#paquets[@]} -eq 0 ] || borne "$1" apt-get install -y --no-install-recommends --download-only "${paquets[@]}"
}

for i in "${!miroirs[@]}"; do
  if [ -n "${miroirs[$i]}" ]; then
    echo "::warning title=Miroir Ubuntu::Téléchargement trop lent, coupé après ${delais[$((i - 1))]} s : reprise sur ${miroirs[$i]}."
    echo "${miroirs[$i]}" | sudo tee "$liste_miroirs" > /dev/null
  fi
  if telecharger "${delais[$i]}"; then
    [ ${#paquets[@]} -eq 0 ] || sudo apt-get install -y --no-install-recommends "${paquets[@]}"
    exit 0
  fi
done
echo "::error title=Miroir Ubuntu::Trois miroirs trop lents : relancer ce job, le code n'y est pour rien."
exit 1
