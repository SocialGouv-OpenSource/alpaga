#!/bin/bash
# Chemins sensibles changés entre deux états du dépôt (#820) : connexion, session, chiffrement,
# données gardées sur l'appareil, mise à jour automatique. La liste et ses règles sont dans
# `outils/chemins-sensibles.txt`.
#
#   outils/chemins-sensibles.sh                    depuis la dernière version jusqu'à HEAD
#   outils/chemins-sensibles.sh v0.4.11 v0.4.12    entre deux états (tags, branches, commits)
#   outils/chemins-sensibles.sh --verifier         chaque règle désigne encore un fichier
#   outils/chemins-sensibles.sh --dernier-tag      le tag de la dernière version
#
# La dernière version est le plus grand tag vX.Y.Z par numéro, pas le plus proche dans
# l'histoire : un tag posé par publier.yml est hors de main, et `git describe` ne le voit pas.
#
# Les formes des règles (fichier entier, lignes changées, lignes ajoutées, fonctions Rust changées,
# paquets d'un Cargo.lock) sont décrites en tête de la liste. Une liste absente, sans règle ou au
# motif invalide l'arrête avec le code 2 : il ne doit pas répondre « rien de sensible » sans avoir lu.
#
# Il écrit, en Markdown, les fichiers sensibles changés, rangés par famille, ou dit qu'il n'y en
# a pas. Il réussit dans les deux cas : c'est un signalement, pas un refus. Dans un workflow,
# il écrit aussi « sensibles=oui » ou « sensibles=non » dans $GITHUB_OUTPUT.
# LISTE=<fichier> lit une autre liste (essais : `outils/chemins-sensibles.essai.sh`).
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
LISTE=${LISTE:-outils/chemins-sensibles.txt}

# Le plus grand tag de version par numéro (v1.0.10 après v1.0.9), où qu'il soit posé.
dernier_tag() {
  # vX.Y.Z seulement : un tag d'essai (v0.4.31-essai.1) n'est pas une version.
  git for-each-ref --sort=-v:refname --format='%(refname:short)' 'refs/tags/v[0-9]*' |
    sed -nE '/^v[0-9]+\.[0-9]+\.[0-9]+$/{p;}' | sed -n 1p
}

if [ "${1:-}" = --dernier-tag ]; then
  tag=$(dernier_tag)
  [ -n "$tag" ] || { echo "Aucun tag de version (vX.Y.Z) dans ce dépôt." >&2; exit 2; }
  echo "$tag"
  exit 0
fi

# Appelle `$1 famille chemin forme motif` pour chaque règle de la liste.
regles() {
  local suite=$1 famille="" ligne chemin forme motif
  while IFS= read -r ligne || [ -n "$ligne" ]; do
    case "$ligne" in
      "" | "#"*) continue ;;
      "["*"]")
        famille=${ligne#\[}
        famille=${famille%\]}
        continue
        ;;
    esac
    forme="" motif="" chemin=$ligne
    for f in "~" "!" "+" "@" "fn"; do
      case "$ligne" in
        *" $f "*) forme=$f chemin=${ligne%% "$f" *} motif=${ligne#* "$f" } && break ;;
      esac
    done
    "$suite" "$famille" "$chemin" "$forme" "$motif"
  done < "$LISTE"
}

# Une règle au motif invalide est une erreur : grep échouerait, et rien ne serait signalé.
verifier_motif() {
  local chemin=$2 motif=$4 etat=0
  REGLES=$((REGLES + 1))
  if [ -n "$motif" ]; then
    echo "" | grep -Eiq -- "$motif" || etat=$?
    if [ "$etat" -gt 1 ]; then
      echo "Motif invalide pour « $chemin » ($1) : $motif" >&2
      FAUTES=$((FAUTES + 1))
    fi
  fi
}

# --verifier : une règle sans fichier en est une aussi.
verifier_regle() {
  local chemin=$2
  if [ -z "$(git ls-files -- "$chemin")" ]; then
    echo "Aucun fichier pour « $chemin » ($1) : renommé ou supprimé ? Mettre $LISTE à jour." >&2
    FAUTES=$((FAUTES + 1))
  fi
}

