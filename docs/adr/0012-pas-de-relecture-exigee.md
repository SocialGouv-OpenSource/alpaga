# 0012. Pas de relecture exigée par GitHub pour l'instant

- **Date** : 2026-12-27
- **Statut** : proposé
- **Équipe** : DEVOPS
- **Équipes engagées** : toutes
- **Tickets et PR** : #1329 (point 4), #820, #1478

## Contexte

Un fichier `CODEOWNERS` dit à qui appartient un chemin. Avec la règle qui va avec, GitHub refuse une PR sur ce chemin tant qu'un de ses propriétaires ne l'a pas approuvée. L'auteur d'une PR ne peut pas l'approuver lui-même.

Les équipes ne se confondent pas avec les comptes GitHub. L'équipe principale et les onglets ouvrent leurs PR sous un même compte, la maintenance et la synthèse sous un autre. Une relecture croisée est donc possible, mais seulement d'un compte à l'autre.

Du 20 au 26 décembre 2026, 137 PR fusionnées touchaient `.github/` ou un fichier suivi en entier par `outils/chemins-sensibles.txt`. 126 venaient du compte de l'équipe principale, soit 18 par jour. Pour la seule liste courte (signature, versions, mise à jour automatique), 79 PR en deux semaines, du 13 au 26 décembre, sans compter les PR de version : 5,6 par jour, dont 2 PR en tout d'un autre compte. Du 24 au 26, elles n'étaient plus que deux par jour. Les chemins comptés sont dans #1478.

Ce qui existe déjà :

- « npm run verifier » et « Garde de maintenance » sont exigées pour entrer dans `main`, par la file de fusion.
- La garde arrête une PR de maintenance qui touche un chemin sensible, `.github/` ou un numéro de version, jusqu'à l'étiquette `relu-coeur`, posée par l'équipe principale.
- La PR de version dit quels chemins sensibles ont changé depuis la version précédente (#820).

## Décision

Le dépôt n'a pas de fichier `CODEOWNERS`, et aucune approbation n'est exigée pour fusionner.

La raison est le coût, pas une impossibilité : à ce rythme, une équipe d'un autre compte aurait 18 PR par jour à relire, et chacune attendrait sa réponse, une correction urgente comprise. Une approbation donnée à la chaîne pour débloquer la file ne serait pas une relecture.

La décision se revoit le 10 janvier 2027, pour la liste courte. Si elle est descendue à deux PR par jour au plus, et si une équipe d'un autre compte s'engage à relire dans la journée, l'approbation y devient exigée, par un nouvel ADR. D'ici là, un auteur peut demander une relecture par commentaire, sans que la PR attende.

## Conséquences

**La limite, dite clairement : une PR peut entrer dans `main` sans qu'aucune personne ne l'ait relue**, y compris sur la connexion, le chiffrement, les pipelines ou la mise à jour automatique. Les vérifications automatiques, elles, restent exigées.

- « Garde de maintenance » ne vaut que pour les PR de maintenance. Elle arrête une erreur, pas une intention : l'étiquette se pose avec le droit d'écriture.
- Demander une relecture sur un changement sensible reste l'affaire de l'auteur.
- La liste des chemins sensibles dans la PR de version est le dernier moment où ces changements se voient avant de partir chez les agents. Il faut la lire.
- Une PR ne reste pas bloquée faute d'un relecteur disponible.

## Options écartées

- **`CODEOWNERS` sur tous les chemins sensibles** : possible, avec un propriétaire dans chaque compte. Écartée pour l'attente à chaque PR, chiffrée ci-dessus.
- **`CODEOWNERS` sur la liste courte** : la voie la plus raisonnable si l'on veut une relecture. Écartée pour l'instant : cinq à six PR par jour. Sans `build.yml`, le compte tombe à deux par jour, mais c'est ce fichier qui signe et publie.
- **`CODEOWNERS` sans l'exiger** : GitHub demande la relecture au propriétaire, mais n'attend pas sa réponse. Quand le propriétaire est l'auteur, il ne demande rien.
- **Un compte par équipe** : dirait mieux qui a écrit et qui a relu, mais ne réduit pas l'attente.
- **Étendre « Garde de maintenance » à toutes les PR** : l'équipe principale poserait elle-même l'étiquette sur ses propres PR. Un geste de plus, sans relecture de plus.
