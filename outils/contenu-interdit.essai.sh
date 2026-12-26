#!/bin/bash
# Essai des règles de `.gitleaks.toml` (#1332) : ce qu'elles doivent refuser, et ce qu'elles
# doivent laisser passer. Lancé par le workflow « Contenu interdit » à chaque PR.
#
#   outils/contenu-interdit.essai.sh
#
# Il faut gitleaks et jq. Sur un poste sans gitleaks, l'essai est sauté ; dans la CI, il échoue.
#
# Les lignes à refuser sont des données fictives, écrites sur de vrais noms de serveur pour
# éprouver les règles. Elles portent `gitleaks:allow`, pour que le contrôle de la PR ne s'arrête
# pas sur ce fichier ; l'essai, lui, lit sans tenir compte de ce commentaire.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"

# gitleaks est épinglé deux fois : dans ce workflow pour la CI, dans devbox.json pour les postes
# (docs/preparer-son-poste.md). Les deux versions restent égales.
version_ci=$(sed -n 's/^ *GITLEAKS_VERSION: *"\([^"]*\)".*/\1/p' .github/workflows/contenu-interdit.yml)
version_poste=$(sed -n 's/.*"gitleaks@\([^"]*\)".*/\1/p' devbox.json)
if [ -z "$version_ci" ] || [ -z "$version_poste" ]; then
  echo "Version de gitleaks introuvable : « $version_ci » dans contenu-interdit.yml, « $version_poste » dans devbox.json." >&2
  exit 1
fi
if [ "$version_ci" != "$version_poste" ]; then
  echo "gitleaks diffère : $version_ci dans contenu-interdit.yml, $version_poste dans devbox.json. Les aligner." >&2
  exit 1
fi

if ! command -v gitleaks >/dev/null; then
  if [ -n "${CI:-}" ]; then
    echo "gitleaks manque : l'essai des règles ne peut pas tourner." >&2
    exit 1
  fi
  echo "gitleaks n'est pas installé : essai des règles sauté." >&2
  exit 0
fi

dossier=$(mktemp -d)
trap 'rm -rf "$dossier"' EXIT

# Une ligne, une règle : la ligne N doit être refusée par la règle N de ATTENDU.
cat > "$dossier/interdit.txt" <<'FIN'
@agent.fictif:agent.tchap.gouv.fr gitleaks:allow
@quelquun:matrix.org gitleaks:allow
!abcdefghijklmnop:agent.tchap.gouv.fr gitleaks:allow
#un-salon-fictif:agent.tchap.gouv.fr gitleaks:allow
quelquun@serveur-fictif.fr gitleaks:allow
192.168.12.34 gitleaks:allow
10.20.30.40 gitleaks:allow
172.20.1.2 gitleaks:allow
FIN
ATTENDU="1 identifiant-matrix
2 identifiant-matrix
3 salon-matrix
4 salon-matrix
5 adresse-e-mail
6 adresse-ip-privee
7 adresse-ip-privee
8 adresse-ip-privee"

# Rien de ce fichier ne doit être refusé.
cat > "$dossier/permis.txt" <<'FIN'
@alice:example.org
@agent:exemple.fr
@bob:serveur.exemple.invalid
@carole:agent.exemple.gouv.fr
!salon:exemple.test
#general:example.com
agent.fictif@exemple.gouv.fr
quelquun@exemple.fr
mailto:Contact@Exemple.fr?subject=Bonjour
git@github.com:SocialGouv-OpenSource/alpaga.git
AppIcon-20x20@2x.png
127.0.0.1
10.0.2.2
Windows 10.0.19041.0
uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1
import { invoke } from "@tauri-apps/api/core";
a:hover, #menu:focus { color: red; }
"device_id": "APPAREIL", "sender_key": "IlRMeOPX2e0MurIyfWEucYBRVOEEUMrOHqn/8mLqMjA",
FIN

# Les règles trouvées dans un fichier : « ligne règle », triées.
trouve() {
  local rapport="$dossier/rapport.json" code=0
  rm -f "$rapport"
  gitleaks dir "$1" --config .gitleaks.toml --ignore-gitleaks-allow --no-banner --log-level error \
    --report-format json --report-path "$rapport" --exit-code 3 || code=$?
  if [ "$code" != 0 ] && [ "$code" != 3 ]; then
    echo "gitleaks a échoué (code $code) : les règles de .gitleaks.toml sont-elles valides ?" >&2
    exit 1
  fi
  jq -r '.[] | "\(.StartLine) \(.RuleID)"' "$rapport" | sort -n -u
}

echecs=0

obtenu=$(trouve "$dossier/interdit.txt")
if [ "$obtenu" != "$ATTENDU" ]; then
  echo "ÉCHEC : ce qui devait être refusé." >&2
  echo "--- attendu (ligne, règle)" >&2
  echo "$ATTENDU" >&2
  echo "--- obtenu" >&2
  echo "$obtenu" >&2
  echecs=$((echecs + 1))
fi

obtenu=$(trouve "$dossier/permis.txt")
if [ -n "$obtenu" ]; then
  echo "ÉCHEC : ces lignes de données fictives sont refusées (ligne, règle) :" >&2
  echo "$obtenu" >&2
  echecs=$((echecs + 1))
fi

if [ "$echecs" != 0 ]; then
  exit 1
fi
echo "Règles de .gitleaks.toml : 8 lignes refusées, 18 lignes permises, comme attendu."
