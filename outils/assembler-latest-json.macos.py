#!/usr/bin/env python3
"""Écrit le macOS minimal d'une app Mac publiée, « 13.0 », lu dans son archive de mise à jour (#1431).

Usage : assembler-latest-json.macos.py <Alpaga-macOS.app.tar.gz>
Le job « publication » n'a que `outils/`, pas `tauri.conf.json`. L'app a la même valeur :
`verifier-dmg.sh` les compare après chaque build. Un échec dit quel fichier et quelle clé, sur la
sortie d'erreur : la sortie standard ne porte que la valeur.
"""
import plistlib
import re
import sys
import tarfile

CLE = "LSMinimumSystemVersion"
archive = sys.argv[1]


def echec(raison):
    sys.exit(f"::error::latest.json, macOS minimal : {archive} : {raison}")


try:
    with tarfile.open(archive, "r:gz") as tar:
        # Celui de l'app elle-même, pas celui d'un cadre qu'elle embarque.
        info = next((m for m in tar if re.fullmatch(r"(\./)?[^/]+\.app/Contents/Info\.plist", m.name)), None)
        if info is None or not info.isfile():
            echec("pas de fichier Contents/Info.plist dans l'app.")
        contenu = tar.extractfile(info).read()
except (OSError, EOFError, tarfile.TarError) as e:
    echec(f"archive illisible ({e}), la clé {CLE} de Contents/Info.plist n'a pas pu être lue.")
try:
    minimum = plistlib.loads(contenu).get(CLE)
except Exception as e:  # un plist abîmé lève selon sa forme bien des erreurs différentes
    echec(f"Contents/Info.plist illisible ({e}), la clé {CLE} n'a pas pu être lue.")
# La forme que lit l'app (`parse_macos`, updates.rs).
if not isinstance(minimum, str) or not re.fullmatch(r"[0-9]{1,4}(\.[0-9]{1,4}){0,2}", minimum):
    echec(f"la clé {CLE} de Contents/Info.plist vaut « {minimum} », un numéro comme « 13.0 » est attendu.")
print(minimum)