# Les lignes ajoutées à un fichier, « numéro<TAB>texte », sans les commentaires ni les modules
# d'essai d'un fichier Rust. Un module finit à l'accolade du même retrait : rustfmt y veille.
ajoutees() {
  { git show "$JUSQUA:$1" 2>/dev/null || true; } | awk '
    NR == FNR { if (/^@@/) { split($3, p, /[+,]/); n = p[2] + 0; lu = 1 } else if (lu && /^\+/) neuves[n++] = 1; next }
    {
      match($0, /^[ \t]*/); retrait = substr($0, 1, RLENGTH); reste = substr($0, RLENGTH + 1)
      if (dedans) { if (index($0, fin) == 1) dedans = 0; next }
      if (essai && reste ~ /^(pub(\([a-z]+\))? )?mod [A-Za-z_0-9]+ \{$/) { dedans = 1; fin = retrait "}"; essai = 0; next }
      if (reste !~ /^#\[/) essai = 0
      if (reste ~ /^#\[cfg\((all\()?test[,)]/) essai = 1
      if (FNR in neuves && reste !~ /^(\/\/|\/\*|\* )/) print FNR "\t" reste
    }' <(git diff -U0 "$DEPUIS" "$JUSQUA" -- "$1") -
}

# Paquets d'un Cargo.lock à un état donné : « nom version », un par ligne.
paquets() {
  git show "$1:$2" 2>/dev/null |
    awk -F'"' '/^name = /{nom=$2} /^version = /{if (nom != "") print nom, $2; nom=""}' | sort -u
}

# Une règle : écrit « famille<TAB>ligne de liste Markdown » pour chaque fichier qu'elle signale.
signaler_regle() {
  local famille=$1 chemin=$2 forme=$3 motif=$4 fichier n
  while IFS= read -r fichier; do
    [ -n "$fichier" ] || continue
    case "$forme" in
      "")
        printf '%s\t- `%s`\n' "$famille" "$fichier"
        ;;
      "~" | "!")
        local inverse=""
        [ "$forme" = "!" ] && inverse="-v"
        n=$(git diff -U0 "$DEPUIS" "$JUSQUA" -- "$fichier" | grep -E '^[+-]' | grep -Ev '^(\+\+\+|---) ' |
          grep -Eic $inverse -- "$motif" || true)
        [ "${n:-0}" -gt 0 ] && printf '%s\t- `%s` : %s\n' "$famille" "$fichier" "$n ligne(s) changée(s)"
        ;;
      "+")
        case "$fichier" in
          *_tests.rs | */tests.rs | */essais.rs | */tests/* | *.test.ts | *.test.tsx) continue ;;
        esac
        # Les trois premières lignes. Le texte vient de la PR : un accent grave ou un retour
        # chariot le ferait sortir de son cadre, et s'afficher comme du Markdown.
        n=$(ajoutees "$fichier" | grep -Ei -- "$motif" | tr -d '`\r' | awk -F'\t' '
          NR <= 3 { texte = $0; sub(/^[^\t]*\t/, "", texte); gsub(/\t/, " ", texte); vus = vus (NR > 1 ? " ; " : "") "ligne " $1 " `" substr(texte, 1, 100) "`" }
          END { if (NR) print NR " ligne(s) ajoutée(s) : " vus (NR > 3 ? " ; …" : "") }' || true)
        [ -n "$n" ] && printf '%s\t- `%s` : %s\n' "$famille" "$fichier" "$n"
        ;;
      "fn")
        n=$(git -c core.attributesFile="$ATTRIBUTS" diff -U0 "$DEPUIS" "$JUSQUA" -- "$fichier" |
          awk -v motif="$motif" '
            function nom_de(ligne) { return match(ligne, /fn [A-Za-z_0-9]+/) ? substr(ligne, RSTART + 3, RLENGTH - 3) : "" }
            /^(\+\+\+|---) / { next }
            /^@@/ { nom = nom_de($0); next }
            /^[+-]/ { if (nom_de($0) != "") nom = nom_de($0); if (nom != "" && tolower(nom) ~ motif) vus[nom] = 1 }
            END { for (n in vus) print n }' | sort | tr '\n' ' ' | sed 's/ $//')
        [ -n "$n" ] && printf '%s\t- `%s` : fonctions %s\n' "$famille" "$fichier" "$n"
        ;;
      "@")
        n=$(diff <(paquets "$DEPUIS" "$fichier") <(paquets "$JUSQUA" "$fichier") | grep -E '^[<>] ' |
          cut -d' ' -f2 | grep -Ei -- "$motif" | sort -u | tr '\n' ' ' | sed 's/ $//' || true)
        [ -n "$n" ] && printf '%s\t- `%s` : paquets %s\n' "$famille" "$fichier" "$n"
        ;;
    esac
  done < <(git -c core.quotePath=false diff --name-only "$DEPUIS" "$JUSQUA" -- "$chemin")
  return 0
}

FAUTES=0 REGLES=0
[ -f "$LISTE" ] && [ -r "$LISTE" ] || { echo "Liste illisible : $LISTE" >&2; exit 2; }
regles verifier_motif
[ "$REGLES" -gt 0 ] || { echo "Aucune règle dans $LISTE." >&2; exit 2; }
[ "$FAUTES" -eq 0 ] || exit 2

if [ "${1:-}" = "--verifier" ]; then
  regles verifier_regle
  [ "$FAUTES" -eq 0 ] || exit 1
  echo "Liste des chemins sensibles : chaque règle désigne un fichier."
  exit 0
fi

# Pour la forme « fn » : avec ce pilote, git nomme la fonction Rust qui entoure chaque morceau.
ATTRIBUTS=$(mktemp)
trap 'rm -f "$ATTRIBUTS"' EXIT
echo '*.rs diff=rust' > "$ATTRIBUTS"

DEPUIS=${1:-$(dernier_tag)}
JUSQUA=${2:-HEAD}
[ -n "$DEPUIS" ] || { echo "Aucun tag de version (vX.Y.Z) : donner l'état de départ." >&2; exit 2; }
git rev-parse --verify --quiet "$DEPUIS^{commit}" > /dev/null || { echo "État inconnu : $DEPUIS" >&2; exit 2; }
git rev-parse --verify --quiet "$JUSQUA^{commit}" > /dev/null || { echo "État inconnu : $JUSQUA" >&2; exit 2; }

trouves=$(regles signaler_regle | sort -u)
if [ -z "$trouves" ]; then
  echo "Aucun chemin sensible n'a changé depuis \`$DEPUIS\`."
  sensibles=non
else
  echo "Des chemins sensibles ont changé depuis \`$DEPUIS\` :"
  # Dans l'ordre des familles de la liste.
  grep -E '^\[.*\]$' "$LISTE" | tr -d '[]' | while IFS= read -r famille; do
    lignes=$(printf '%s\n' "$trouves" | awk -F'\t' -v f="$famille" '$1 == f {print $2}')
    # Un « if », pas « && » : une dernière famille sans ligne ferait échouer la boucle, et le script.
    if [ -n "$lignes" ]; then printf '\n**%s**\n%s\n' "$famille" "$lignes"; fi
  done
  sensibles=oui
fi
if [ -n "${GITHUB_OUTPUT:-}" ]; then echo "sensibles=$sensibles" >> "$GITHUB_OUTPUT"; fi
