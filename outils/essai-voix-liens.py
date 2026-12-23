"""Essai jetable : lire une édition de liens, les objets qu'elle prend, et leurs empreintes.

  lire JOURNAL     les bibliothèques d'exécution lues, par programme lié
  objets DOSSIER   ce que chaque bibliothèque compilée réclame (`dumpbin -directives`)
  releve DOSSIER   l'empreinte des objets sortis des scripts de construction, sans leurs dates
"""

import collections
import hashlib
import os
import pathlib
import re
import subprocess
import sys

sys.stdout.reconfigure(encoding="utf-8")
EXECUTION = re.compile(r"\b((?:lib)?(?:cmt|vcruntime|ucrt|cpmt|concrt)d?|msvcrtd?|msvcprtd?|vcruntimed?|ucrtd?)\.lib\b", re.I)


def lire(journal):
    lues, avertis = set(), 0
    for ligne in pathlib.Path(journal).read_text("utf-8", "replace").splitlines():
        ligne = re.sub(r"\x1b\[[0-9;]*m", "", ligne)
        avertis += "LNK4098" in ligne
        if "Searching" in ligne or "LNK4098" in ligne:
            lues |= {nom.lower() for nom in EXECUTION.findall(ligne)}
        if fin := re.search(r"`(.+?)` \((.+?)\) generated \d+ warning", ligne):
            if lues or avertis:
                print(f"LIENS {fin[1]} ({fin[2]}) : LNK4098 {avertis} fois ; lues : {' '.join(sorted(lues))}")
            lues, avertis = set(), 0


def objets(dossier):
    par_demande = collections.defaultdict(set)
    fichiers = [f for motif in ("**/*.lib", "**/*.rlib", "**/*.a") for f in pathlib.Path(dossier).glob(motif)]
    for fichier in fichiers:
        sortie = subprocess.run([os.environ["DUMPBIN"], "-nologo", "-directives", str(fichier)], capture_output=True).stdout.decode("utf-8", "replace")
        demandes = {d.strip('"').upper().removesuffix(".LIB") for d in re.findall(r"/DEFAULTLIB:(\S+)", sortie, re.I)}
        execution = sorted(d for d in demandes if EXECUTION.fullmatch(d + ".lib"))
        if execution:
            # Le dossier de sortie dit la crate ; le hachage n'apprend rien.
            par_demande[" ".join(execution)].add(re.sub(r"-[0-9a-f]{16}", "", str(fichier.relative_to(dossier))))
    print(f"OBJETS : {len(fichiers)} bibliothèques lues")
    for demande, noms in sorted(par_demande.items()):
        print(f"RÉCLAME {demande} : {len(noms)} — {', '.join(sorted(noms)[:12])}")


def sans_dates(octets):
    """Une archive ou un objet COFF, dates effacées : elles changent à chaque compilation."""
    donnees = bytearray(octets)

    def objet(debut):
        if donnees[debut : debut + 2] == b"\x64\x86":
            donnees[debut + 4 : debut + 8] = bytes(4)
        elif donnees[debut : debut + 4] == b"\0\0\xff\xff":
            donnees[debut + 8 : debut + 12] = bytes(4)

    if not donnees.startswith(b"!<arch>\n"):
        objet(0)
        return bytes(donnees)
    place = 8
    while place + 60 <= len(donnees):
        taille = int(donnees[place + 48 : place + 58])
        donnees[place + 16 : place + 28] = b" " * 12
        objet(place + 60)
        place += 60 + taille + taille % 2
    return bytes(donnees)


def releve(dossier):
    for fichier in sorted(pathlib.Path(dossier).rglob("*")):
        if fichier.is_file() and fichier.suffix.lower() in (".o", ".obj", ".lib", ".a", ".res"):
            nom = fichier.relative_to(dossier).as_posix()
            print(hashlib.sha256(sans_dates(fichier.read_bytes())).hexdigest()[:16], nom)


{"lire": lire, "objets": objets, "releve": releve}[sys.argv[1]](sys.argv[2])
