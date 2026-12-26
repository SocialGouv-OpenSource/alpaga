# 0007. Les données d'un service sont lues par le moteur, pas par la page

- **Date** : 2026-12-24, consignée le 2026-12-26
- **Statut** : accepté
- **Équipe** : onglets
- **Équipes engagées** : onglets, chat
- **Tickets et PR** : #1246, #1247, #1249, #1262, #1274, #1276, #1283, #1318

## Contexte

Une page d'onglet n'a pas de réseau, sauf si sa déclaration en demande ([0002](0002-integrations-eteintes-par-defaut.md)). Le PARC doit pourtant montrer des produits tenus à jour dans un service, qui ne répond qu'avec une clé.

Cette clé ouvre parfois tout un compte. Une page qui l'aurait pourrait l'envoyer ailleurs, la garder, ou la montrer.

## Décision

Le moteur lit le service, et la page ne reçoit que ce que l'intégration a choisi de montrer. Elle ne connaît ni l'adresse, ni la clé, ni la réponse brute. Elle ne peut dire qu'un mot : « relis ».

Le travail est partagé dans `src-tauri/src/coque/source.rs` :

- **l'intégration** donne l'adresse à lire, d'après un fichier du poste, et traduit la réponse. Elle ne voit pas la clé ;
- **la coque** garde la clé, fait la demande et borne la réponse : un seul `GET` à la fois, en https, sans suivre de renvoi, et seulement si la page est ouverte.

La clé se saisit dans les réglages. Elle est au trousseau du système, liée au serveur affiché à la saisie, et n'est envoyée qu'à lui.

Elle est au compte du chat qui l'a saisie : se déconnecter l'efface, avec les données gardées. Un poste peut demander à la garder lui-même, pour un écran partagé où aucun compte n'est ouvert. Elle s'efface alors dès qu'un compte s'ouvre.

## Conséquences

- Une page peut montrer un service sans réseau, et une erreur dans la page ne livre pas la clé.
- Chaque service demande du code dans le moteur, donc une version d'Alpaga. Une page ne s'ajoute pas une source seule.
- La page lit, elle n'écrit pas. Modifier un service depuis un onglet serait une autre décision.
- Les dernières données lues restent en clair dans le dossier de l'app. Qui lit ce dossier les lit.
- Le trousseau ne garde pas d'un programme lancé dans la même session de l'ordinateur.
- Une clé gardée par le poste n'est plus protégée par un compte. Elle doit être en lecture seule, et réservée à ce poste.
- La demande passe par le proxy du système, avec les limites du chat sous Windows : ni proxy réglé par protocole, ni script de configuration automatique.
- Les règles et les limites en détail sont dans `docs/securite.md`, « Clé d'un service lu par un onglet ».

## Options écartées

- **Donner à la page le réseau et la clé** : la clé vivrait dans la page. Une page qui a un serveur garde aussi WebRTC, qui peut joindre n'importe quelle adresse.
- **Livrer les données avec l'app** : elles vieillissent à chaque version, et le dépôt est public. Un fichier posé sur le poste (`parc.json`) reste possible, sans clé ni réseau, mais il se met à jour à la main.
