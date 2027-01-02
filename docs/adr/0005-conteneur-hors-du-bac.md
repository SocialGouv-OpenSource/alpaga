# 0005. Sur un poste qui a un moteur de conteneurs, un workflow avec outils tourne dans son conteneur

- **Date** : 2026-12-25, date de la proposition
- **Statut** : proposé
- **Équipe** : synthèse
- **Équipes engagées** : synthèse, onglets
- **Tickets et PR** : #1325, #1326

## Contexte

L'ADR 0003 met tout iterion dans le bac de processus du système, lanceur compris. L'ADR 0004 refuse sur le poste, pour l'instant, tout workflow avec outils : un tel workflow exige son image, et le bac de processus n'en fournit pas.

Un poste qui a un moteur de conteneurs (Docker ou Podman) peut fournir cette image. Mais c'est le lanceur d'iterion qui pilote le conteneur : il lui faut parler au moteur de conteneurs, ce que le bac de processus ne prévoit pas.

## Décision proposée

Sur un poste qui a un moteur de conteneurs, un workflow avec outils tourne dans son conteneur, et iterion est lancé hors du bac de processus. Sans moteur de conteneurs, le refus de l'ADR 0004 reste.

Cette décision ne s'accepte qu'avec une fonction qui en a besoin, un prototype, la mise à jour de la limite E5 dans `docs/modele-de-menaces.md` et une relecture humaine.

## Conséquences

- Les outils marchent là où le poste fournit l'image.
- Le lanceur d'iterion n'est pas confiné dans ce cas. La limite E5 rouvre, et pour des workflows qu'Alpaga n'aura pas écrits, avec les droits de l'agent, base locale et session comprises.
- Parler au moteur de conteneurs n'est pas anodin : sous Linux, l'accès au moteur Docker vaut les droits d'administrateur.
- Sur les PC des ministères sans droits d'administrateur, il n'y a pas de moteur de conteneurs : rien n'y change.

## Options écartées

Aucune encore. Le prototype doit regarder une autre voie : laisser iterion dans le bac de processus et ne lui ouvrir que le moteur de conteneurs. Il dira si c'est possible sur chaque système, et ce que cela ouvre.
