# 0011. Seule la publication automatique pose une étiquette de version

- **Date** : 2026-12-26
- **Statut** : proposé
- **Équipe** : DEVOPS
- **Équipes engagées** : toutes
- **Tickets et PR** : #1329, #1365

## Contexte

Les clés de signature (mise à jour automatique, certificat Apple, magasin de clés Android) sont dans l'environnement GitHub `versions`. GitHub l'ouvre à tout lancement dont la référence est une étiquette `v*` : il compare un nom, pas l'origine du commit. La garde du Mac de l'utilisateur admet ces étiquettes de la même façon.

Aucune règle du dépôt ne porte sur les étiquettes. Rien ne lie donc une étiquette `v*` à `main` : le droit d'écriture suffit à en poser une, et le workflow lancé est celui du commit étiqueté.

`version.yml` pose l'étiquette avec le jeton du workflow, que tout workflow de toute branche a aussi. Le détail est dans #1365.

## Décision

1. Une règle du dépôt réserve la création d'une étiquette `v*` à une identité : une application GitHub privée de l'organisation, qui n'a que le droit d'écrire le contenu de ce dépôt.
2. Déplacer ou supprimer une étiquette `v*` est interdit à tous, sans contournement.
3. Les deux règles couvrent aussi un nom qui contient `/` après `v` : dans une règle, `*` ne traverse pas `/`.
4. L'application n'a aucune clé privée conservée. Elle ne donne son jeton qu'à `version.yml`, sur `main`, à l'événement `push` (fédération d'identité de GitHub).
5. `version.yml` pose l'étiquette avec ce jeton. Le reste ne change pas : une version sort seule, à la fusion de sa PR.

Une étiquette `v*` ne peut alors être créée que par l'application, et l'application n'agit que pour `version.yml`, tel qu'il est dans `main`.

## Conséquences

- Une étiquette `v*` posée à la main, ou par un workflow d'une branche, est refusée, même pour un essai. En retirer une demande à un administrateur de suspendre la règle.
- `build.yml` perd `tags: ["v*"]` dans `on.push` : une étiquette posée par l'application le lancerait par `push`, en plus du lancement de `version.yml`, soit deux builds. Une fois les règles actives, le job de `version.yml` passe de `contents: write` à `contents: read`. Ces changements ont leur PR.
- La garde du Mac (`outils/mac-local.sh`) est un `case` de bash, où `*` traverse `/`. Elle doit refuser une étiquette qui contient `/` après `v`.
- La règle arrête l'erreur et tout ce qui n'est pas administrateur. Un administrateur du dépôt peut la défaire, et l'équipe travaille sous un compte administrateur.
- La fusion dans `main` n'exige aucune relecture humaine, `version.yml` compris : c'est le point 4 de #1329, qui reste à décider.
- La fédération d'identité est en préversion publique. Le repli : la clé de l'application, dans un environnement ouvert à `main` seul.
- Cet ADR ne pose rien. Un propriétaire de l'organisation crée l'application et sa politique, puis les deux règles, dans l'ordre de #1365.

## Options écartées

- **Le jeton du workflow en contournement** : la documentation de GitHub ne le prévoit pas, et ce jeton est celui de tous les workflows de toutes les branches.
- **Des relecteurs exigés sur `versions`** : la seule voie qui garde les clés elles-mêmes, mais au moins deux accords humains par version, qui sort seule aujourd'hui (#592, #751), et rien pour le Mac. Elle peut s'ajouter à la règle.
- **Une garde dans `build.yml`** : le fichier vient du commit étiqueté ; qui pose l'étiquette retire la garde.
- **Ouvrir `versions` à `main` plutôt qu'aux étiquettes** : aussi sûr, sans identité nouvelle, mais `build.yml` est à réécrire et les étiquettes resteraient libres.
- **Une clé de déploiement, ou la clé de l'application en secret** : un secret de plus, sans date de fin.
- **Le reste** : la protection d'étiquettes d'origine, retirée en 2024 ; une règle d'organisation, réservée aux offres payantes ; les versions immuables, qui empêchent le retrait d'une version (#1140) ; les politiques des Actions, sans filtre par référence.
