#!/usr/bin/env bash
# Essai de verifier-adr.sh : chaque cas prépare un dossier d'ADR, lance le contrôle, et vérifie
# le code de sortie et, pour un refus, un mot attendu dans le message (#1321).
set -uo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
rates=0

# essai <nom> <code attendu> <mot dans le message, ou vide> — le reste : des fichiers « nom=>contenu »
# à écrire dans le dossier d'ADR (le README compris).
essai() {
  nom=$1 code=$2 mot=$3; shift 3
  tmp=$(mktemp -d); recu=0
  for f in "$@"; do printf '%s' "${f#*=>}" > "$tmp/${f%%=>*}"; done
  journal=$("$ici/verifier-adr.sh" "$tmp" 2>&1) || recu=$?
  if [ "$recu" != "$code" ]; then
    echo "RATÉ  $nom : code $recu (attendu $code)"; sed 's/^/        /' <<< "$journal"; rates=$((rates + 1))
  elif [ -n "$mot" ] && ! grep -qF -- "$mot" <<< "$journal"; then
    echo "RATÉ  $nom : « $mot » absent du message"; sed 's/^/        /' <<< "$journal"; rates=$((rates + 1))
  else
    echo "ok    $nom"
  fi
  rm -rf "$tmp"
}

# Une liste de README qui pointe vers les fichiers nommés.
liste() { printf '# Décisions\n\n## La liste\n\n| N° | Décision |\n|---|---|\n'; for f in "$@"; do printf '| [%s](%s) | essai |\n' "${f%%-*}" "$f"; done; }

essai "tout en règle" 0 "" \
  "0001-un.md=>décision" "0002-deux.md=>décision" "README.md=>$(liste 0001-un.md 0002-deux.md)"

essai "le modèle n'a pas besoin d'être listé" 0 "" \
  "0000-modele.md=>modèle" "0001-un.md=>décision" "README.md=>$(liste 0001-un.md)"

essai "deux décisions au même numéro" 1 "0002" \
  "0002-un.md=>décision" "0002-deux.md=>décision" "README.md=>$(liste 0002-un.md 0002-deux.md)"

essai "un ADR absent de la liste" 1 "0002-deux.md" \
  "0001-un.md=>décision" "0002-deux.md=>décision" "README.md=>$(liste 0001-un.md)"

essai "un dossier sans aucun ADR passe" 0 "" "README.md=>$(liste)"

essai "trois au même numéro : les trois fichiers nommés" 1 "0002-trois.md" \
  "0002-un.md=>d" "0002-deux.md=>d" "0002-trois.md=>d" "README.md=>$(liste 0002-un.md 0002-deux.md 0002-trois.md)"

# Les vrais ADR du dépôt sont contrôlés sur chaque PR par le job « Fichiers changés » (checks.yml)
# et par « npm run verifier » : cet essai-ci ne vérifie que la logique du contrôle, sur des cas
# fabriqués, donc sans dépendre du dossier docs/adr (essais-publication.yml ne prend qu'outils).

[ "$rates" -eq 0 ] || { echo "$rates essai(s) raté(s)."; exit 1; }
echo "Tous les essais passent."
