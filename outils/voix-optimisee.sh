#!/usr/bin/env bash
# Sous Windows, le moteur de la voix (CTranslate2 et ruy, par la crate ct2rs-sys) a-t-il été
# compilé optimisé ? À lancer après la compilation ; échoue si ce n'est pas prouvé.
#
# MSBuild note la ligne passée à cl.exe pour chaque fichier (CL.command.*.tlog, en UTF-16). C'est
# elle qui est lue, et non le réglage qu'on a demandé : chaque ligne doit porter /O2, NDEBUG et
# /MT, sans option contraire, et chaque bibliothèque produite doit avoir les siennes.
#
# Usage : voix-optimisee.sh <dossier « build » de cargo, par exemple target/release/build>
set -euo pipefail
export LC_ALL=C
echouer() { echo "ÉCHEC : $1" >&2; exit 1; }
compter() { wc -l < "$1" | tr -d ' '; }
[ $# = 1 ] || echouer "usage : voix-optimisee.sh <dossier « build » de cargo>"
# cl.exe lit aussi ces variables, et MSBuild n'en note rien.
[ -z "${CL:-}${_CL_:-}" ] || echouer "CL ou _CL_ est posée : les lignes notées ne disent pas tout"

travail=$(mktemp -d)
trap 'rm -rf "$travail"' EXIT
journaux=$travail/journaux bibliotheques=$travail/bibliotheques lignes=$travail/lignes
: > "$lignes"
# CMakeFiles : les essais de CMake lui-même, pas la bibliothèque.
find "$1"/ct2rs-sys-*/out/build -iname 'CL.command.*.tlog' -not -path '*/CMakeFiles/*' > "$journaux" &&
  find "$1"/ct2rs-sys-*/out/build -iname '*.lib' -not -path '*/CMakeFiles/*' > "$bibliotheques" ||
  echouer "dossier de compilation de ct2rs-sys illisible dans $1"
if [ ! -s "$journaux" ]; then
  # De quoi comprendre, si MSBuild les nomme un jour autrement.
  find "$1"/ct2rs-sys-*/out/build -iname '*.tlog' | sed -n 1,20p >&2
  echouer "aucune ligne de compilation notée par MSBuild"
fi
[ -s "$bibliotheques" ] || echouer "aucune bibliothèque produite"

# Une ligne par compilation : le projet, ses fichiers, ses options.
while IFS= read -r journal; do
  projet=$(printf '%s\n' "$journal" | sed -E 's#^.*/([^/]+)\.dir/.*$#\1#')
  tr -d '\000\r\377\376' < "$journal" | awk -v projet="$projet" '
    /^\^/ { fichiers = toupper(substr($0, 2)); next }
    NF { print projet "\t" fichiers "\t" $0; vu = 1 }
    END { exit !vu }' >> "$lignes" || echouer "journal illisible ou vide : $journal"
done < "$journaux"

awk -F '\t' '{
  options = " " toupper($3) " "
  if (options !~ / [\/-]O2 / || options !~ / [\/-]MT / || options !~ /[\/-]D ?"?NDEBUG"? / ||
      options ~ / [\/-](OD|O1|OB0|MD|MDD|MTD|RTC[1SUC]+) /) print
}' "$lignes" > "$travail/fautives"
if [ -s "$travail/fautives" ]; then
  sed -n 1,3p "$travail/fautives" >&2
  echouer "$(compter "$travail/fautives") ligne(s) sur $(compter "$lignes") sans /O2, NDEBUG et /MT, ou avec une option contraire"
fi

while IFS= read -r bibliotheque; do
  nom=$(basename "$bibliotheque")
  awk -F '\t' -v nom="${nom%.*}" 'toupper($1) == toupper(nom) { vu = 1 } END { exit !vu }' "$lignes" ||
    echouer "aucune ligne de compilation pour $nom"
done < "$bibliotheques"

# La ligne d'un fichier, telle que cl.exe l'a reçue ; échoue s'il n'a pas le jeu d'instructions.
montrer() { # fichier, jeu d'instructions, nom à écrire
  local options
  options=$(awk -F '\t' -v fichier="\\\\$1|" -v jeu=" /ARCH:$2 " '
    index($2 "|", fichier) && index(" " toupper($3) " ", jeu) && !vu++ { print $3 }' "$lignes")
  [ -n "$options" ] || echouer "$1 n'est pas compilé avec /arch:$2"
  printf '\n%s (%s) :\n\n```\n%s\n```\n' "$3" "$2" "$options" >> "$travail/preuve"
}
printf '\nOptimisation prouvée : %s lignes de compilation, toutes avec /O2, NDEBUG et /MT, pour %s bibliothèques.\n' \
  "$(compter "$lignes")" "$(compter "$bibliotheques")" > "$travail/preuve"
montrer KERNELS_AVX2.CC AVX2 "Noyau de CTranslate2"
montrer KERNELS_AVX512.CC AVX512 "Noyau de CTranslate2"
montrer KERNEL_AVX2_FMA.CC AVX2 "Noyau de ruy"
montrer KERNEL_AVX512.CC AVX512 "Noyau de ruy"
tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}" < "$travail/preuve"
