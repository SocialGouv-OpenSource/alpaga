# 0011. Seule la publication automatique pose une étiquette de version

- **Date** : 2026-12-26
- **Statut** : accepté le 2026-12-27 (relu sans objection par les cinq équipes : principale, Synthèse, onglets, appels de groupe, maintenance) ; mise en place en attente d'un propriétaire de l'organisation
- **Équipe** : DEVOPS
- **Équipes engagées** : toutes
- **Tickets et PR** : #1329, #1365, #1406, #867

## Contexte

Les clés de signature sont dans l'environnement GitHub `versions`, ouvert à tout lancement dont la référence est une étiquette `v*` : GitHub compare un nom, pas l'origine du commit. La garde du Mac de l'utilisateur fait de même.

Aucune règle du dépôt ne porte sur les étiquettes. Le droit d'écriture suffit à en poser une, et le workflow lancé est celui du commit étiqueté. `version.yml` pose la sienne avec le jeton du workflow, que tout workflow de toute branche a aussi (#1365).

## Décision

1. Une règle du dépôt réserve la création d'une étiquette `v*` à une application GitHub privée de l'organisation, qui n'a que le droit d'écrire le contenu de ce dépôt.
2. Une seconde règle interdit à tous de déplacer ou de supprimer une étiquette `v*`. Les deux couvrent aussi un nom qui contient `/` après `v`.
3. L'application n'a aucune clé privée conservée. Elle ne donne son jeton qu'à `version.yml`, sur `main`, à l'événement `push` (fédération d'identité de GitHub).
4. `version.yml` pose l'étiquette avec ce jeton. Une version sort toujours seule, à la fusion de sa PR.

Une étiquette `v*` ne peut alors être créée que par l'application, qui n'agit que pour `version.yml`, tel qu'il est dans `main`.

**Rien n'est en place, et cet ADR ne change rien.** Tant qu'un propriétaire de l'organisation n'a pas créé l'application, sa politique et les deux règles, une étiquette `v*` se pose comme avant. La marche à suivre est dans #1365 ; les règles ne s'activent qu'après une version sortie avec l'application.

## Conséquences

- Une étiquette `v*` posée à la main, ou par un workflow d'une branche, est refusée, même pour un essai.
- `build.yml` perd `tags: ["v*"]` dans `on.push` : sinon l'étiquette de l'application le lancerait une seconde fois. Une fois les règles actives, le job de `version.yml` passe à `contents: read`.
- La garde du Mac (`outils/mac-local.sh`) doit refuser une étiquette qui contient `/` après `v` : son `case` de bash laisse `*` traverser `/`, une règle non.
- Secours, si l'application ne donne pas son jeton : un administrateur suspend la règle de création, pose l'étiquette sur le commit de fusion de la PR de version, lance `build.yml` sur elle (`plateforme=toutes`), puis réactive la règle. Entre-temps, la création est ouverte à qui a le droit d'écriture. Retirer une étiquette posée par erreur demande de suspendre la seconde règle.
- La règle arrête l'erreur et tout ce qui n'est pas administrateur : un administrateur peut la défaire, et l'équipe travaille sous un compte administrateur. La fusion dans `main` n'exige aucune relecture humaine (point 4 de #1329).
- La fédération d'identité est en préversion publique. Repli : la clé de l'application, dans un environnement ouvert à `main` seul.

## Options écartées

Comparées dans #1365 :

- **Le jeton du workflow en contournement** : c'est celui de tous les workflows de toutes les branches.
- **Des relecteurs exigés sur `versions`** : seule voie qui garde les clés elles-mêmes, mais au moins deux accords humains par version, et rien pour le Mac. Elle peut s'ajouter.
- **Une garde dans `build.yml`** : qui pose l'étiquette retire la garde, le fichier venant du commit étiqueté.
- **Ouvrir `versions` à `main`** : `build.yml` est à réécrire, et les étiquettes resteraient libres.
- **Publier sans PR de version (#867)** : `publier.yml` poserait l'étiquette à la demande, sur un commit hors de toute branche ; l'application n'agit que pour `version.yml`, à l'événement `push`.
- **Clé de déploiement, règle d'organisation, versions immuables, politiques des Actions** : voir #1365.
