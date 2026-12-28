#!/usr/bin/env bash
# Essai de `outils/retirer-version.sh` (#818, #1140), sans réseau : un faux `gh` et un faux `curl` tiennent
# les versions dans un dossier, et notent chaque changement demandé.
# Lancé par le workflow « Essais de la publication ».
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
mkdir "$D/bin"
export VERSIONS="$D/versions" CHANGEMENTS="$D/changements" ATTENTE=0
export PATH="$D/bin:$PATH"

# Une version : un dossier, avec `infos` (JSON) et `fichiers/`. `latest` tient le tag « Latest ».
cat > "$D/bin/gh" <<'GH'
#!/usr/bin/env bash
set -euo pipefail
filtre=.; dossier=; motifs=(); titre=; args=("$@")
for ((i = 0; i < $#; i++)); do
  case "${args[i]}" in
    --jq | -q) filtre=${args[i + 1]} ;;
    -D) dossier=${args[i + 1]} ;;
    -p) motifs+=("${args[i + 1]}") ;;
    --title) titre=${args[i + 1]} ;;
  esac
done
v="$VERSIONS/${3:-}"
infos() { # les infos d'une version, avec ses fichiers, leur taille et leur empreinte
  (cd "$1/fichiers" && for f in *; do [ -e "$f" ] && jq -n --arg n "$f" --argjson t "$(wc -c < "$f")" --arg e "sha256:$(shasum -a 256 < "$f" | cut -d' ' -f1)" '{name: $n, size: $t, digest: $e}'; done) |
    jq -s --slurpfile i "$1/infos" '$i[0] + {assets: .}'
}
changer() { jq "$2" "$1/infos" > "$1/infos.neuf" && mv "$1/infos.neuf" "$1/infos"; }
case "$1 $2" in
  "release view") [ -d "$v" ] || { echo "release not found" >&2; exit 1; }; infos "$v" | jq -r "$filtre" ;;
  "release list") # comme --exclude-drafts --exclude-pre-releases
    for d in "$VERSIONS"/v*; do jq -c --arg t "$(basename "$d")" '. + {tagName: $t} | select((.isDraft or .isPrerelease) | not)' "$d/infos"; done |
      jq -rs "$filtre" ;;
  "release download")
    for m in "${motifs[@]}"; do for f in "$v"/fichiers/$m; do [ ! -e "$f" ] || { cp "$f" "$dossier/"; pris=1; }; done; done
    [ -n "${pris:-}" ] || { echo "no assets match" >&2; exit 1; } ;;
  "api repos/"*) jq -n --arg t "$(cat "$VERSIONS/latest")" '{tag_name: $t}' | jq -r "$filtre" ;;
  "release edit")
    echo "$*" >> "$CHANGEMENTS"
    [ "${PANNE:-}" != "$3" ] || { echo "HTTP 502" >&2; exit 1; }
    case " $* " in *" --latest "*) echo "$3" > "$VERSIONS/latest" ;; esac
    case " $* " in *" --prerelease "*) changer "$v" '.isPrerelease = true' ;; esac
    [ -z "$titre" ] || changer "$v" ".name = \"$titre\"" ;;
  "release delete-asset")
    echo "$*" >> "$CHANGEMENTS"
    [ "${PANNE:-}" != "$4" ] || { echo "HTTP 502" >&2; exit 1; }
    rm "$v/fichiers/$4" ;;
  "workflow run") echo "$*" >> "$CHANGEMENTS"; [ -z "${SITE_REFUSE:-}" ] ;;
  *) echo "faux gh : commande inconnue : $*" >&2; exit 9 ;;
esac
GH
# L'adresse publique : le latest.json de la version « Latest ».
cat > "$D/bin/curl" <<'CURL'
#!/usr/bin/env bash
[ -z "${ADRESSE_FIGEE:-}" ] || { echo '{"version":"0.4.13"}'; exit 0; }
cat "$VERSIONS/$(cat "$VERSIONS/latest")/fichiers/latest.json"
CURL
chmod +x "$D/bin/gh" "$D/bin/curl"

