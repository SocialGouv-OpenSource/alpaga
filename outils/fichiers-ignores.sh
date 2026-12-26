#!/bin/bash
# Fichiers suivis par git alors que `.gitignore` les écarte (#1348). Lancé par le workflow
# « Contenu interdit » sur chaque PR.
#
#   outils/fichiers-ignores.sh          avec les `.gitignore` de la copie
#   outils/fichiers-ignores.sh <base>   aussi avec ceux de <base> : pour une PR, ceux de main
#
# Un tel fichier a été ajouté de force (`git add -f`). Or `git checkout` remplace sans rien dire
# un fichier ignoré du poste par celui que la branche suit. Les dossiers ignorés sont ceux des
# outils (`.devbox/`, `.direnv/`, `node_modules/`) : une branche peut ainsi y poser un programme,
# lancé ensuite à la place d'un outil.
#
# Avec <base>, une PR ne peut pas se couvrir en retirant la ligne de `.gitignore` : ses fichiers
# sont aussi lus avec les règles de la base.
#
# Seuls les `.gitignore` du dépôt comptent, pas les exclusions propres au poste.
# Réussit s'il n'y en a aucun ; sinon les nomme et échoue.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

trouves=$(git ls-files -i -c --exclude-per-directory=.gitignore)

if [ -n "${1:-}" ]; then
  base=$1
  copie=$(mktemp -d)
  trap 'git worktree remove --force "$copie" >/dev/null 2>&1 || rm -rf "$copie"' EXIT
  git worktree add --quiet --detach "$copie" "$base"
  # Les fichiers suivis ici, lus avec les règles de la base. check-ignore sort en 1 quand
  # aucun n'est écarté : ce n'est pas une erreur.
  avec_base=$(git ls-files -z |
    git -C "$copie" -c core.excludesFile=/dev/null check-ignore --no-index --stdin -z |
    tr '\0' '\n' || true)
  trouves=$(printf '%s\n%s\n' "$trouves" "$avec_base" | sed '/^$/d' | sort -u)
fi

if [ -z "$trouves" ]; then
  echo "Aucun fichier suivi n'est écarté par .gitignore."
  exit 0
fi

nombre=$(printf '%s\n' "$trouves" | wc -l | tr -d ' ')
echo "::error title=Fichiers ignorés mais suivis::$nombre fichier(s) suivi(s) par git alors que .gitignore les écarte : ils ont été ajoutés de force."
printf '%s\n' "$trouves" | head -50
cat <<'FIN'

Un fichier que .gitignore écarte ne se commite pas : git checkout le poserait sur chaque poste,
à la place du fichier ou du lien qui s'y trouve. Retirez-le de la PR (git rm --cached), ou
changez la règle de .gitignore dans une PR à part, relue pour cela.
FIN
exit 1
