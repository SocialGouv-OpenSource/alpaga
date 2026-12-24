#!/usr/bin/env bash
# Sous Windows, le moteur de la voix (CTranslate2 et ruy, par la crate ct2rs-sys) a-t-il été
# compilé optimisé ? À lancer après la compilation.
#
# MSBuild note la ligne passée à cl.exe pour chaque fichier (CL.command.*.tlog, en UTF-16). C'est
# elle qui est lue, et non le réglage qu'on a demandé : chaque ligne doit porter /O2, NDEBUG et
# /MT, sans option contraire, et chaque bibliothèque produite doit avoir les siennes.
#
# Usage : voix-optimisee.sh <dossier de cargo, par exemple target/release/build>
# Toutes les compilations de ct2rs-sys qui s'y trouvent sont lues, où que cargo les range.
# Sortie : 0, c'est prouvé ; 1, une ligne lue dit le contraire ; 2, la preuve n'a pas pu être lue.
set -euo pipefail
export LC_ALL=C
travail=$(mktemp -d) || exit 2
# Tout arrêt imprévu vaut 2 : 1 ne sort que d'une ligne vraiment lue.
sortie=2
trap 'rm -rf "$travail"; exit "$sortie"' EXIT
compter() { wc -l < "$1" | tr -d ' '; }
decoder() { tr -d '\000\r\377\376\357\273\277' < "$1"; }
dossiers=$travail/dossiers journaux=$travail/journaux bibliotheques=$travail/bibliotheques lignes=$travail/lignes
touch "$dossiers" "$journaux" "$bibliotheques" "$lignes"

# La preuve ne se lit pas : de quoi corriger ce script sans refaire la compilation.
illisible() {
  local dossier journal # $1 : la raison
  {
    if [ -s "$dossiers" ]; then
      echo "Dossiers *.tlog, 50 lignes au plus :"
      while IFS= read -r dossier; do
        find "$dossier" -path '*.tlog*' -not -path '*/CMakeFiles/*' -exec ls -ld {} + || true
      done < "$dossiers" | sed -n 1,50p
      journal=$(sed -n 1p "$journaux")
      if [ -n "$journal" ]; then
        echo "Début de $journal, en octets puis en texte :"
        od -c "$journal" | sed -n 1,4p || true
        decoder "$journal" | sed -n 1,4p | cut -c 1-1500 || true
      fi
    else
      echo "Dossiers de « $racine », 50 lignes au plus :"
      find "$racine" -maxdepth 4 -type d | sed -n 1,50p || true
    fi
    echo "PREUVE ILLISIBLE : $1"
  } >&2
  exit
}

racine=${1:-}
[ $# = 1 ] && [ -d "$racine" ] || { echo "PREUVE ILLISIBLE : usage : voix-optimisee.sh <dossier de cargo>" >&2; exit; }
# CMakeCache.txt marque un dossier de compilation. CMakeFiles : les essais de CMake lui-même.
find "$racine" -path '*ct2rs-sys*' -name CMakeCache.txt -not -path '*/CMakeFiles/*' > "$travail/caches" || true
sed 's#/CMakeCache\.txt$##' "$travail/caches" > "$dossiers"
[ -s "$dossiers" ] || illisible "aucune compilation de ct2rs-sys dans $racine"
# Ce qui empêche de lire toute la preuve. Retenu, et dit après les lignes lues : une seule qui
# n'est pas optimisée l'emporte.
manque=
# cl.exe lit aussi ces variables, et MSBuild n'en note rien.
[ -z "${CL:-}${_CL_:-}" ] || manque="CL ou _CL_ est posée, les lignes notées ne disent pas tout"

while IFS= read -r dossier; do
  find "$dossier" -iname 'CL.command.*.tlog' -type f -not -path '*/CMakeFiles/*' > "$travail/siens" || true
  [ -s "$travail/siens" ] || manque="aucune ligne de compilation notée par MSBuild dans $dossier"
  cat "$travail/siens" >> "$journaux"
  find "$dossier" -iname '*.lib' -type f -not -path '*/CMakeFiles/*' >> "$bibliotheques" || true
done < "$dossiers"

# Une ligne par compilation : le projet, ses fichiers, ses options. Un journal vide ne dit rien,
# et n'est pas une faute : s'il en manque un, sa bibliothèque se retrouve sans ligne plus bas.
# Une ligne de cl.exe porte toujours /c : sinon, ce n'est pas ce qu'on croit lire.
while IFS= read -r journal; do
  projet=$(printf '%s\n' "$journal" | sed -E 's#^.*/([^/]+)\.dir/.*$#\1#; s#^.*/([^/]+)\.tlog/[^/]*$#\1#')
  decoder "$journal" | awk -v projet="$projet" '
    /^\^/ { fichiers = toupper(substr($0, 2)); next }
    (" " $0 " ") ~ / [\/-]c / { print projet "\t" fichiers "\t" $0; next }
    NF { faux = 1 }
    END { exit faux }' >> "$lignes" || manque="journal illisible, ou d'une autre forme : $journal"
done < "$journaux"

awk -F '\t' '{
  options = " " toupper($3) " "
  if (options !~ / [\/-]O2 / || options !~ / [\/-]MT / || options !~ / [\/-]D ?"?NDEBUG[" =]/ ||
      options ~ / [\/-](OD|O1|OB0|MD|MDD|MTD|RTC[1SUC]+) /) print
}' "$lignes" > "$travail/fautives"
if [ -s "$travail/fautives" ]; then
  sed -n 1,3p "$travail/fautives" >&2
  echo "ÉCHEC : $(compter "$travail/fautives") ligne(s) sur $(compter "$lignes") sans /O2, NDEBUG et /MT, ou avec une option contraire" >&2
  sortie=1
  exit