archives="Alpaga-macOS.app.tar.gz Alpaga-Windows-x64-setup.exe Alpaga-Windows-x64.msi Alpaga-Linux-x64.AppImage"
# L'archive du Mac doit dire son macOS minimal (#1431) : la même pour toutes les versions.
mkdir -p "$D/app/Alpaga.app/Contents"
echo '<plist version="1.0"><dict><key>LSMinimumSystemVersion</key><string>13.0</string></dict></plist>' > "$D/app/Alpaga.app/Contents/Info.plist"
tar -czf "$D/mac.tar.gz" -C "$D/app" Alpaga.app
version() { # version <X.Y.Z> <pré-version ?>
  local d="$VERSIONS/v$1" f
  mkdir -p "$d/fichiers"
  jq -n --arg n "Alpaga v$1" --argjson p "$2" '{name: $n, isDraft: false, isPrerelease: $p}' > "$d/infos"
  for f in $archives Alpaga-macOS.dmg Alpaga-Linux-x64.deb Alpaga-Android.apk; do echo "$f" > "$d/fichiers/$f"; done
  cp "$D/mac.tar.gz" "$d/fichiers/Alpaga-macOS.app.tar.gz"
  for f in $archives; do
    printf 'untrusted comment: essai\nsignature\ntrusted comment: timestamp:1\tfile:%s\tversion:%s\nglobale\n' "$f" "$1" |
      base64 | tr -d '\n' > "$d/fichiers/$f.sig"
  done
  "$ici/assembler-latest-json.sh" "v$1" "https://github.com/SocialGouv-OpenSource/alpaga/releases/download/v$1" "$d/fichiers" > "$D/latest.json"
  mv "$D/latest.json" "$d/fichiers/latest.json"
}
preparer() { # la 0.4.13 est « Latest » ; la 0.4.12 a déjà été retirée ; la 0.4.9 est plus ancienne
  rm -rf "$VERSIONS" "$CHANGEMENTS"; mkdir "$VERSIONS"; : > "$CHANGEMENTS"
  version 0.4.9 false; version 0.4.11 false; version 0.4.12 true; version 0.4.13 false
  echo v0.4.13 > "$VERSIONS/latest"
}
echec() { echo "ÉCHEC ($titre) : $1"; echo "$sortie"; echo "--- changements"; cat "$CHANGEMENTS"; exit 1; }
lancer() { # lancer <titre> <code attendu> <arguments…>
  titre=$1; local voulu=$2 code=0; shift 2
  sortie=$("$ici/retirer-version.sh" "$@" 2>&1) || code=$?
  [ "$code" = "$voulu" ] || echec "code $code, $voulu attendu"
}
dit() { grep -qF -- "$1" <<<"$sortie" || echec "« $1 » attendu"; }
tait() { ! grep -qF -- "$1" <<<"$sortie" || echec "« $1 » ne devait pas être dit"; }
rien_change() { [ ! -s "$CHANGEMENTS" ] || echec "quelque chose a été changé"; echo "bon : $titre"; }
latest() { [ "$(cat "$VERSIONS/latest")" = "$1" ] || echec "« Latest » est $(cat "$VERSIONS/latest"), $1 attendu"; }

# L'essai, par défaut : tout est montré, rien n'est changé.
preparer; avant=$(cd "$VERSIONS" && find . -type f -exec cksum {} + | sort)
lancer "essai par défaut" 0 v0.4.13
dit "v0.4.13 → v0.4.11"; dit "version 0.4.11, du"; dit "darwin-aarch64 : https://github.com/SocialGouv-OpenSource/alpaga/releases/download/v0.4.11/Alpaga-macOS.app.tar.gz"
dit "[essai] gh release edit v0.4.11"; dit "[essai] gh workflow run versions.yml"
# Exactement ce que supprime le vrai retrait, et ce qui reste.
printf '%s\n' latest.json $archives $(printf '%s.sig ' $archives) | sort > "$D/voulu"
sed -n 's/^  \[essai\] \([^ ]*\) (.*sha256:.*/\1/p' <<<"$sortie" | sort | cmp - "$D/voulu" || echec "la liste des fichiers à supprimer est fausse"
[ "$(sed -n '/Restent dans la version/,/^$/p' <<<"$sortie" | grep -c '^    ')" = 3 ] || echec "trois fichiers doivent rester"
dit "rien n'a été changé"; tait "ATTENTION"
[ "$avant" = "$(cd "$VERSIONS" && find . -type f -exec cksum {} + | sort)" ] || echec "un fichier a changé"
rien_change
lancer "essai, numéro sans v" 0 0.4.13 --essai; rien_change

