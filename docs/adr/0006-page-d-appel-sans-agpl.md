# 0006. La page d'appel est écrite par nous, sans code sous AGPL

- **Date** : 2026-12-24, consignée le 2026-12-25
- **Statut** : accepté
- **Équipe** : appels
- **Équipes engagées** : appels, onglets, chat
- **Tickets et PR** : #1158, #1161, #1225, #1317, #1331

## Contexte

Un appel de groupe de Tchap passe par MatrixRTC, pour les présences et les clés, et par un serveur LiveKit, pour le son et l'image. Alpaga veut le rejoindre dans un onglet (#1161). Il lui faut une page qui sache parler aux deux.

Tchap web montre l'appel avec Element Call. Ce logiciel est sous AGPL-3.0 ou sous licence commerciale ; Alpaga est sous MIT.

Deux contraintes : aucun code sous GPL ou AGPL dans l'app du téléphone, et une seule page d'appel pour toutes les plateformes.

## Décision

Alpaga a sa propre page d'appel. Elle s'écrit à partir de quatre sources seulement :

- les spécifications de MatrixRTC (les MSC) ;
- des bibliothèques sous licence permissive, comme `matrix-js-sdk`, `matrix-widget-api` et `livekit-client`, toutes trois sous Apache 2.0 ;
- les données du protocole : les événements d'appel publiés dans un salon, les échanges avec le service de jetons et le serveur LiveKit ;
- ce qu'on voit à l'écran.

Le code d'Element Call n'est ni repris, ni traduit, ni réécrit ligne à ligne. Une session qui écrit la page ne l'ouvre pas : ni son dépôt, ni son paquet npm, ni les fichiers que sert Tchap web, même minifiés. Observer les données est permis, ouvrir le code ne l'est pas.

Les branches de prototype `gary/appels-poc` et `gary/appels-poc-fenetre` lancent Element Call sans le modifier. Elles n'entrent pas dans `main` et ne servent pas de base à la page. La partie moteur (#1225) reprend de la première du code écrit pour Alpaga, sans aucun fichier d'Element Call.

Toute bibliothèque ajoutée à la page a une licence permissive, vérifiée dans la PR qui l'ajoute, en attendant un contrôle automatique (#1329). Son texte est joint à l'app.

## Conséquences

- L'app ne contient aucun code sous AGPL, et la même page peut servir partout. Elle n'a été essayée que sur Mac.
- Sa version est la nôtre : figée, relue, livrée avec l'app.
- La page est une intégration de la coque d'onglets. Elle reste éteinte tant que le poste ne l'allume pas (ADR [0002](0002-integrations-eteintes-par-defaut.md)), et déclare le micro, la caméra et les serveurs qu'elle joint. La coque ne donne aujourd'hui l'écran à aucune page (#1239) : pas de partage d'écran dans l'appel.
- Tout est à écrire : l'affichage des participants, le choix du micro et de la caméra, les erreurs, les reconnexions, l'accessibilité.
- La page doit rester compatible avec celle de Tchap web. Les formats de MatrixRTC bougent encore, dont les clés et les présences. Un vrai appel avec Tchap web est donc à refaire à chaque mise à jour de ces bibliothèques, ou quand Tchap change de version.
- Le chiffrement du son et de l'image tient à la jonction entre `matrix-js-sdk` et `livekit-client`, que nous écrivons. Elle demande une relecture de sécurité avant d'être ouverte aux agents.
- La décision tient à un essai réussi le 2026-12-28 (#1161), sur Mac, avec une app jetable : un appel chiffré à trois avec Tchap web, sans sortie de l'appel. Le même jour, dans un appel à deux, l'app est revenue seule après une coupure du réseau d'environ vingt secondes.

## Options écartées

- **Embarquer Element Call dans l'app** : le plus rapide, avec un prototype qui marche, mais du code sous AGPL dans l'app, y compris celle du téléphone.
- **Ouvrir la page que sert Tchap web** : rien à distribuer, mais un code qui change sans prévenir, avec accès au micro et à la caméra, que la coque ne peut pas limiter à ses serveurs. Il faudrait aussi l'accord de l'équipe Tchap.
- **Repartir de la dernière version d'Element Call sous Apache 2.0** (0.6.4, septembre 2024) : plus de deux ans de retard sur les formats actuels.
