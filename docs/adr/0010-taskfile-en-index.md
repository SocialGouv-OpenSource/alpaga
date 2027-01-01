# 0010. Un Taskfile sert d'index aux commandes du dépôt

- **Date** : 2026-12-26
- **Statut** : accepté le 2026-12-28 (relu sans objection par la principale, les onglets, les appels de groupe et la maintenance)
- **Équipe** : synthèse
- **Équipes engagées** : toutes. La principale pour la CI.
- **Tickets et PR** : #1381, #1384 ; les titres et la version sont dans [0009](0009-titres-conventionnels-et-version.md)

## Contexte

- **Ce qui marche.** La CI lance le même script qu'en local, `outils/verifier.sh`, coupé en parties. C'est ce qui tient l'accord entre la CI et les postes.
- **Ce qui manque.** Les contrôles de la TUI (format, clippy, essais), les essais de `outils/`, l'audit et la couverture ne se trouvent qu'en lisant les workflows ou la carte du code. Il n'existe pas de liste unique.
- **iterion.** Son `Taskfile.yml` liste tout, mais sa CI ne l'appelle presque jamais : elle recopie les commandes, et une vérification lui a échappé ainsi. Il a dû écrire un test pour garder l'accord entre la CI et le Taskfile.

## Décision

- Un `Taskfile.yml` à la racine sert d'index. go-task est fourni par devbox.
- Chaque tâche appelle un script qui existe : `outils/verifier.sh` et ses parties, les essais de `outils/`, la TUI, l'audit, la couverture, la version. Une tâche ne porte jamais une commande qui n'existe que dans le Taskfile.
- `task` seul liste les tâches, chacune avec sa description.
- La CI continue d'appeler `outils/verifier.sh` et les scripts. Elle n'a pas besoin de go-task.

## Conséquences

- **Ce qui devient possible.** On trouve toutes les commandes en une ligne, avec ce que fait chacune.
- **Le coût.** Une dépendance nouvelle, go-task, mais facultative : seul qui utilise devbox l'installe. Le Taskfile est un fichier de plus à tenir quand un script naît ou change de nom, comme la carte du code.
- **Ce qu'il faut surveiller.** Une commande ajoutée au Taskfile sans script derrière, que la CI ne lancerait pas : c'est la dérive d'iterion.

## Options écartées

- **Les scripts de `package.json` comme index** : ils sont sur tous les postes, et `npm run` les liste, sans dépendance nouvelle. Mais une liste npm n'affiche pas de description et n'a pas d'espaces de noms. Elle mêle aussi l'interface web et les outils Rust, iOS et de version, et lie l'index des outils du dépôt à Node.
- **Compléter seulement `outils/verifier.sh`** : utile, et à faire de toute façon pour la TUI et les essais de `outils/`. Mais ce n'est pas un index : l'audit, la couverture et la version n'y ont pas leur place.
- **Un Taskfile appelé par la CI** : go-task serait à installer sur chaque runner, et la vérification locale ne serait plus le même script que la CI.
