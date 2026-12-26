#!/bin/bash
# Essai de l'étape « Contenu interdit dans l'état final de la PR, et dans son historique » du
# workflow « Contenu interdit » (#1362). L'étape est sortie du YAML et jouée telle qu'elle est
# écrite, dans un dépôt jetable, sur des PR d'essai. Lancé par le job « Essais des contrôles ».
#
#   outils/contenu-interdit-historique.essai.sh
#
# La règle : l'état final de la PR fait échouer, son historique avertit seulement.
# Neuf cas : une PR propre ; une ligne interdite dans un ancien commit, remplacée ensuite ; une
# ligne interdite dans l'état final ; les deux à la fois, dans deux fichiers ; une ligne
# apportée par un commit de fusion de la branche ; un nom de fichier qui porte une commande du
# journal ; une PR qui s'écrit un `.gitleaksignore` ; la file de fusion ; des règles illisibles.
#
# Il faut gitleaks, jq et ruby (pour lire le YAML). Sur un poste où l'un manque, l'essai est
# sauté ; dans la CI, il échoue.
set -euo pipefail
# Lancé depuis un crochet ou `rebase -x`, git exporte GIT_DIR (celui de la worktree) : l'essai
# travaillerait dans ce dépôt-là.
unset $(git rev-parse --local-env-vars)
export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"

depot=$(cd "$(dirname "$0")/.." && pwd)
for outil in gitleaks jq ruby; do
  if ! command -v "$outil" >/dev/null; then
    if [ -n "${CI:-}" ]; then
      echo "$outil manque : l'essai de l'étape ne peut pas tourner." >&2
      exit 1
    fi
    echo "$outil n'est pas installé : essai de l'étape sauté." >&2
    exit 0
  fi
done

dossier=$(mktemp -d)
trap 'rm -rf "$dossier"' EXIT

# L'étape telle qu'elle est écrite : son bloc `run:`, retrouvé par son `id`.
if ! ruby -ryaml -e '
  flux = YAML.safe_load(File.read(ARGV[0], encoding: "UTF-8"), aliases: true)
  etape = flux["jobs"]["contenu"]["steps"].find { |e| e["id"] == "lecture" }
  exit 1 unless etape && etape["run"]
  File.write(ARGV[1], etape["run"])
' "$depot/.github/workflows/contenu-interdit.yml" "$dossier/etape.sh"; then
  echo "ÉCHEC : l'étape « lecture » du job « contenu » est introuvable dans contenu-interdit.yml." >&2
  exit 1
fi
bash -n "$dossier/etape.sh"

# La ligne interdite : une donnée fictive, sur un vrai nom de serveur pour éprouver la règle.
# Ici, sa ligne porte un commentaire pour que le contrôle de la PR ne s'arrête pas sur ce
# fichier ; le dépôt jetable la reçoit sans ce commentaire.
INTERDITE='contact : @agent.fictif:agent.tchap.gouv.fr' # gitleaks:allow

mkdir "$dossier/depot"
cd "$dossier/depot"
g() { git -c user.name=essai -c user.email=essai@exemple.fr -c commit.gpgsign=false -c core.hooksPath=/dev/null "$@"; }
git init -q -b main .
mkdir docs
printf 'un\ndeux\n' > docs/contact.md
g add -A
g commit -q -m "main"
base=$(git rev-parse HEAD)

# branche <nom> : une branche de PR, qui part de main.
branche() { g checkout -q -f -b "$1" "$base"; }
# commit <message> : tout ce qui a changé ; rend les 8 premiers caractères du commit.
commit() { g add -A; g commit -q -m "$1"; git rev-parse --short=8 HEAD; }

