#!/bin/bash
# Réécrit les empreintes de ce que Gradle télécharge pour l'app Android (#1335) :
# src-tauri/gen/android/gradle/verification-metadata.xml. Gradle refuse ensuite tout fichier dont
# l'empreinte n'y est pas, ou n'est pas la même.
#
# Quand : Gradle dit « Dependency verification failed », après une montée du plugin Android, de
# Kotlin, de Tauri ou d'un greffon. Relire le diff avant de l'envoyer : seuls les paquets montés
# doivent y changer. Une empreinte qui change sans que la version change est une alerte.
#
# Usage, après un build Android dans la même copie (il écrit les réglages Gradle de Tauri et la
# bibliothèque Rust) : npm run tauri android build -- --apk --debug --target aarch64
#   outils/empreintes-gradle.sh
set -euo pipefail
cd "$(dirname "$0")/../src-tauri/gen/android"
empreintes=gradle/verification-metadata.xml
[ -f tauri.settings.gradle ] || { echo "Construire d'abord l'APK de débogage : voir l'en-tête de ce script." >&2; exit 1; }

# De zéro, sinon Gradle garderait les paquets qui ne servent plus. Cache neuf aussi : il n'écrit pas
# l'empreinte de certains fichiers .pom qu'il a déjà lus, et un poste au cache vide les refuserait.
neuf=$(mktemp -d)
trap 'GRADLE_USER_HOME="$neuf" ./gradlew --stop > /dev/null 2>&1 || true; rm -rf "$neuf" || true' EXIT
rm -rf "$empreintes" .gradle buildSrc/.gradle buildSrc/build
GRADLE_USER_HOME="$neuf" ALPAGA_RUST_DEJA_COMPILE=1 ./gradlew --write-verification-metadata sha256 \
  :app:assembleUniversalDebug :app:assembleUniversalRelease -PabiList=arm64-v8a -ParchList=arm64 -PtargetList=aarch64

# aapt2 a un fichier par système, et Gradle n'écrit que celui de cette machine : la CI est sous Linux,
# les postes sous Mac ou Windows.
python3 - "$empreintes" <<'PYTHON'
import hashlib, re, sys, urllib.request
chemin = sys.argv[1]
texte = open(chemin, encoding="utf-8").read()
bloc = re.search(r'      <component group="com\.android\.tools\.build" name="aapt2" version="([^"]+)">\n(.*?)      </component>\n', texte, re.S)
if not bloc:
    sys.exit("aapt2 introuvable dans " + chemin)
version, contenu = bloc.groups()
ajouts = ""
for systeme in ("linux", "osx", "windows"):
    nom = f"aapt2-{version}-{systeme}.jar"
    if f'name="{nom}"' in contenu:
        continue
    adresse = f"https://dl.google.com/dl/android/maven2/com/android/tools/build/aapt2/{version}/{nom}"
    empreinte = hashlib.sha256(urllib.request.urlopen(adresse, timeout=60).read()).hexdigest()
    ajouts += f'         <artifact name="{nom}">\n            <sha256 value="{empreinte}" origin="{adresse}"/>\n         </artifact>\n'
texte = texte[: bloc.start(2)] + ajouts + texte[bloc.start(2) :]
open(chemin, "w", encoding="utf-8").write(texte)
PYTHON
echo "Empreintes écrites : $(grep -c '<component ' "$empreintes") paquets. Relire « git diff »."
