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
# Le gitleaks de devbox, quand le commit part d'un terminal où direnv n'a pas chargé
# l'environnement, depuis un éditeur par exemple : celui de la copie validée de devbox.json,
# rangée dans le dossier de git (.envrc), de cette worktree puis du clone. Jamais celui de
# .devbox/ dans l'arbre de travail, qu'une branche peut fournir.
for dossier in "$(git rev-parse --absolute-git-dir)" "$(git rev-parse --path-format=absolute --git-common-dir)"; do
  export PATH="$PATH:$dossier/alpaga-devbox/.devbox/nix/profile/default/bin"
done

if [ "${1:-}" = installer ]; then
  crochets="$(git rev-parse --path-format=absolute --git-common-dir)/hooks"
  crochet="$crochets/pre-commit"
  marque='Posé par `outils/crochet-contenu.sh installer`'
  mkdir -p "$crochets"
  # Une copie du script et des règles, pas un renvoi vers l'arbre de travail : sur une branche
  # qu'on n'a pas écrite, ce serait le script de la branche qui tournerait au commit. Un crochet
  # déjà posé par cet installateur est remplacé ; le reposer après une mise à jour du script.
  {
    echo '#!/bin/bash'
    echo "# $marque (#1332, #1346) : une copie du script, à reposer après sa mise à jour."
    tail -n +2 outils/crochet-contenu.sh
  } > "$crochets/alpaga-contenu"
  chmod +x "$crochets/alpaga-contenu"
  # Les règles et le .gitleaksignore de référence : ceux de main, au moment de poser le crochet.
  cp .gitleaks.toml "$crochets/alpaga-gitleaks.toml"
  if [ -f .gitleaksignore ]; then cp .gitleaksignore "$crochets/alpaga-gitleaksignore"; else : > "$crochets/alpaga-gitleaksignore"; fi
  # Le dossier dont git lance les crochets (core.hooksPath compris) : si ce n'est pas celui-ci,
  # le crochet posé ne tourne pas ; s'il est dans l'arbre de travail, une branche y pose les siens.
  if ! dossier_crochets=$(git rev-parse --path-format=absolute --git-path hooks 2>/dev/null); then
    echo "git ne résout pas core.hooksPath pour cet arbre : l'installateur ne sait pas quels crochets git lance. Vérifier qu'il désigne un dossier, puis y appeler $crochets/alpaga-contenu depuis un crochet pre-commit." >&2
  elif [ "$dossier_crochets" != "$crochets" ]; then
    case "$dossier_crochets/" in
      "$(git rev-parse --absolute-git-dir)"/*) echo "git lance les crochets de $dossier_crochets (core.hooksPath), pas ceux de $crochets : appeler $crochets/alpaga-contenu depuis un crochet pre-commit de ce dossier." >&2 ;;
      "$(pwd -P)"/*) echo "core.hooksPath désigne un dossier de l'arbre de travail ($dossier_crochets) : une branche y pose les crochets que git lance au commit. Le mettre hors de l'arbre, puis y appeler $crochets/alpaga-contenu depuis un crochet pre-commit." >&2 ;;
      "${crochets%/hooks}"/*) echo "git lance les crochets de $dossier_crochets (core.hooksPath), pas ceux de $crochets : appeler $crochets/alpaga-contenu depuis un crochet pre-commit de ce dossier." >&2 ;;
      *) echo "git lance les crochets de $dossier_crochets (core.hooksPath), pas ceux de $crochets : appeler $crochets/alpaga-contenu depuis un crochet pre-commit de ce dossier." >&2 ;;
    esac
  fi
  if [ -e "$crochet" ] && ! grep -qF "$marque" "$crochet"; then
    echo "Un crochet pre-commit existe déjà : $crochet" >&2
    echo "Il n'est pas remplacé. Pour y ajouter ce contrôle, appelez-y $crochets/alpaga-contenu (une copie, jamais le script de l'arbre de travail)." >&2
    exit 1
  fi
  cp "$crochets/alpaga-contenu" "$crochet"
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

# Les règles et le .gitleaksignore de référence : les copies posées avec le crochet, depuis main.
# Le verdict ne prend ni les règles ni le .gitleaksignore dans une référence au moment du commit
# (le signal plus bas y lit main, seulement pour comparer) : une branche peut en écrire (un tag, ou
# `gh pr checkout` d'une PR dont la branche s'appelle refs/remotes/origin/main).
poses="$(git rev-parse --path-format=absolute --git-common-dir)/hooks"
# Reposer le crochet, par une commande qui vérifie d'abord le script et les règles contre main.
reposer="cd $(printf %q "$(git rev-parse --show-toplevel)") && git fetch origin +refs/heads/main:refs/remotes/origin/main && m=\$(git show-ref --verify --hash refs/remotes/origin/main) && cmp -s outils/crochet-contenu.sh <(git show \"\$m:outils/crochet-contenu.sh\") && cmp -s .gitleaks.toml <(git show \"\$m:.gitleaks.toml\") && cmp -s <(cat .gitleaksignore 2>/dev/null) <(git show \"\$m:.gitleaksignore\" 2>/dev/null) || { echo 'Crochet non reposé : le script, les règles ou le .gitleaksignore de cet arbre diffèrent de ceux de main, ou le fetch a échoué. Le poser depuis main à jour, sans commit ni modification à soi, dans cet arbre ou une autre worktree de ce dépôt : git switch main && git pull --ff-only && outils/crochet-contenu.sh installer' >&2; false; } && outils/crochet-contenu.sh installer"
if [ ! -f "$poses/alpaga-gitleaks.toml" ] || [ ! -f "$poses/alpaga-gitleaksignore" ]; then
  echo "Contenu interdit : règles du crochet absentes ($poses) ; le reposer depuis les fichiers de main : $reposer" >&2
  exit 1
fi
regles="$poses/alpaga-gitleaks.toml"
fichier_ordinaire() { [ -f "$1" ] && [ ! -L "$1" ]; }
# Le script et les règles posés vieillissent quand main les change : le dire, sans arrêter le
# commit. La comparaison se fait avec main (la référence du dépôt distant, à jour au dernier
# fetch), pas avec l'arbre : une branche en retard sur main ne fait pas parler le crochet. Pour un
# avis, une référence forgée ne ferait que taire ou déclencher ce message.
# `GIT_NO_LAZY_FETCH=1 git cat-file blob` : ni fichier homonyme de l'arbre, ni textconv, ni
# téléchargement en clone partiel (git 2.45, ou une version de sécurité de mai 2024 ; un git plus
# ancien télécharge).
main_distant=refs/remotes/origin/main
if git rev-parse -q --verify "$main_distant^{commit}" >/dev/null &&
  { ! cmp -s "$regles" <(GIT_NO_LAZY_FETCH=1 git cat-file blob "$main_distant:.gitleaks.toml" 2>/dev/null) ||
    ! cmp -s <(tail -n +3 "$poses/alpaga-contenu" 2>/dev/null) <(GIT_NO_LAZY_FETCH=1 git cat-file blob "$main_distant:outils/crochet-contenu.sh" 2>/dev/null | tail -n +2); }; then
  echo "Contenu interdit : le crochet posé (script ou règles) n'est plus celui de main, c'est lui qui contrôle ce commit. Le reposer depuis les fichiers de main : $reposer" >&2
fi

# Ni les .gitattributes de la branche : « * -diff » cacherait le contenu à gitleaks (git 2.40
# ou plus). Le dossier courant ne change pas : git passe au crochet un GIT_INDEX_FILE relatif.
export GIT_ATTR_SOURCE
GIT_ATTR_SOURCE=$(git hash-object -t tree /dev/null)
# Ni son .gitleaksignore, que gitleaks lit toujours à la racine de l'arbre : s'il existe, il doit
# être celui posé avec le crochet, à l'octet près.
ignore_pose=$(cat "$poses/alpaga-gitleaksignore")
ignore_arbre=""
if fichier_ordinaire .gitleaksignore; then ignore_arbre=$(cat .gitleaksignore); fi
if [ -L .gitleaksignore ] || { [ -e .gitleaksignore ] && [ ! -f .gitleaksignore ]; } ||
  { [ -n "$ignore_arbre" ] && [ "$ignore_arbre" != "$ignore_pose" ]; }; then
  echo "Contenu interdit : le .gitleaksignore de cet arbre diffère de celui posé avec le crochet ; le commit est arrêté. Ce fichier se relit par une PR. Si main l'a changé, reposer le crochet depuis les fichiers de main : $reposer" >&2
  exit 1
fi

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