# Sans confirmation exacte, rien.
lancer "retrait sans second numéro" 2 v0.4.13 --retirer; dit "une seconde fois"; rien_change
lancer "second numéro différent" 2 v0.4.13 --retirer v0.4.12; dit "Les deux numéros diffèrent"; rien_change
lancer "argument inconnu" 2 v0.4.13 --oui; rien_change
lancer "suppression sans second numéro" 2 v0.4.13 --supprimer "$D/copie"; dit "une seconde fois"; rien_change
lancer "suppression, second numéro différent" 2 v0.4.13 --supprimer v0.4.12 "$D/copie"; dit "Les deux numéros diffèrent"; rien_change
lancer "numéro mal formé" 2 latest; rien_change
lancer "aucun numéro" 2; rien_change
lancer "version absente" 1 v9.9.9 --retirer v9.9.9; dit "introuvable"; rien_change

# Le latest.json qui redeviendrait public est faux : refus, avant tout changement.
preparer; rm "$VERSIONS/v0.4.11/fichiers/latest.json"
lancer "précédente sans latest.json" 1 v0.4.13 --retirer v0.4.13; dit "retrait refusé"; rien_change
preparer; rm "$VERSIONS/v0.4.11/fichiers/Alpaga-Windows-x64.msi"
lancer "précédente à qui il manque une archive" 1 v0.4.13 --retirer v0.4.13; dit "n'est pas joint à la version"; dit "retrait refusé"; rien_change
preparer; cp "$VERSIONS/v0.4.9/fichiers/latest.json" "$VERSIONS/v0.4.11/fichiers/latest.json"
lancer "latest.json d'une autre version" 1 v0.4.13 --retirer v0.4.13; dit "la version est « 0.4.9 »"; rien_change
lancer "le même, en essai" 1 v0.4.13; dit "retrait refusé"; rien_change
preparer; rm -r "$VERSIONS/v0.4.9" "$VERSIONS/v0.4.11"
lancer "aucune version avant" 1 v0.4.13 --retirer v0.4.13; dit "retrait refusé"; rien_change
preparer; rm "$VERSIONS/v0.4.11/fichiers/Alpaga-Android.apk"
lancer "précédente sans APK" 0 v0.4.13; dit "ATTENTION : Alpaga-Android.apk manque dans v0.4.11"; rien_change

# 1. Le retour à la version précédente : il ne supprime rien.
marquee() { [ "$(jq -r '"\(.isPrerelease) \(.name)"' "$VERSIONS/$1/infos")" = "true Alpaga $1 (retirée)" ] || echec "$1 n'est pas marquée retirée"; }
entiere() { [ "$(find "$VERSIONS/$1/fichiers" -type f | wc -l | tr -d ' ')" = 12 ] || echec "$1 a perdu des fichiers"; }
retiree() { marquee "$1"; entiere "$1"; ! grep -q delete-asset "$CHANGEMENTS" || echec "rien ne doit être supprimé à ce stade"; }
preparer
lancer "retrait de « Latest »" 0 v0.4.13 --retirer 0.4.13
latest v0.4.11; retiree v0.4.13; dit "propose maintenant la 0.4.11"; tait "[essai]"
[ "$(head -1 "$CHANGEMENTS" | cut -d' ' -f3)" = v0.4.11 ] || echec "« Latest » doit bouger en premier"
grep -q "workflow run versions.yml" "$CHANGEMENTS" || echec "site non relancé"
echo "bon : $titre"
lancer "relancé une seconde fois" 0 v0.4.13 --retirer v0.4.13; latest v0.4.11; retiree v0.4.13; echo "bon : $titre"

preparer
lancer "retrait d'une version qui n'est pas « Latest »" 0 v0.4.11 --retirer v0.4.11
latest v0.4.13; retiree v0.4.11; echo "bon : $titre"
lancer "puis de « Latest » : deux versions en arrière" 0 v0.4.13 --retirer v0.4.13; latest v0.4.9; echo "bon : $titre"

preparer
PANNE=v0.4.13 lancer "panne après le changement de « Latest »" 1 v0.4.13 --retirer v0.4.13; latest v0.4.11; echo "bon : $titre"
lancer "reprise après la panne" 0 v0.4.13 --retirer v0.4.13; latest v0.4.11; retiree v0.4.13; echo "bon : $titre"

preparer
SITE_REFUSE=1 lancer "site non relancé" 0 v0.4.13 --retirer v0.4.13; dit "il suivra dans les 15 minutes"; retiree v0.4.13; echo "bon : $titre"
preparer
ADRESSE_FIGEE=1 lancer "adresse publique restée sur la version retirée" 1 v0.4.13 --retirer v0.4.13
dit "à regarder tout de suite"; dit "Rien n'est supprimé"; retiree v0.4.13; echo "bon : $titre"