# jouer <branche> [merge_group] : la copie que voit la CI, puis l'étape. Sur une PR, la copie
# est le commit de fusion de la branche dans main ; dans la file, l'écrasement de la branche.
# Les règles sont celles du dépôt, posées hors de la copie. Remplit `sortie` et `code`.
jouer() {
  local evenement=${2:-pull_request} rt="$dossier/rt-$1" tete
  mkdir -p "$rt/regles"
  cp "${REGLES:-$depot/.gitleaks.toml}" "$rt/regles/.gitleaks.toml"
  g checkout -q -f --detach "$base"
  if [ "$evenement" = pull_request ]; then
    g merge -q --no-ff -m "fusion d'essai" "$1"
    tete=$(git rev-parse "$1")
  else
    g merge -q --squash "$1" >/dev/null
    g commit -q -m "écrasement d'essai"
    tete=$(git rev-parse HEAD)
    ecrasement=$(git rev-parse --short=8 HEAD)
  fi
  code=0
  sortie=$(RUNNER_TEMP="$rt" EVENEMENT="$evenement" BASE="$base" TETE="$tete" \
    bash "$dossier/etape.sh" 2>&1) || code=$?
}

echecs=0
# attendu <nom du cas> <code> <erreurs> <avertissements> [+texte | -texte]... : le code de
# l'étape, le nombre d'annotations, puis ce que la sortie doit contenir (+) ou non (-).
attendu() {
  local nom=$1 code_voulu=$2 erreurs_voulues=$3 avertis_voulus=$4 erreurs avertis attente dit=""
  shift 4
  erreurs=$(printf '%s\n' "$sortie" | grep -c '^::error' || true)
  avertis=$(printf '%s\n' "$sortie" | grep -c '^::warning' || true)
  if [ "$code" != "$code_voulu" ]; then
    dit="code $code, attendu $code_voulu"
  elif [ "$erreurs" != "$erreurs_voulues" ] || [ "$avertis" != "$avertis_voulus" ]; then
    dit="$erreurs erreur(s) et $avertis avertissement(s), attendu $erreurs_voulues et $avertis_voulus"
  elif printf '%s\n' "$sortie" | grep -q -F 'agent.fictif'; then
    dit="le contenu trouvé est écrit dans le journal"
  fi
  for attente; do
    if [ -n "$dit" ]; then
      break
    fi
    case "$attente" in
      +*) printf '%s\n' "$sortie" | grep -q -F -- "${attente#+}" || dit="« ${attente#+} » manque" ;;
      -*) ! printf '%s\n' "$sortie" | grep -q -F -- "${attente#-}" || dit="« ${attente#-} » ne devait pas paraître" ;;
    esac
  done
  if [ -n "$dit" ]; then
    echo "ÉCHEC, $nom : $dit." >&2
    # En retrait : dans la CI, une ligne qui commence par « :: » serait prise pour une commande.
    printf '%s\n' "$sortie" | sed 's/^/    | /' >&2
    echecs=$((echecs + 1))
  else
    echo "  $nom : code $code, $erreurs erreur(s), $avertis avertissement(s)."
  fi
}

# 1. Une PR propre.
branche propre
echo trois >> docs/contact.md
commit "une ligne permise" >/dev/null
jouer propre
attendu "PR propre" 0 0 0 "+Rien d'interdit" "-::notice"

# 2. Une ligne interdite dans un ancien commit, remplacée ensuite : la PR passe, avertie. C'est le
# cas de la PR 1156, qu'aucun commit de plus ne pouvait rendre verte.
branche ancien
printf '%s\n' "$INTERDITE" >> docs/contact.md
ajout=$(commit "ajout")
printf 'un\ndeux\ntrois\n' > docs/contact.md
commit "ligne remplacée" >/dev/null
jouer ancien
attendu "ancien commit, ligne remplacée ensuite" 0 0 1 \
  "+::warning file=docs/contact.md,line=3,title=Historique de la PR (identifiant-matrix dans le commit $ajout)::" \
  "+docs/contact.md, ligne 3 dans le commit $ajout. " \
  "+Si c'est un vrai secret, il se révoque." \
  "+SECURITY.md" \
  "+::notice title=Historique de la PR::1 relevé(s)"

# 3. Une ligne interdite dans l'état final : la PR échoue, sur le bon fichier et la bonne ligne.
# Le même relevé dans l'historique n'est pas répété en avertissement.
branche final
printf '%s\n' "$INTERDITE" >> docs/contact.md
commit "ajout" >/dev/null
jouer final
attendu "état final" 1 1 0 \
  "+::error file=docs/contact.md,line=3,title=Contenu interdit (identifiant-matrix)::" \
  "+docs/contact.md, ligne 3, état final de la PR." \
  "-::notice"

