#!/usr/bin/env python3
"""Vérifie, sans Mac, la syntaxe des réglages du projet de l'iPhone (#455) : ce qu'une fusion sans
conflit peut casser sans que personne ne le voie avant le build sur Mac.

- .plist et .entitlements (Info.plist, droits, options d'export) : propriétés XML lisibles ;
- .json (catalogues d'images, tauri.ios.conf.json) ;
- .yml (project.yml, d'où XcodeGen tire le projet Xcode) ;
- .storyboard, .xcscheme, .xcworkspacedata, .xcsettings : XML bien formé.

Le projet Xcode lui-même (project.pbxproj), le code et le build restent au Mac : sur main et à
la demande. Usage : python3 outils/verifier-iphone.py (depuis n'importe où dans le dépôt)."""
import json
import os
import plistlib
import subprocess
import sys
import xml.etree.ElementTree as ET

try:
    import yaml
except ImportError:  # PyYAML est sur les runners Linux de GitHub ; ailleurs, on le signale.
    yaml = None

racine = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True).stdout.strip()
fichiers = subprocess.run(
    ["git", "ls-files", "src-tauri/gen/apple", "src-tauri/Info.ios.plist", "src-tauri/tauri.ios.conf.json"],
    cwd=racine, capture_output=True, text=True, check=True,
).stdout.split()


def lire(chemin):
    with open(os.path.join(racine, chemin), "rb") as f:
        return f.read()


def plist(chemin):
    plistlib.loads(lire(chemin))


def json_(chemin):
    json.loads(lire(chemin))


def yml(chemin):
    if yaml is None:
        raise RuntimeError("PyYAML absent : « pip install pyyaml », ou lancer sur un runner de GitHub")
    yaml.safe_load(lire(chemin))


def xml(chemin):
    ET.fromstring(lire(chemin))


VERIFS = {
    ".plist": plist, ".entitlements": plist,
    ".json": json_,
    ".yml": yml, ".yaml": yml,
    ".storyboard": xml, ".xib": xml, ".xcscheme": xml, ".xcworkspacedata": xml, ".xcsettings": plist,
}

erreurs, vus = 0, 0
for chemin in fichiers:
    verif = VERIFS.get(os.path.splitext(chemin)[1])
    if verif is None:
        continue
    vus += 1
    try:
        verif(chemin)
    except Exception as e:  # noqa: BLE001 - toute erreur de lecture compte
        erreurs += 1
        message = str(e).replace("\n", " ")
        print(f"::error file={chemin}::{chemin} illisible : {message}")
print(f"Réglages de l'iPhone : {vus} fichiers lus, {erreurs} en erreur.")
sys.exit(1 if erreurs else 0)
