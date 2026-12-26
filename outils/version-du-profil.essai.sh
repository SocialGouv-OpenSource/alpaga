#!/usr/bin/env bash
# Cas fabriqués pour version-du-profil.sh : un petit dépôt et un faux gh, sans réseau.
# Usage : outils/version-du-profil.essai.sh
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/version-du-profil.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rate=0

export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
export GIT_AUTHOR_NAME=essai GIT_AUTHOR_EMAIL=essai@exemple.fr GIT_COMMITTER_NAME=essai GIT_COMMITTER_EMAIL=essai@exemple.fr
origine=$tmp/origine
git init -q "$origine"
g() { git -C "$origine" "$@"; }
g symbolic-ref HEAD refs/heads/main
commit() { g commit -q --allow-empty -m "$1"; g rev-parse HEAD; }
v1=$(commit 1); g tag v0.4.9
v2=$(commit 2); g tag -a v0.4.10 -m annotée
v3=$(commit 3); g tag v0.4.11
g tag v0.4.12-essai
g checkout -q -b ailleurs
hors=$(commit 4); g tag v0.9.0-rc; g tag v0.3.0
# Une branche qui porte le nom d'un tag.
g branch v0.4.9 "$hors"
g branch v0.7.0 "$hors"
g checkout -q main

git clone -q --depth 1 "file://$origine" "$tmp/copie"
mkdir "$tmp/bin"
# Le faux gh répond « compare » d'après le vrai historique du petit dépôt.
cat > "$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
[ -z "${GH_PANNE:-}" ] || exit 1
sha=${2#*compare/}; sha=${sha%%...*}
if git -C "$ORIGINE" merge-base --is-ancestor "$sha" main; then echo ahead; else echo diverged; fi
GH
chmod +x "$tmp/bin/gh"
export ORIGINE=$origine PATH="$tmp/bin:$PATH" GITHUB_REPOSITORY=exemple/alpaga PAUSE=0
cd "$tmp/copie"

cas() { # nom, attendu (« ref commit », ou « refus »), type de ref, nom de ref, argument
  local obtenu
  if obtenu=$(GITHUB_REF_TYPE=$3 GITHUB_REF_NAME=$4 "$script" "$5" 2>/dev/null); then
    obtenu=$(sed 's/^[a-z]*=//' <<<"$obtenu" | paste -sd ' ' -)
  else
    obtenu=refus
  fi
  if [ "$obtenu" = "$2" ]; then echo "ok    $1"; else echo "RATÉ  $1 : « $obtenu », attendu « $2 »"; rate=1; fi
}

cas "sans choix, la dernière version" "v0.4.11 $v3" branch main ""
cas "sur un tag, celle d'avant" "v0.4.10 $v2" tag v0.4.11 ""
cas "sur un tag pas encore posé" "v0.4.11 $v3" tag v0.4.12 ""
cas "une version choisie, malgré une branche du même nom" "v0.4.9 $v1" branch main v0.4.9
cas "un tag annoté : son commit" "v0.4.10 $v2" branch main v0.4.10
cas "une branche" refus branch main ailleurs
cas "une branche nommée comme une version" refus branch main v0.7.0
cas "un commit" refus branch main "$hors"
cas "un tag qui n'est pas X.Y.Z" refus branch main v0.4.12-essai
cas "un chemin complet" refus branch main refs/heads/ailleurs
cas "deux lignes" refus branch main $'v0.4.9\nref=ailleurs'
cas "un tag X.Y.Z hors de main" refus branch main v0.3.0
cas "un tag absent" refus branch main v9.9.9
GH_PANNE=1 cas "GitHub ne répond pas" refus branch main v0.4.9

[ "$rate" -eq 0 ] || exit 1
echo "Version du profil : tout est bon."
