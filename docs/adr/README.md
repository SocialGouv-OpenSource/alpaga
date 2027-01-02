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

**Qui accepte.** Un ADR est accepté quand les équipes qu'il engage, nommées dans son en-tête, l'ont relu dans la PR sans objection. Une équipe qui n'a pas répondu après un jour ouvré ne bloque pas la fusion : l'auteur le note dans la PR. Elle peut toujours demander qu'un nouvel ADR remplace la décision.

**Le numéro.** Deux équipes qui écrivent en même temps peuvent prendre le même. La PR qui trouve son numéro pris dans `main` le change avant sa fusion. `npm run verifier` refuse deux décisions au même numéro, ou une décision absente de la liste ci-dessous, et dit laquelle (#1321).

Une décision acceptée ne se réécrit pas. Si elle change, un nouvel ADR la remplace, et l'ancien le dit dans son statut. Seules les corrections de forme se font sur place.

Une décision prise avant ce dossier se consigne après coup, avec sa vraie date.

Le dépôt est public : ni nom de personne, ni adresse de serveur, ni secret, ni service interne qui n'est pas public, comme partout ailleurs.

## La liste

| N° | Décision | Statut | Équipe |
|---|---|---|---|
| [0001](0001-consigner-les-decisions.md) | Consigner les décisions d'architecture dans le dépôt | accepté | toutes |
| [0002](0002-integrations-eteintes-par-defaut.md) | Une intégration en onglet reste éteinte tant que le poste ne l'allume pas | accepté | onglets |
| [0003](0003-iterion-dans-le-bac-du-systeme.md) | iterion tourne dans le bac de processus du système | accepté | synthèse |
| [0004](0004-parite-par-contrat.md) | La parité entre le cloud et le poste tient par contrat | accepté | synthèse |
| [0006](0006-page-d-appel-sans-agpl.md) | La page d'appel est écrite par nous, sans code sous AGPL | accepté | appels |
| [0007](0007-donnees-lues-par-le-moteur.md) | Les données d'un service sont lues par le moteur, pas par la page | accepté | onglets |
| [0008](0008-voix-derriere-une-fonction-eteinte.md) | La voix du PARC tourne sur le poste, derrière une fonction Cargo éteinte | accepté | onglets |
| [0009](0009-titres-conventionnels-et-version.md) | Les titres suivent Conventional Commits, et RELEASE choisit la version avec leur décompte | accepté | toutes |
| [0010](0010-taskfile-en-index.md) | Un Taskfile sert d'index aux commandes du dépôt | accepté | toutes |
| [0011](0011-etiquettes-de-version.md) | Seule la publication automatique pose une étiquette de version | accepté | toutes |
| [0012](0012-pas-de-relecture-exigee.md) | Pas de relecture exigée par GitHub pour l'instant | proposé | toutes |
