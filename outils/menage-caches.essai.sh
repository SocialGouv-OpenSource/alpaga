#!/usr/bin/env bash
# Essai de menage-caches.sh et de dependances-changees.sh, avec un faux gh et un petit dépôt
# fabriqué : rien n'est lu ni effacé chez GitHub.
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir "$t/bin"
cat > "$t/bin/gh" <<'FAUX'
#!/usr/bin/env bash
# Rend caches.tsv, ou les lignes d'une clé ; note chaque effacement.
for a in "$@"; do case "$a" in repos/*) url=$a ;; esac; done
case " $* " in *" DELETE "*) [ ! -e "$T/refus" ] || exit 1; echo "${url##*/}" >> "$T/effaces"; exit 0 ;; esac
case "$url" in
  *"&key="*) [ ! -e "$T/disparu" ] || exit 0; awk -F '\t' -v c="${url##*&key=}" 'index($2, c) == 1' "$T/caches.tsv" ;;
  *) cat "$T/caches.tsv" ;;
esac
FAUX
chmod +x "$t/bin/gh"; export T=$t
echecs=0
verifie() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "RATÉ $1 : [$2], attendu [$3]"; echecs=$((echecs + 1)); fi; }
c() { printf '%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "${4:-refs/heads/main}" "2026-12-23T$3:00Z" 1048576000 >> "$t/caches.tsv"; }
menage() { rm -f "$t/effaces"; PATH="$t/bin:$PATH" "$ici/menage-caches.sh" "$@" > "$t/sortie" 2>&1; }
effaces() { sort -n "$t/effaces" 2>/dev/null | tr '\n' ' ' || true; }

c 1 v0-rust-moteur-Linux-x64-18dcee9f-aaaaaaaa 08:00
c 2 v0-rust-moteur-Linux-x64-18dcee9f-bbbbbbbb 15:00
c 3 v0-rust-moteur-Linux-x64-18dcee9f-cccccccc 11:00
c 4 v0-rust-windows-Windows_NT-x64-aaf8ab9d-aaaaaaaa 08:00
c 5 v0-rust-windows-Windows_NT-x64-35c5f8db-bbbbbbbb 15:00
c 6 v0-rust-moteur-Linux-x64-18dcee9f-dddddddd 07:00 refs/heads/une-branche
c 7 v0-rust-moteur-Linux-x64-18dcee9f-eeeeeeee 07:00 refs/pull/12/merge
c 8 node-cache-Linux-x64-npm-0123456789abcdef 07:00
c 9 gradle-6c33d17aeded69de00feeab2031ee6abb2d8a41b 07:00

menage; verifie "à blanc : rien n'est effacé" "$(effaces)" ""
verifie "à blanc : la liste" "$(grep -c '^à effacer' "$t/sortie")" 2
menage --effacer; verifie "seuls les anciens du moteur de main" "$(effaces)" "1 3 "
verifie "les deux « windows » restent" "$(grep -c '^gardé .*windows' "$t/sortie")" 2
touch "$t/disparu"; menage --effacer; verifie "le nouveau a disparu : tout est gardé" "$(effaces)" ""; rm "$t/disparu"
touch "$t/refus"; menage --effacer; verifie "effacement refusé : averti, sans échec" "$(grep -c "n'a pas pu" "$t/sortie")" 2; rm "$t/refus"
: > "$t/caches.tsv"; menage --effacer; verifie "aucun cache" "$(tail -1 "$t/sortie")" "0 cache(s) effacé(s), 0 Mo."

# --- dependances-changees.sh
mkdir -p "$t/depot/src-tauri"; cd "$t/depot"; git init -q
g() { git -c user.name=essai -c user.email=essai@exemple.invalid -c commit.gpgsign=false "$@"; }
ecrire() { # ecrire <version de l'app> <version de serde> <fonctions>
  printf '[package]\nname = "alpaga"\nversion = "%s"\n\n[dependencies]\nserde = { version = "1", features = [%s] }\n' "$1" "$3" > src-tauri/Cargo.toml
  printf 'version = 4\n\n[[package]]\nname = "alpaga"\nversion = "%s"\ndependencies = [\n "serde",\n]\n\n[[package]]\nname = "serde"\nversion = "%s"\nsource = "registry"\nchecksum = "x%s"\n' "$1" "$2" "$2" > src-tauri/Cargo.lock
  g add -A; g commit -qm e --allow-empty; git rev-parse HEAD
}
change() { if "$ici/dependances-changees.sh" "$1" "$2" 2>/dev/null; then echo oui; else echo non; fi; }
v1=$(ecrire 0.4.24 1.0.1 ""); v2=$(ecrire 0.4.25 1.0.1 ""); v3=$(ecrire 0.4.25 1.0.2 ""); v4=$(ecrire 0.4.25 1.0.2 '"derive"')
verifie "le numéro de version seul" "$(change "$v1" "$v2")" non
verifie "une dépendance" "$(change "$v2" "$v3")" oui
verifie "une fonction de Cargo.toml" "$(change "$v3" "$v4")" oui
verifie "deux commits d'un coup, la version en dernier" "$(change "$v3" "$v1")" oui
verifie "le même commit" "$(change "$v4" "$v4")" non
# La version de Rust : son arrivée, son changement, puis un simple commentaire.
rust() { printf '%b' "$1" > rust-toolchain.toml; g add -A; g commit -qm r; git rev-parse HEAD; }
r1=$(rust '[toolchain]\nchannel = "1.101.0"\n'); r2=$(rust '[toolchain]\nchannel = "1.102.0"\n'); r3=$(rust '# note\n[toolchain]\nchannel = "1.102.0"\n')
verifie "la version de Rust arrive" "$(change "$v4" "$r1")" oui
verifie "la version de Rust change" "$(change "$r1" "$r2")" oui
verifie "un commentaire de rust-toolchain.toml" "$(change "$r2" "$r3")" non
git reset -q --hard "$v4"
# Sur main : depuis le dernier lancement réussi, sinon depuis l'état d'avant l'envoi.
git clone -q . "$t/copie"; cd "$t/copie"; git config --get remote.origin.url > /dev/null
printf '#!/usr/bin/env bash\ncat "$T/dernier"\n' > "$t/bin/gh"
sur_main() { echo "$1" > "$t/dernier"; if PATH="$t/bin:$PATH" GITHUB_REPOSITORY=x/y AVANT_ENVOI=$2 "$ici/dependances-changees.sh" --main checks.yml 2>/dev/null; then echo oui; else echo non; fi; }
verifie "main : changé depuis le dernier succès, pas depuis l'envoi" "$(sur_main "$v2" "$v4")" oui
verifie "main : rien depuis le dernier succès" "$(sur_main "$v4" "$v2")" non
verifie "main : aucun succès, d'après l'envoi" "$(sur_main "" "$v2")" oui
verifie "copie complète : l'historique reste entier" "$(git rev-parse --is-shallow-repository)" false
git -C "$t/depot" config uploadpack.allowAnySHA1InWant true
git clone -q --depth=2 "file://$t/depot" "$t/partielle"; cd "$t/partielle"
verifie "copie partielle : le commit qui manque est lu" "$(sur_main "$v1" "$v4")" oui
verifie "copie partielle : il est bien là" "$(git cat-file -t "$v1")" commit
cd "$t/copie"
verifie "un commit illisible" "$(change 0000000000000000000000000000000000000000 "$v4")" oui
[ "$echecs" -eq 0 ] || { echo "$echecs essai(s) raté(s)"; exit 1; }
echo "Tout est bon."
