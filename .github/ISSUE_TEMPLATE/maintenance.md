---
name: Ticket de maintenance
about: Un bug, un essai instable ou une petite retouche, prêt à être pris par l'équipe de maintenance
title: ""
---

<!--
Le dépôt est public : ni vrai nom, ni identifiant Matrix, ni nom de salon, ni adresse e-mail.
Les captures se font en mode démo.

Un ticket par problème. Les trois rubriques « Reproduction », « Fichiers » et « Critère de fin »
se remplissent toutes : sans elles, le ticket n'est pas prêt pour la maintenance.
-->

## Ce qui ne va pas

<!-- Ce qu'on voit, puis ce qu'on attendait : une phrase chacun. -->

- Observé :
- Attendu :

## Reproduction

<!--
Les étapes, depuis le lancement de l'app.
Pour un essai instable : le nom de l'essai, le lien du lancement en échec, et la ligne du journal
qui échoue. La cause est à trouver : ni délai allongé, ni relance de l'essai.
-->

1.
2.

- Plateforme : <!-- Mac, Windows, Linux, iPhone ou Android -->
- Version : <!-- celle d'« À propos d'Alpaga » -->
- En démo (`npm run dev`) : <!-- oui, non, ou pas essayé -->

## Fichiers

<!-- D'après docs/carte-du-code.md : le fichier où chercher d'abord, et l'essai de la zone. -->

- À regarder d'abord :
- Essai à lancer :
- À ne pas toucher : <!-- les chemins sensibles de outils/chemins-sensibles.txt que le défaut côtoie ; « rien de particulier » sinon -->

## Critère de fin

<!--
Ce qui permet de dire « c'est fait » sans interprétation : l'essai qui échoue aujourd'hui
et qui passera, ou ce qu'on voit à l'écran après la correction.
-->

- [ ]
- [ ] Un essai couvre le cas, et `npm run verifier` est vert.
