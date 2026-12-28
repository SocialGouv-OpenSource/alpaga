#!/bin/bash
# Essai de `outils/copies-ruma.sh`, dans un petit dépôt fabriqué, sans réseau.
# Lancé par le workflow « Essais de la publication ».
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/copies-ruma.sh
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
export GIT_CONFIG_GLOBAL="$D/config" GIT_CONFIG_NOSYSTEM=1
git config --global user.name essai; git config --global user.email essai@localhost
depot=https://github.com/SocialGouv-OpenSource/alpaga
# Le vrai dépôt n'est jamais appelé : à sa place, un dossier vide.
git config --global url."$D/nulle-part".insteadOf "$depot"
cd "$D"; git init -q depot; cd depot
mkdir -p src-tauri tui
for c in common events html; do mkdir "src-tauri/ruma-$c"; echo "code de $c" > "src-tauri/ruma-$c/lib.rs"; done
git add -A; git commit -qm copies; bon=$(git rev-parse HEAD)

ecrire() { # ecrire <commit de l'app> <commit de la TUI>
  local d r c
  for d in "src-tauri $1" "tui $2"; do
    r=${d#* }; d=${d% *}
    echo "[patch.crates-io]" > "$d/Cargo.toml"; : > "$d/Cargo.lock"
    for c in common events html; do
      echo "ruma-$c = { git = \"$depot\", rev = \"$r\" }" >> "$d/Cargo.toml"
      printf '[[package]]\nname = "ruma-%s"\nversion = "1.0.0"\nsource = "git+%s?rev=%s#%s"\n\n' "$c" "$depot" "$r" "$r" >> "$d/Cargo.lock"
    done
  done
}
essai() { # essai <titre> <code> <texte attendu>
  local rendu=0
  "$script" > "$D/sortie" 2>&1 || rendu=$?
  if [ "$rendu" != "$2" ] || ! grep -q -- "$3" "$D/sortie"; then echo "ÉCHEC : $1 (code $rendu)"; cat "$D/sortie"; exit 1; fi
  echo "bon : $1"
  git clean -fdq; git checkout -q .
}
ecrire "$bon" "$bon"; git add -A; git commit -qm réglages
essai "copies identiques" 0 "identiques au commit"
echo "// changé" >> src-tauri/ruma-html/lib.rs; essai "dossier changé, pas encore commité" 1 "ruma-html diffère"
echo notice > src-tauri/ruma-html/COPIE.md; essai "notice changée seule" 0 "identiques au commit"
echo nouveau > src-tauri/ruma-events/autre.rs; essai "fichier ajouté" 1 "ruma-events diffère"
rm src-tauri/ruma-common/lib.rs; essai "fichier retiré" 1 "ruma-common diffère"
# Un autre commit, même quand celui-ci commence déjà par 0.
case "$bon" in 0*) autre=1${bon:1} ;; *) autre=0${bon:1} ;; esac
ecrire "$bon" "$autre"; essai "app et TUI à deux commits" 1 "autre commit"
ecrire "${bon:0:12}" "${bon:0:12}"; essai "commit abrégé" 1 "commit entier"
sed -i.b 's|^ruma-html = .*|ruma-html = { path = "ruma-html" }|' src-tauri/Cargo.toml; essai "copie prise dans le dossier" 1 "ne prend pas ruma-html"
sed -i.b 's|SocialGouv-OpenSource|autre|' tui/Cargo.toml; essai "autre dépôt" 1 "ne prend pas ruma-common"
sed -i.b "s|git+$depot|registry+https://github.com/rust-lang/crates.io-index|" tui/Cargo.lock; essai "Cargo.lock de la TUI sur crates.io" 1 "tui/Cargo.lock prend ruma-common ailleurs"
sed -i.b '/^source/d' src-tauri/Cargo.lock; essai "Cargo.lock de l'app sans source" 1 "src-tauri/Cargo.lock prend ruma-common ailleurs"
absent=$(printf '1%.0s' {1..40}); ecrire "$absent" "$absent"; essai "commit introuvable" 1 "introuvable"
echo "// changé" >> src-tauri/ruma-common/lib.rs; git commit -qam "change une copie"; essai "dossier changé et commité, sans changer le commit" 1 "ruma-common diffère"
neuf=$(git rev-parse HEAD); ecrire "$neuf" "$neuf"; git commit -qam "cite le nouveau commit"; essai "copie changée, puis citée" 0 "identiques au commit"
echo "Tous les essais sont bons."