# 2 et 3. La copie, puis la suppression.
copie="$D/copie"
revenir() { preparer; rm -rf "$copie"; lancer "retour" 0 v0.4.13 --retirer v0.4.13; }
sans_suppression() { entiere v0.4.13; ! grep -q delete-asset "$CHANGEMENTS" || echec "quelque chose a été supprimé"; echo "bon : $titre"; }
sans_mise_a_jour() { # plus rien de ce que nommait son latest.json ; le reste est là
  local f
  while IFS= read -r f; do
    [ ! -e "$VERSIONS/v0.4.13/fichiers/$f" ] && [ ! -e "$VERSIONS/v0.4.13/fichiers/$f.sig" ] || echec "$f est encore en ligne"
  done < <(jq -r '.platforms[].url | split("/") | last' "$1/latest.json")
  [ "$(cd "$VERSIONS/v0.4.13/fichiers" && echo *)" = "Alpaga-Android.apk Alpaga-Linux-x64.deb Alpaga-macOS.dmg" ] || echec "il ne reste pas ce qu'il faut"
}

preparer; rm -rf "$copie"
lancer "copie" 0 v0.4.13 --copier "$copie"
[ "$(wc -l < "$copie/EMPREINTES-sha256.txt" | tr -d ' ')" = 9 ] || echec "neuf empreintes attendues"
(cd "$copie" && shasum -a 256 -c EMPREINTES-sha256.txt > /dev/null) || echec "empreintes fausses"
rien_change
lancer "suppression d'une version encore « Latest »" 1 v0.4.13 --supprimer v0.4.13 "$copie"; dit "n'est pas encore retirée"; rien_change
lancer "suppression d'une version publiée, pas « Latest »" 1 v0.4.11 --supprimer v0.4.11 "$copie"; dit "n'est pas encore retirée"; rien_change

revenir; lancer "copie" 0 v0.4.13 --copier "$copie"
ADRESSE_FIGEE=1 lancer "les apps lisent encore la version retirée" 1 v0.4.13 --supprimer v0.4.13 "$copie"; dit "rien n'est supprimé"; sans_suppression
rm "$copie/Alpaga-Windows-x64.msi"
lancer "copie incomplète" 1 v0.4.13 --supprimer v0.4.13 "$copie"; dit "Alpaga-Windows-x64.msi manque"; sans_suppression
echo autre > "$copie/Alpaga-Windows-x64.msi"
lancer "copie fausse" 1 v0.4.13 --supprimer v0.4.13 "$copie"; dit "n'a pas l'empreinte de l'original"; sans_suppression
lancer "aucune copie" 1 v0.4.13 --supprimer v0.4.13 "$D/absent"; sans_suppression

lancer "copie refaite par-dessus" 0 v0.4.13 --copier "$copie"
lancer "suppression" 0 v0.4.13 --supprimer v0.4.13 "$copie"
sans_mise_a_jour "$copie"; latest v0.4.11; marquee v0.4.13
[ "$(grep delete-asset "$CHANGEMENTS" | head -1 | cut -d' ' -f4)" = latest.json ] || echec "latest.json doit partir en premier"
[ "$(grep -c delete-asset "$CHANGEMENTS")" = 9 ] || echec "neuf suppressions attendues"
! grep delete-asset "$CHANGEMENTS" | grep -qv " v0.4.13 " || echec "une autre version a été touchée"
echo "bon : $titre"
lancer "essai sur une version déjà vidée" 0 v0.4.13; dit "déjà supprimés"; echo "bon : $titre"
lancer "suppression relancée" 0 v0.4.13 --supprimer v0.4.13 "$copie"; echo "bon : $titre"

revenir; lancer "copie" 0 v0.4.13 --copier "$copie"; cp -R "$copie" "$D/premiere"
PANNE=Alpaga-Windows-x64.msi lancer "panne pendant la suppression" 1 v0.4.13 --supprimer v0.4.13 "$copie"
[ -e "$VERSIONS/v0.4.13/fichiers/Alpaga-Windows-x64.msi" ] || echec "le fichier devait rester"; echo "bon : $titre"
# Comme une reprise du workflow : une copie neuve, de ce qui reste seulement.
rm -rf "$copie"
lancer "reprise : retour" 0 v0.4.13 --retirer v0.4.13
lancer "reprise : copie" 0 v0.4.13 --copier "$copie"
lancer "reprise : suppression" 0 v0.4.13 --supprimer v0.4.13 "$copie"; sans_mise_a_jour "$D/premiere"; echo "bon : $titre"
echo "Tous les essais sont bons."