# 4. Les deux à la fois, dans deux fichiers : une erreur pour l'état final, un avertissement
# pour le fichier que l'état final n'a plus.
branche deux
printf '%s\n' "$INTERDITE" > docs/retire.md
ajout=$(commit "ajout dans un fichier")
g rm -q docs/retire.md
printf 'zéro\n%s\n' "$INTERDITE" > docs/garde.md
commit "retrait, et ajout dans un autre" >/dev/null
jouer deux
attendu "état final et ancien commit" 1 1 1 \
  "+::error file=docs/garde.md,line=2,title=Contenu interdit (identifiant-matrix)::" \
  "+::warning file=docs/retire.md,line=1,title=Historique de la PR (identifiant-matrix dans le commit $ajout)::" \
  "+docs/retire.md, ligne 1 dans le commit $ajout. " \
  "+::notice title=Historique de la PR::1 relevé(s)"

# 5. Une ligne apportée par un commit de fusion de la branche. L'historique ne lit pas les
# commits de fusion ; l'état final la contient.
branche cote
echo b > docs/b.md
commit "à côté" >/dev/null
branche fusion
echo a > docs/a.md
commit "un fichier" >/dev/null
g merge -q --no-ff --no-commit cote >/dev/null 2>&1
printf '%s\n' "$INTERDITE" >> docs/contact.md
commit "fusion, avec une ligne de plus" >/dev/null
jouer fusion
attendu "ligne apportée par un commit de fusion" 1 1 0 \
  "+::error file=docs/contact.md,line=3,title=Contenu interdit (identifiant-matrix)::"

# 6. Un nom de fichier qui porte un saut de ligne et une commande du journal : échappé, il
# n'écrit qu'une annotation, la sienne.
branche nom
printf '%s\n' "$INTERDITE" > $'docs/x\n::error::fausse erreur, vrai nom : a%b.md'
commit "nom piégé" >/dev/null
jouer nom
attendu "nom de fichier piégé" 1 1 0 \
  "+::error file=docs/x%0A%3A%3Aerror%3A%3Afausse erreur%2C vrai nom %3A a%25b.md,line=1,title=" \
  "+ : docs/x%0A::error::fausse erreur, vrai nom : a%25b.md, ligne 1, état final de la PR."

# 7. Une PR qui s'écrit un `.gitleaksignore` : il ne compte pas.
branche ignore
printf '%s\n' "$INTERDITE" >> docs/contact.md
printf 'docs/contact.md:identifiant-matrix:3\n' > .gitleaksignore
commit "ajout, et de quoi l'ignorer" >/dev/null
jouer ignore
attendu "PR qui s'écrit un .gitleaksignore" 1 1 0 \
  "+::error file=docs/contact.md,line=3,title=Contenu interdit (identifiant-matrix)::"

# 8. La file de fusion : le commit lu est l'écrasement de la PR, et il fait échouer. Ce que la
# branche a remplacé avant n'y est plus.
jouer final merge_group
attendu "file de fusion, ligne interdite" 1 1 0 \
  "+::error file=docs/contact.md,line=3,title=Contenu interdit (identifiant-matrix)::" \
  "+docs/contact.md, ligne 3, commit $ecrasement."
jouer ancien merge_group
attendu "file de fusion, ligne remplacée avant" 0 0 0 "+Rien d'interdit"

# 9. Des règles illisibles : le contrôle échoue, il ne passe pas.
echo "ceci n'est pas du TOML [" > "$dossier/regles-cassees.toml"
REGLES="$dossier/regles-cassees.toml" jouer propre
attendu "règles illisibles" 1 1 0 "+::error::gitleaks a échoué"

if [ "$echecs" != 0 ]; then
  exit 1
fi
echo "Étape « Contenu interdit dans l'état final de la PR, et dans son historique » : 9 cas, comme attendu."
