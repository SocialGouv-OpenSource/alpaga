#!/bin/bash
# Garde de maintenance (#847) : ce qu'une PR de l'équipe de maintenance ne touche pas sans la
# relecture de l'équipe principale (étiquette « relu-coeur »). Un arrêt contre l'erreur, pas une
# protection contre la malveillance : les deux équipes partagent le même compte GitHub.
#
#   outils/garde-maintenance.sh BASE TETE
#
# Échoue si, de BASE à TETE, la PR touche :
# - un chemin sensible de outils/chemins-sensibles.txt (outils/chemins-sensibles.sh, #838) ;
# - .github/ ;
# - un numéro de version de l'app (les huit places de version.yml) ou CHANGELOG.md.
# Écrit en Markdown ce qu'elle a trouvé. Lancé depuis la copie de main : la liste et ce script
# sont ceux déjà fusionnés, jamais ceux de la PR.
set -euo pipefail

base=$1
tete=$2
cd "$(git rev-parse --show-toplevel)"
fichiers=$(git diff --name-only "$base" "$tete")
trouve=""

# .github/ et CHANGELOG.md : tout changement compte.
if lignes=$(grep -E '^\.github/|^CHANGELOG\.md$' <<<"$fichiers"); then
  trouve+=$'\n'"**Fichiers réservés à l'équipe principale :**"$'\n'"$(sed 's/.*/- `&`/' <<<"$lignes")"$'\n'
fi

# Les numéros de version, à leurs seules places : une dépendance ajoutée à package.json ne
# compte pas, le numéro de l'app si.
versions() { # versions <état> : une ligne « place valeur » par numéro
  local r=$1
  printf 'package.json %s\n' "$(git show "$r:package.json" | jq -r .version)"
  printf 'package-lock.json %s\n' "$(git show "$r:package-lock.json" | jq -r '.version + " " + .packages[""].version')"
  printf 'tauri.conf.json %s\n' "$(git show "$r:src-tauri/tauri.conf.json" | jq -r .version)"
  printf 'tauri.ios.conf.json %s\n' "$(git show "$r:src-tauri/tauri.ios.conf.json" | jq -r .bundle.iOS.bundleVersion)"
  printf 'Cargo.toml %s\n' "$(git show "$r:src-tauri/Cargo.toml" | awk -F'"' '/^name = "alpaga"$/{getline; print $2; exit}')"
  printf 'Cargo.lock %s\n' "$(git show "$r:src-tauri/Cargo.lock" | awk -F'"' '/^name = "alpaga"$/{getline; print $2; exit}')"
  printf 'Info.plist %s\n' "$(git show "$r:src-tauri/gen/apple/alpaga_iOS/Info.plist" |
    awk '/CFBundleShortVersionString|<key>CFBundleVersion</{getline; gsub(/[ \t]|<\/?string>/, ""); printf "%s ", $0}')"
}
changees=$(diff <(versions "$base") <(versions "$tete") | sed -n 's/^> /- /p' || true)
if [ -n "$changees" ]; then
  trouve+=$'\n'"**Numéros de version changés :**"$'\n'"$changees"$'\n'
fi

# Les chemins sensibles, d'après la liste de main.
if [ -x outils/chemins-sensibles.sh ]; then
  # Seul ce qu'il écrit compte : une ligne « - » par fichier sensible changé. Sans phrase de
  # conclusion, il n'a pas tourné jusqu'au bout : cela compte comme un chemin sensible.
  sortie=$(env -u GITHUB_OUTPUT outils/chemins-sensibles.sh "$base" "$tete" 2>&1) || true
  if ! grep -qiE 'chemins? sensibles?' <<<"$sortie"; then
    sortie="- (outils/chemins-sensibles.sh n'a pas abouti : $(tail -n 1 <<<"$sortie"))"
  fi
  if grep -q '^- ' <<<"$sortie"; then
    trouve+=$'\n'"**Chemins sensibles :**"$'\n'"$sortie"$'\n'
  fi
else
  echo "(outils/chemins-sensibles.sh n'est pas encore dans main : chemins sensibles non vérifiés.)"
fi

if [ -n "$trouve" ]; then
  echo "Cette PR de maintenance touche ce qui demande la relecture de l'équipe principale (étiquette « relu-coeur ») :"
  echo "$trouve"
  exit 1
fi
echo "Rien de réservé à l'équipe principale."
