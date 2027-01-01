#!/usr/bin/env bash
# Essai de titre-pr.sh : chaque cas donne un titre, et vérifie le code de sortie et un mot du message.
set -uo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
rates=0

# essai <code attendu> <mot du message> <titre> [date d'ouverture de la PR]
essai() {
  local code=$1 mot=$2 recu=0 journal; shift 2
  journal=$("$ici/titre-pr.sh" "$@" 2>&1) || recu=$?
  if [ "$recu" != "$code" ]; then
    echo "RATÉ  « $1 » : code $recu (attendu $code)"; echo "$journal"; rates=$((rates + 1))
  elif ! grep -qF -- "$mot" <<< "$journal"; then
    echo "RATÉ  « $1 » : « $mot » absent du message"; echo "$journal"; rates=$((rates + 1))
  else
    echo "ok    $1"
  fi
}

bon="Titre au bon format"
essai 0 "$bon" "feat(telephone): ajouter un bouton « Fermer » dans le tiroir des équipes (#1337)"
essai 0 "$bon" "fix(recherche): le focus revient dans le champ (#12, #34)"
essai 0 "$bon" "feat(stockage)!: les brouillons changent de format (#12)"
for t in feat fix docs test refactor perf build ci chore revert; do essai 0 "$bon" "$t(tui): une phrase"; done
essai 0 "$bon" "build(deps): bump the actions group with 2 updates"
essai 0 "$bon" "docs(adr): Écrire l'ADR 0013 : la suite"
essai 0 "$bon" "fix(tui/app): zone avec une barre"
essai 0 "$bon" "test(e2e-mac): zone avec un chiffre et un tiret"

outil="écrit par un outil"
essai 0 "$outil" "Version 0.4.31"
essai 0 "$outil" 'Revert "Téléphone : un bouton (#12) (#34)"'
essai 1 "ne commence pas par un type" "Version 0.4.31 des essais"
essai 1 "ne commence pas par un type" "Version 0.4"
essai 1 "ne commence pas par un type" "Revert le bouton Fermer"

essai 1 "ne commence pas par un type" "Téléphone : un bouton « Fermer » (#12)"
essai 1 "ne commence pas par un type" "un bouton Fermer"
essai 1 "ne commence pas par un type" ""
essai 1 "« correctif » n'est pas un type connu" "correctif(recherche): le focus revient"
essai 1 "« Fix » n'est pas un type connu" "Fix(recherche): le focus revient"
essai 1 "« fixe » n'est pas un type connu" "fixe: le focus revient"
essai 1 "Il manque la zone" "fix: le focus revient"
essai 1 "Il manque la zone" "fix!: le focus revient"
essai 1 "La zone s'écrit" "fix(Recherche): le focus revient"
essai 1 "La zone s'écrit" "fix(téléphone): le focus revient"
essai 1 "La zone s'écrit" "fix(): le focus revient"
essai 1 "Pas d'espace avant" "fix(recherche) : le focus revient"
essai 1 "Il manque les deux-points" "fix(recherche) le focus revient"
essai 1 "Il faut une espace" "fix(recherche):le focus revient"
essai 1 "Il faut une espace" "fix(recherche): "
essai 1 "ne commence pas par un type" " fix(recherche): une espace au début"
essai 1 "ne commence pas par un type" "WIP fix(recherche): le focus revient"

# Une PR ouverte avant la règle garde son titre ; à la seconde de la règle, elle la suit.
ancien="Téléphone : un bouton « Fermer » (#12)"
essai 0 "ouverte avant la règle" "$ancien" 2026-12-28T21:19:35Z
essai 1 "ne commence pas par un type" "$ancien" 2026-12-28T21:19:36Z
essai 1 "ne commence pas par un type" "$ancien" 2027-01-04T08:00:00Z
essai 0 "$bon" "fix(recherche): le focus revient" 2026-12-20T08:00:00Z

# Un titre vient de n'importe qui : il ne lance rien et n'écrit pas de commande GitHub.
essai 1 "Titre : ::error::" "::error::faux"
# shellcheck disable=SC2016 # le texte doit rester tel quel
essai 0 'Titre : fix(ci): $(touch intrus) `id`' 'fix(ci): $(touch intrus) `id`'
journal=$("$ici/titre-pr.sh" $'fix(ci): un\n::error::deux')
if [ "${journal#*$'\n'::}" != "$journal" ]; then
  echo "RATÉ  un retour à la ligne dans le titre écrit une commande GitHub"; rates=$((rates + 1))
else
  echo "ok    un retour à la ligne dans le titre reste sur sa ligne"
fi

if [ "$rates" != 0 ]; then echo "$rates essai(s) raté(s)."; exit 1; fi
echo "Tous les essais passent."
