#!/usr/bin/env bash
# La preuve d'optimisation, avec un repli propre au banc. Une ligne lue sans /O2 arrête tout. Si
# les lignes ne se lisent pas, le réglage que CMake a donné à MSBuild suffit pour mesurer, et le
# journal le dit.
# Usage : prouver.sh <dossier de cargo>
set -euo pipefail
export LC_ALL=C
ici=$(cd "$(dirname "$0")" && pwd)
code=0
"$ici/../voix-optimisee.sh" "$1" || code=$?
if [ "$code" = 0 ]; then exit 0; fi
if [ "$code" != 2 ]; then exit 1; fi

echo "Repli : les projets écrits par CMake."
projets=$(mktemp)
find "$1" -path '*ct2rs-sys*' -name '*.vcxproj' -type f -not -path '*/CMakeFiles/*' > "$projets" || true
comptes=0 ctranslate2=0 ruy=0 fautes=0
while IFS= read -r projet; do
  # Les projets qui ne compilent rien (ALL_BUILD, INSTALL…) n'ont pas de réglage à montrer.
  grep -q '<ClCompile Include=' "$projet" || continue
  comptes=$((comptes + 1))
  # Tous les réglages d'optimisation de la configuration Release, qu'ils portent sur le projet
  # entier ou sur un seul fichier.
  reglages=$(tr -d '\r' < "$projet" | awk '
    /<ItemDefinitionGroup/ { release = /==.Release[|]/ }
    /<\/ItemDefinitionGroup>/ { release = 0 }
    /<Optimization/ && (release || /==.Release[|]/) { gsub(/^.*<Optimization[^>]*>|<\/Optimization>.*$/, ""); print "[" $0 "]" }' | sort -u | tr '\n' ' ')
  nom=$(basename "$projet" .vcxproj)
  if [ "$reglages" = "[MaxSpeed] " ]; then
    case $nom in ctranslate2) ctranslate2=1 ;; ruy_*) ruy=$((ruy + 1)) ;; esac
  else
    fautes=$((fautes + 1))
    echo "$nom : optimisation Release « ${reglages:-absente} »" >&2
  fi
done < "$projets"
if [ "$comptes" = 0 ] || [ "$fautes" != 0 ] || [ "$ctranslate2" = 0 ] || [ "$ruy" = 0 ]; then
  sed -n 1,50p "$projets" >&2
  echo "ÉCHEC : ni la ligne passée à cl.exe, ni le réglage de MSBuild ne prouvent l'optimisation" >&2
  exit 1
fi
printf '\n**Preuve partielle : le réglage donné à MSBuild, pas la ligne passée.** %s projets compilés, dont CTranslate2 et %s de ruy, tous en `MaxSpeed` pour Release.\n' \
  "$comptes" "$ruy" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
