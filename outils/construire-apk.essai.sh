#!/bin/bash
# Essai de `outils/construire-apk.sh`, sans réseau : un faux `npm` rend, à chaque appel, l'issue
# suivante de la liste ; un faux `sleep` note les attentes.
# Lancé par le workflow « Essais de la publication ».
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
export D
mkdir "$D/bin"
cat > "$D/bin/npm" <<'NPM'
#!/bin/bash
echo "$*" >> "$D/appels"
issue=$(sed -n "$(wc -l < "$D/appels" | tr -d ' ')p" "$D/issues")
case "$issue" in
  bon) echo "BUILD SUCCESSFUL in 1m"; exit 0 ;;
  429) echo "      > Received status code 429 from server: Too Many Requests" ;;
  503) echo "      > Received status code 503 from server: Service Unavailable" ;;
  gradle502) echo "java.io.IOException: Server returned HTTP response code: 502 for URL: https://services.gradle.org/distributions/gradle.zip" >&2 ;;
  404) echo "      > Received status code 404 from server: Not Found" ;;
  kotlin) echo "e: file:///app/MainActivity.kt:12:3 Unresolved reference 'x'." ;;
  rust) printf '\033[1m\033[91merror[E0432]\033[0m: unresolved import\n' ;;
  rust+429) printf '\033[91merror\033[0m: could not compile `alpaga`\n > Received status code 429 from server\n' ;;
esac
echo "BUILD FAILED in 17s"
exit 1
NPM
printf '#!/bin/bash\necho "$1" >> "$D/attentes"\n' > "$D/bin/sleep"
chmod +x "$D/bin/npm" "$D/bin/sleep"
export PATH="$D/bin:$PATH"

essai() { # essai <titre> <code> <appels> <attentes> <issues…> ; ARGS : les arguments du script
  local titre=$1 code=$2 appels=$3 attentes=$4 rendu=0; shift 4
  printf '%s\n' "$@" > "$D/issues"; : > "$D/appels"; : > "$D/attentes"
  "$ici/construire-apk.sh" ${ARGS:-} > "$D/sortie" 2>&1 || rendu=$?
  if [ "$rendu" != "$code" ] || [ "$(wc -l < "$D/appels" | tr -d ' ')" != "$appels" ] || [ "$(paste -sd ' ' - < "$D/attentes")" != "$attentes" ]; then
    echo "ÉCHEC : $titre (code $rendu, attentes « $(paste -sd ' ' - < "$D/attentes") »)"; cat "$D/appels" "$D/sortie"; exit 1
  fi
  echo "bon : $titre"
}
essai "réussi du premier coup" 0 1 "" bon
essai "refus 429, puis réussi" 0 2 "30" 429 bon
essai "deux refus, 503 puis 429, puis réussi" 0 3 "30 90" 503 429 bon
essai "Gradle lui-même refusé, puis réussi" 0 2 "30" gradle502 bon
essai "trois refus" 1 3 "30 90" 429 429 429 bon
essai "erreur de Kotlin : aucun nouvel essai" 1 1 "" kotlin bon
essai "erreur de Rust, en couleurs : aucun nouvel essai" 1 1 "" rust bon
essai "erreur de Rust avec un refus : aucun nouvel essai" 1 1 "" rust+429 bon
essai "refus, puis erreur de Kotlin : on s'arrête" 1 2 "30" 429 kotlin bon
essai "paquet introuvable (404) : aucun nouvel essai" 1 1 "" 404 bon
essai "échec sans raison connue : aucun nouvel essai" 1 1 "" autre bon
ARGS=--debug essai "débogage" 0 1 "" bon
grep -qx "run tauri android build -- --apk --target aarch64 --debug" "$D/appels" || { echo "ÉCHEC : arguments"; cat "$D/appels"; exit 1; }
echo "Tous les essais sont bons."