fi
[ -z "$manque" ] || illisible "$manque"
[ -s "$lignes" ] || illisible "les journaux de MSBuild sont vides"

# Chaque bibliothèque a ses lignes. Son nom est celui de son projet, ou celui que le projet lui donne.
connu() { awk -F '\t' -v nom="$1" 'toupper($1) == toupper(nom) { vu = 1 } END { exit !vu }' "$lignes"; }
while IFS= read -r bibliotheque; do
  nom=$(basename "$bibliotheque")
  nom=${nom%.*}
  connu "$nom" && continue
  trouve=
  while IFS= read -r dossier; do
    find "$dossier" -name '*.vcxproj' -exec grep -l "<TargetName[^>]*>$nom</TargetName>" {} + || true
  done < "$dossiers" > "$travail/projets"
  while IFS= read -r projet; do
    if connu "$(basename "$projet" .vcxproj)"; then trouve=1; fi
  done < "$travail/projets"
  [ -n "$trouve" ] || illisible "aucune ligne de compilation pour $bibliotheque"
done < "$bibliotheques"

# La ligne d'un noyau, telle que cl.exe l'a reçue ; à défaut, une autre ligne de sa bibliothèque.
montrer() { # projets (début du nom), fichier, jeu d'instructions, nom à écrire
  local options
  options=$(awk -F '\t' -v fichier="\\\\$2|" -v jeu=" /ARCH:$3 " '
    index($2 "|", fichier) && index(" " toupper($3) " ", jeu) && !vu++ { print $3 }' "$lignes")
  if [ -n "$options" ]; then
    printf '\n%s (%s) :\n\n```\n%s\n```\n' "$4" "$3" "$options"
    return
  fi
  options=$(awk -F '\t' -v debut="$1" 'index($1, debut) == 1 && !vu++ { print $3 }' "$lignes")
  [ -n "$options" ] || return 1
  printf '\nATTENTION : %s compilé avec /arch:%s introuvable. Une autre ligne de sa bibliothèque :\n\n```\n%s\n```\n' "$2" "$3" "$options"
}
{
  printf '\nOptimisation prouvée : %s lignes de compilation, toutes avec /O2, NDEBUG et /MT, pour %s bibliothèque(s).\n' \
    "$(compter "$lignes")" "$(compter "$bibliotheques")"
  montrer ctranslate2 KERNELS_AVX2.CC AVX2 "Noyau de CTranslate2" &&
    montrer ctranslate2 KERNELS_AVX512.CC AVX512 "Noyau de CTranslate2" &&
    montrer ruy KERNEL_AVX2_FMA.CC AVX2 "Noyau de ruy" &&
    montrer ruy KERNEL_AVX512.CC AVX512 "Noyau de ruy"
} > "$travail/preuve" || illisible "aucune ligne de compilation de CTranslate2 ou de ruy"
cat "$travail/preuve"
cat "$travail/preuve" >> "${GITHUB_STEP_SUMMARY:-/dev/null}" || true
sortie=0
