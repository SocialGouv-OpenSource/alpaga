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
[Ajouts]
src/*.rs + store_dir|fs::write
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

# Les lignes ajoutées : dans n'importe quel fichier, hors commentaires et essais (#1961).
compare() { LISTE=liste.txt "$SCRIPT" "$1" "$2"; }
cas() { # titre, « oui » ou « non » : la dernière modification est-elle signalée ?
  local sortie; git add -A; git commit -qm "$1"; sortie=$(compare HEAD~1 HEAD)
  if grep -qF '**Ajouts**' <<< "$sortie"; then vu=oui; else vu=non; fi
  [ "$vu" = "$2" ] || { echo "ÉCHEC ($1) : signalé $vu, attendu $2"; echo "$sortie"; exit 1; }
}
depart=$(git rev-parse HEAD)
printf 'fn garder() {\n    fs::write(a, `b`);\n}\n' > src/neuf.rs; cas "ligne ajoutée" oui
compare HEAD~1 HEAD | grep -qxF -- '- `src/neuf.rs` : 1 ligne(s) ajoutée(s) : ligne 2 `fs::write(a, b);`' || { echo "ÉCHEC : la ligne en cause attendue"; compare HEAD~1 HEAD; exit 1; }
printf 'fn garder() {}\n' > src/neuf.rs; cas "ligne retirée" non
printf 'fn garder() {}\n// fs::write ici\n/// et fs::write là\n' > src/neuf.rs; cas "commentaires" non
mkdir -p src/tests
for f in src/neuf_tests.rs src/essais.rs src/tests/neuf.rs; do printf 'fs::write(a, b);\n' > "$f"; done; cas "fichiers d'essai" non
module='#[cfg(test)]\n#[allow(unused)]\nmod tests {\n    fn un() {\n        fs::write(a, b);\n    }\n}\n'
printf "fn garder() {}\n\n$module" > src/neuf.rs; cas "module d'essai" non
printf "fn garder() {}\n\n$module\nfn apres() {\n    fs::write(a, b);\n}\n" > src/neuf.rs; cas "après un module d'essai" oui
printf '#[cfg(not(test))]\nmod vrai {\n    fn un() { fs::write(a, b); }\n}\n#[cfg(test)]\nmod ailleurs;\nfn un() {}\n' > src/neuf.rs; cas "module hors des essais" oui
printf "fn garder() {}\n\n${module%??} // fin\nfn apres() {\n    fs::write(a, b);\n}\n" > src/neuf.rs; cas "module d'essai fermé par un commentaire" oui
printf '++ b;\nfs::write(a);\n' > src/neuf.rs; cas "ligne qui commence par ++" oui
printf 'fn garder() {}\n' > "src/clé.rs"; cas "fichier accentué, sans motif" non
printf 'fs::write(a);\n' > "src/clé.rs"; cas "fichier accentué" oui
printf 'fs::write(a);\r\r![image](https://exemple.fr)\n' > src/neuf.rs; cas "retour chariot" oui
if compare HEAD~1 HEAD | grep -q "$(printf '\r')"; then echo "ÉCHEC : un retour chariot sort dans le signalement"; exit 1; fi
for i in 1 2 3 4 5; do printf 'fs::write(%s);\n' $i; done > src/neuf.rs; cas "cinq lignes" oui
compare HEAD~1 HEAD | grep -qF '5 ligne(s) ajoutée(s) : ligne 1 `fs::write(1);` ; ligne 2 `fs::write(2);` ; ligne 3 `fs::write(3);` ; …' || { echo "ÉCHEC : trois lignes sur cinq attendues"; compare HEAD~1 HEAD; exit 1; }
git reset -q --hard "$depart"

# Une liste absente, sans règle ou au motif invalide : le script s'arrête, et ne dit pas « rien ».
printf '# Rien.\n[Vide]\n' > vide.txt
printf '[Faux]\nsrc/*.rs + fs::(write\n' > faux.txt
for l in absente.txt vide.txt faux.txt; do
  code=0; sortie=$(LISTE=$l "$SCRIPT" v1.0.0 HEAD 2> /dev/null) || code=$?
  [ "$code" = 2 ] && [ -z "$sortie" ] || { echo "ÉCHEC ($l) : code 2 sans réponse attendu, reçu $code « $sortie »"; exit 1; }
done
rm vide.txt faux.txt

# Dans un workflow : la réponse va aussi dans $GITHUB_OUTPUT.
GITHUB_OUTPUT=$D/sortie.txt LISTE=liste.txt "$SCRIPT" v1.0.0 HEAD > /dev/null
grep -qx "sensibles=oui" "$D/sortie.txt" || { echo "ÉCHEC : sensibles=oui attendu dans GITHUB_OUTPUT"; exit 1; }
GITHUB_OUTPUT=$D/sortie.txt LISTE=liste.txt "$SCRIPT" v1.0.0 v1.0.0 > /dev/null
[ "$(tail -1 "$D/sortie.txt")" = "sensibles=non" ] || { echo "ÉCHEC : sensibles=non attendu dans GITHUB_OUTPUT"; exit 1; }

# La dernière version : le plus grand tag par numéro, même posé hors de la branche, comme le
# fait publier.yml. `git describe` répondrait v1.0.0, le seul tag dans l'histoire de la branche.
branche=$(git symbolic-ref --short HEAD)
git checkout -q --detach HEAD~1 && git commit -q --allow-empty -m "version 1.0.9" && git tag v1.0.9
git checkout -q --detach "$branche" && git commit -q --allow-empty -m "version 1.0.10" && git tag v1.0.10
git checkout -q "$branche"
git tag v1.0.11-essai.1 # un tag d'essai n'est pas une version
dernier=$("$SCRIPT" --dernier-tag)
[ "$dernier" = v1.0.10 ] || { echo "ÉCHEC : dernier tag v1.0.10 attendu, reçu « $dernier »"; exit 1; }
# Sans argument, le script part de ce tag : depuis lui, rien n'a changé.
sortie=$(LISTE=liste.txt "$SCRIPT")
grep -qF 'Aucun chemin sensible n'"'"'a changé depuis `v1.0.10`' <<< "$sortie" || { echo "ÉCHEC : départ de v1.0.10 attendu"; echo "$sortie"; exit 1; }
# Sans aucun tag de version, il le dit au lieu de comparer n'importe quoi.
git tag -d v1.0.0 v1.0.9 v1.0.10 v1.0.11-essai.1 > /dev/null
if "$SCRIPT" --dernier-tag > /dev/null 2>&1; then echo "ÉCHEC : sans tag, --dernier-tag devait échouer"; exit 1; fi
if LISTE=liste.txt "$SCRIPT" > /dev/null 2>&1; then echo "ÉCHEC : sans tag ni argument, le script devait échouer"; exit 1; fi
git tag v1.0.0 "$(git rev-list --max-parents=0 HEAD)"

# La liste se vérifie : un chemin sans fichier est une erreur.
LISTE=liste.txt "$SCRIPT" --verifier > /dev/null
printf '[Perdu]\nsrc/parti.rs\n' >> liste.txt
if LISTE=liste.txt "$SCRIPT" --verifier > /dev/null 2>&1; then echo "ÉCHEC : un chemin sans fichier devait être refusé"; exit 1; fi

echo "chemins-sensibles.sh : essais réussis."
