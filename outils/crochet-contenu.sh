#!/bin/bash
# Contenu interdit, avant le commit (#1332) : le contrôle de la CI (workflow « Contenu
# interdit », règles de `.gitleaks.toml`), sur ce poste. La CI ne voit une PR qu'une fois
# poussée, donc déjà publique : ce crochet arrête un secret ou une donnée personnelle avant.
#
#   outils/crochet-contenu.sh installer   pose le crochet pre-commit du dépôt (toutes ses worktrees)
#   outils/crochet-contenu.sh             contrôle ce qui est prêt à être commité (`git add`)
#
# Facultatif : sans gitleaks sur le poste, il ne fait rien, et la CI reste le contrôle.
# Installer gitleaks : https://github.com/gitleaks/gitleaks (sur Mac : `brew install gitleaks`).
set -euo pipefail

export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"
cd "$(git rev-parse --show-toplevel)"
# Le gitleaks de devbox (devbox.json), quand le commit part d'un terminal où direnv n'a
# pas chargé l'environnement, depuis un éditeur par exemple.
export PATH="$PATH:$PWD/.devbox/nix/profile/default/bin"

if [ "${1:-}" = installer ]; then
  crochet="$(git rev-parse --git-common-dir)/hooks/pre-commit"
  if [ -e "$crochet" ]; then
    echo "Un crochet pre-commit existe déjà : $crochet" >&2
    echo "Il n'est pas remplacé. Pour y ajouter ce contrôle, appelez-y outils/crochet-contenu.sh." >&2
    exit 1
  fi
  mkdir -p "$(dirname "$crochet")"
  cat > "$crochet" <<'FIN'
#!/bin/bash
# Posé par `outils/crochet-contenu.sh installer` (#1332). Sur une branche qui n'a pas encore
# le script, il ne fait rien.
script="$(git rev-parse --show-toplevel)/outils/crochet-contenu.sh"
[ -x "$script" ] || exit 0
exec "$script"
FIN
  chmod +x "$crochet"
  echo "Crochet posé : $crochet"
  if ! command -v gitleaks >/dev/null; then
    echo "gitleaks n'est pas installé : le crochet ne fera rien tant qu'il manque."
  fi
  exit 0
fi

if [ -n "${1:-}" ]; then
  echo "Argument inconnu : $1 (installer, ou rien pour contrôler)." >&2
  exit 2
fi

if ! command -v gitleaks >/dev/null; then
  echo "Contenu interdit : gitleaks n'est pas installé, contrôle local sauté. La CI le fera." >&2
  exit 0
fi

# Les règles de main quand elles y sont : celles que la CI appliquera à la PR.
regles=$(mktemp)
trap 'rm -f "$regles"' EXIT
git show origin/main:.gitleaks.toml > "$regles" 2>/dev/null || cp .gitleaks.toml "$regles"

code=0
gitleaks git --pre-commit --staged --config "$regles" --no-banner --verbose --exit-code 3 || code=$?
case "$code" in
  0) exit 0 ;;
  3)
    cat >&2 <<'FIN'

Contenu interdit dans ce dépôt public : le commit est arrêté.
- Une donnée fictive s'écrit sur un serveur fictif (exemple.fr, example.org, .test, .invalid).
- Si elle doit garder un vrai nom de serveur, sa ligne porte le commentaire gitleaks:allow.
- Un vrai secret ou une vraie donnée personnelle ne se commite pas : retirez-les.
Les règles et leur mode d'emploi : .gitleaks.toml.
FIN
    exit 1
    ;;
  *)
    echo "gitleaks a échoué (code $code) : le commit est arrêté. Voir le message ci-dessus." >&2
    exit 1
    ;;
esac
