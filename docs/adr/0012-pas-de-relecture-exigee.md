# 0012. Pas de relecture exigée par GitHub tant que deux équipes partagent un compte

- **Date** : 2026-12-27
- **Statut** : proposé
- **Équipe** : DEVOPS
- **Équipes engagées** : toutes
- **Tickets et PR** : #1329 (point 4), #820

## Contexte

Un fichier `CODEOWNERS` dit à qui appartient un chemin. Avec la règle qui va avec, GitHub refuse une PR sur ce chemin tant qu'un de ses propriétaires ne l'a pas approuvée.

GitHub ne laisse pas l'auteur d'une PR l'approuver. Or l'équipe principale et la maintenance ouvrent leurs PR sous le même compte : aucune des deux ne pourrait approuver l'autre. Chaque PR sur un fichier sensible attendrait une personne d'une autre équipe.

Ce qui existe déjà :

- « npm run verifier » et « Garde de maintenance » sont exigées pour entrer dans `main`, par la file de fusion.
- La garde arrête une PR de maintenance qui touche un chemin sensible, `.github/` ou un numéro de version, jusqu'à l'étiquette `relu-coeur`, posée par l'équipe principale.
- La PR de version dit quels chemins sensibles ont changé depuis la version précédente (#820).

## Décision

Le dépôt n'a pas de fichier `CODEOWNERS`, et aucune approbation n'est exigée pour fusionner.

La décision se revoit dès que chaque équipe a son propre compte GitHub.

## Conséquences

**La limite, dite clairement : une PR peut entrer dans `main` sans qu'aucune personne ne l'ait relue**, y compris sur la connexion, le chiffrement, les pipelines ou la mise à jour automatique. Les vérifications automatiques, elles, restent exigées.

- « Garde de maintenance » ne vaut que pour les PR de maintenance. Elle arrête une erreur, pas une intention : l'étiquette se pose avec le droit d'écriture.
- Demander une relecture sur un changement sensible reste l'affaire de l'auteur.
- La liste des chemins sensibles dans la PR de version est le dernier moment où ces changements se voient avant de partir chez les agents. Il faut la lire.
- Une PR ne reste pas bloquée faute d'un relecteur disponible.

## Options écartées

- **`CODEOWNERS` sur les seuls chemins sensibles** : bloque les deux équipes qui partagent un compte, pour la raison ci-dessus.
- **`CODEOWNERS` sans l'exiger** : GitHub demande la relecture au propriétaire, mais n'attend pas sa réponse. Quand le propriétaire est l'auteur, il ne demande rien.
- **Un second compte pour l'équipe de maintenance** : c'est ce qui lèverait l'obstacle. Il demande un compte de plus à tenir, et une décision qui n'est pas celle de la CI.
- **Étendre « Garde de maintenance » à toutes les PR** : l'équipe principale poserait elle-même l'étiquette sur ses propres PR. Un geste de plus, sans relecture de plus.
