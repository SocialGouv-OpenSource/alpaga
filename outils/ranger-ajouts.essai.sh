#!/usr/bin/env bash
# Cas fabriqués pour ranger-ajouts.mjs (#1933) : un petit guide, une petite recette et leurs ajouts.
# Usage : outils/ranger-ajouts.essai.sh
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/ranger-ajouts.mjs
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
rate=0

neuf() {
  rm -rf docs
  mkdir -p docs/ajouts
  echo "La forme d'un ajout." > docs/ajouts/README.md
  printf '%s\n' '# Guide' '' 'Sans liste.' '' '## Écrire' '' '- **Mentionner quelqu’un.** Tapez « @ ».' \
    '  - Un détail.' '- **Réagir.** Cliquez.' '' 'Un paragraphe.' '' '## Canaux' '' '- **Créer.** « + ».' > docs/guide.md
  printf '%s\n' '# Recette' '' '```bash' '# Fils' '```' '' '### Messages' '' '- [ ] Envoyer (#1).' '- [ ] Citer (#2).' \
    '' '### Fils' '' '- [ ] Répondre (#3).' > docs/recette.md
}
ajout() { printf '%s\n' "${@:2}" > "docs/ajouts/$1"; }
dire() { # nom, puis la commande à réussir
  if "${@:2}"; then echo "ok    $1"; else echo "RATÉ  $1"; rate=1; fi
}
lignes() { [ "$(sed -n "$2p" "$1")" = "$3" ]; } # fichier, lignes, contenu attendu
refuse() { # nom, morceau attendu du message ; rien ne doit avoir changé
  local avant apres sortie code=0
  avant=$(find docs -type f -exec cksum {} + | sort)
  sortie=$(node "$script" 2>&1) || code=$?
  apres=$(find docs -type f -exec cksum {} + | sort)
  if [ "$code" = 1 ] && [ "$avant" = "$apres" ] && grep -Fq -- "$2" <<< "$sortie"; then echo "ok    $1"; else
    echo "RATÉ  $1 : code $code, « $sortie »"; rate=1
  fi
}

neuf
ajout 20.md '# guide : Écrire' '- **Vingt.** Fin de liste.' '' '# recette : Messages' 'après : Envoyer' '- [ ] Vingt (#20).'
ajout 9.md "# guide : Écrire" "après : Mentionner quelqu'un" '- **Neuf.** Après la mention et son détail.' '  - Son détail.'
ajout 100-suite.md '# guide : Écrire' 'après : Mentionner quelqu’un.' '- **Cent.** Après neuf.' '# recette : Fils' '- [ ] Cent (#100).'
avant=$(cksum docs/*.md docs/ajouts/*)
dire "à blanc : prêt" node "$script" --verifier
dire "à blanc : rien ne change" [ "$avant" = "$(cksum docs/*.md docs/ajouts/*)" ]
dire "rangement" node "$script"
dire "les ajouts sont effacés, pas le mode d'emploi" [ "$(ls docs/ajouts)" = README.md ]
dire "guide : à sa place, dans l'ordre des tickets" lignes docs/guide.md 7,13 "- **Mentionner quelqu’un.** Tapez « @ ».
  - Un détail.
- **Neuf.** Après la mention et son détail.
  - Son détail.
- **Cent.** Après neuf.
- **Réagir.** Cliquez.
- **Vingt.** Fin de liste."
dire "guide : le reste ne bouge pas" lignes docs/guide.md '14,$' "
Un paragraphe.

## Canaux

- **Créer.** « + »."
dire "recette : après la ligne citée, et en fin de document" lignes docs/recette.md '9,$' "- [ ] Envoyer (#1).
- [ ] Vingt (#20).
- [ ] Citer (#2).

### Fils

- [ ] Répondre (#3).
- [ ] Cent (#100)."
dire "sans ajout, tout va bien" node "$script"

neuf; ajout 1.md '# guide : Canaux' 'après : Créer' '  - Une précision.'
dire "une ligne en retrait" node "$script"
dire "une ligne en retrait : sous la sienne" lignes docs/guide.md '15,$' "- **Créer.** « + ».
  - Une précision."

neuf; printf '%s\n' '' '  Un paragraphe de « Créer ».' '' 'Hors de la liste.' >> docs/guide.md; ajout 1.md '# guide : Canaux' '- **Fin.** Après le paragraphe.'
dire "un paragraphe en retrait, après une ligne vide" node "$script"
dire "un paragraphe en retrait reste à son entrée" lignes docs/guide.md '15,$' "- **Créer.** « + ».

  Un paragraphe de « Créer ».
- **Fin.** Après le paragraphe.

Hors de la liste."

neuf; printf '%s' "$(cat docs/guide.md)" > docs/guide.md; ajout 1.md '# guide : Canaux' '- **Fin.** Sans saut de ligne avant.'
dire "un document sans saut de ligne final" node "$script"
dire "un document sans saut de ligne final : rien ne se perd" grep -q 'Sans saut de ligne avant' docs/guide.md

neuf; ajout 1.md '# guide : Canaux' '- **Bon.** Ligne juste.'; ajout 2.md '# guide : Cannaux' '- **Non.** Essai.'
refuse "une section inconnue arrête tout, même les bons ajouts" "ajouts/2.md, ligne 1 : pas de section « Cannaux »"
neuf; ajout 1.md '# recette : Fils' 'après : Rien de tel' '- [ ] Essai.'
refuse "la ligne à suivre n'existe pas" "aucune ligne"
neuf; echo '- **Créer.** Encore.' >> docs/guide.md; ajout 1.md '# guide : Canaux' 'après : Créer' '- **Non.** Essai.'
refuse "deux lignes à suivre possibles" "2 lignes"
neuf; printf '\n## Canaux\n\n- Doublon.\n' >> docs/guide.md; ajout 1.md '# guide : Canaux' '- **Non.** Essai.'
refuse "deux sections du même nom" "plusieurs sections"
neuf; ajout 1.md '# guide : Guide' '- **Non.** Essai.'
refuse "une section sans liste" "n'a pas de liste"
neuf; ajout 1.md '# guide : Canaux' '- **Créer.** « + ».'
refuse "une ligne déjà dans le document" "déjà dans"
neuf; ajout 1.md '# guide : Canaux' '- **Deux fois.** Essai.'; ajout 2.md '# guide : Canaux' '- **Deux fois.** Essai.'
refuse "la même ligne dans deux fichiers" "aussi dans 1.md"
neuf; ajout 1.md '- **Non.** Essai.'
refuse "pas de titre" "il manque le titre"
neuf; ajout 1.md '# changelog : Canaux' '- **Non.** Essai.'
refuse "un autre document" "un titre s'écrit"
neuf; ajout 1.md '# guide : Canaux' 'Une phrase sans tiret.'
refuse "une ligne sans tiret" "commence par « - »"
neuf; ajout 1.md '# recette : Fils' '- Sans case.'
refuse "une ligne de recette sans case" "« - [ ] »"
neuf; ajout 1.md '# guide : Canaux' '  - Une précision.'
refuse "une ligne en retrait sans « après : »" "complète une autre ligne"
neuf; ajout 1.md '# guide : Canaux'
refuse "un titre sans ligne" "aucune ligne à ranger"
neuf; : > docs/ajouts/1.md
refuse "un fichier vide" "le fichier est vide"
neuf; ajout citer.md '# guide : Canaux' '- **Non.** Essai.'
refuse "un nom sans numéro" "le nom est le numéro du ticket"

exit "$rate"
