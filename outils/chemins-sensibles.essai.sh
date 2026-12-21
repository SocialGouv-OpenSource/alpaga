#!/bin/bash
# Essai de `outils/chemins-sensibles.sh` (#820) : un petit dépôt jetable, une règle de chaque
# forme, et ce que le script doit en dire. Lancé par le workflow « Chemins sensibles ».
set -euo pipefail

SCRIPT=$(cd "$(dirname "$0")" && pwd)/chemins-sensibles.sh
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
cd "$D"
git init -q
git config user.email essai@example.org
git config user.name Essai

mkdir -p src outils
cat > liste.txt <<'LISTE'
# Un commentaire, puis une ligne vide.

[Entier]
src/trousseau.rs
[Fonctions]
src/moteur.rs fn ^login|restore
[Lignes]
src/moteur.rs ~ passphrase
conf.json ! "version":
[Paquets]
Cargo.lock @ ^matrix-sdk
[Jamais]
LISEZMOI ~ ce-mot-n-y-est-pas
LISTE
printf 'fn lire() {}\n' > src/trousseau.rs
printf 'fn login() {\n    un();\n}\n\nfn afficher() {\n    deux();\n}\n' > src/moteur.rs
printf '{\n  "version": "1.0.0",\n  "csp": "a"\n}\n' > conf.json
printf '[[package]]\nname = "matrix-sdk"\nversion = "0.1.0"\n\n[[package]]\nname = "serde"\nversion = "1.0.0"\n' > Cargo.lock
printf 'rien\n' > LISEZMOI
git add . && git commit -qm un && git tag v1.0.0

attendre() { # titre, texte attendu ou « ! texte » pour un texte qui ne doit pas y être
  local sortie code=0
  # Le script réussit toujours, même quand la dernière famille de la liste n'a rien à dire.
  sortie=$(LISTE=liste.txt "$SCRIPT" v1.0.0 HEAD) || code=$?
  if [ "$code" -ne 0 ]; then echo "ÉCHEC ($1) : le script sort avec le code $code"; echo "$sortie"; exit 1; fi
  shift
  for t in "$@"; do
    if [ "${t#! }" != "$t" ]; then
      if grep -qF -- "${t#! }" <<< "$sortie"; then echo "ÉCHEC : « ${t#! } » ne devait pas être signalé"; echo "$sortie"; exit 1; fi
    elif ! grep -qF -- "$t" <<< "$sortie"; then
      echo "ÉCHEC : « $t » attendu"; echo "$sortie"; exit 1
    fi
  done
}

# Rien de sensible : le numéro de version, une fonction quelconque, un paquet quelconque.
sed -i.bak 's/1.0.0/1.0.1/' conf.json && sed -i.bak 's/deux/trois/' src/moteur.rs && sed -i.bak 's/^version = "1.0.0"/version = "1.0.1"/' Cargo.lock
printf 'autre\n' > LISEZMOI
rm -f ./*.bak src/*.bak && git commit -qam deux
attendre "rien de sensible" "Aucun chemin sensible"

# Chaque forme, une fois.
printf 'fn lire() { autrement(); }\n' > src/trousseau.rs
sed -i.bak 's/un();/un_autre();/' src/moteur.rs
printf '// la passphrase change\n' >> src/moteur.rs
sed -i.bak 's/"csp": "a"/"csp": "b"/' conf.json
sed -i.bak 's/^version = "0.1.0"/version = "0.2.0"/' Cargo.lock
rm -f ./*.bak src/*.bak && git commit -qam trois
attendre "chaque forme" \
  '**Entier**' '`src/trousseau.rs`' \
  '`src/moteur.rs` : fonctions login' '! afficher' \
  '`src/moteur.rs` : 1 ligne(s)' \
  '`conf.json` : 2 ligne(s)' \
  '`Cargo.lock` : paquets matrix-sdk' '! serde'

# Dans un workflow : la réponse va aussi dans $GITHUB_OUTPUT.
GITHUB_OUTPUT=$D/sortie.txt LISTE=liste.txt "$SCRIPT" v1.0.0 HEAD > /dev/null
grep -qx "sensibles=oui" "$D/sortie.txt" || { echo "ÉCHEC : sensibles=oui attendu dans GITHUB_OUTPUT"; exit 1; }
GITHUB_OUTPUT=$D/sortie.txt LISTE=liste.txt "$SCRIPT" v1.0.0 v1.0.0 > /dev/null
[ "$(tail -1 "$D/sortie.txt")" = "sensibles=non" ] || { echo "ÉCHEC : sensibles=non attendu dans GITHUB_OUTPUT"; exit 1; }

# La liste se vérifie : un chemin sans fichier est une erreur.
LISTE=liste.txt "$SCRIPT" --verifier > /dev/null
printf '[Perdu]\nsrc/parti.rs\n' >> liste.txt
if LISTE=liste.txt "$SCRIPT" --verifier > /dev/null 2>&1; then echo "ÉCHEC : un chemin sans fichier devait être refusé"; exit 1; fi

echo "chemins-sensibles.sh : essais réussis."
