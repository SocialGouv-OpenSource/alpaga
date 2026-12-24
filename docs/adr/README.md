# Décisions d'architecture (ADR)

Un ADR est le compte rendu d'une décision d'architecture : ce qui a été décidé, pourquoi, et ce que cela entraîne. Il sert à l'équipe qui arrive après : elle y trouve le choix et sa raison sans relire les tickets et les PR.

Le ticket garde le travail à faire. L'ADR garde la décision. Chacun cite l'autre.

## Quand en écrire un

Quand un choix engage plusieurs équipes, ou coûterait cher à défaire :

- une dépendance lourde, ou sa licence ;
- un format de données, ou un fichier de réglages ;
- la frontière entre deux zones du code ;
- une règle de sécurité ou de confidentialité ;
- une règle de fonctionnement entre équipes.

Un choix qui se défait en une PR n'a pas besoin d'ADR : le ticket suffit.

## Comment

1. Copier `0000-modele.md` sous le numéro suivant : `NNNN-titre-court.md`.
2. Le remplir. Une page au plus : le détail reste dans les tickets et les PR cités.
3. Ouvrir une PR, avec le statut « proposé ». Sa relecture est le moment où les autres équipes donnent leur avis.
4. Avant la fusion, passer le statut à « accepté » et ajouter la ligne à la liste ci-dessous.

Une décision acceptée ne se réécrit pas. Si elle change, un nouvel ADR la remplace, et l'ancien le dit dans son statut. Seules les corrections de forme se font sur place.

Une décision prise avant ce dossier se consigne après coup, avec sa vraie date.

Le dépôt est public : ni nom de personne, ni adresse de serveur, ni secret, comme partout ailleurs.

## La liste

| N° | Décision | Statut | Équipe |
|---|---|---|---|
| [0001](0001-consigner-les-decisions.md) | Consigner les décisions d'architecture dans le dépôt | proposé | toutes |
| [0002](0002-integrations-eteintes-par-defaut.md) | Une intégration en onglet reste éteinte tant que le poste ne l'allume pas | proposé | onglets |
