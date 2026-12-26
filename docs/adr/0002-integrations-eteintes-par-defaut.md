# 0002. Une intégration en onglet reste éteinte tant que le poste ne l'allume pas

- **Date** : 2026-12-23, consignée le 2026-12-24
- **Statut** : accepté
- **Équipe** : onglets
- **Équipes engagées** : onglets, chat
- **Tickets et PR** : #1163, #1164, #1165

## Contexte

Alpaga peut montrer une autre page à côté du chat, dans un onglet de sa fenêtre : c'est la coque d'onglets. Le PARC est la première intégration. L'appel de groupe d'un canal est en préparation (#1158).

Le code entre dans `main` par petites PR, donc dans les versions publiées, avant qu'une intégration soit prête pour les agents. Une page intégrée est aussi du code moins éprouvé que le chat, dans la même fenêtre que des messages chiffrés.

## Décision

Toute intégration du registre (`src-tauri/src/coque/registre.rs`) est réservée. Sans sa clé dans `integrations.json`, dans le dossier de réglages du poste, il n'y a ni case dans les réglages, ni onglet.

Une intégration n'a droit qu'à ce qu'elle déclare : son origine, ses fichiers, son réseau, ses permissions, ses messages. Une déclaration vide n'a droit à rien. Tout le reste est refusé : micro, caméra, navigation ailleurs, nouvelle fenêtre, téléchargement, fichier hors de son dossier, commande du moteur.

La page d'un onglet a sa propre origine et son propre stockage.

## Conséquences

- Une intégration se fusionne tôt, sans rien montrer aux agents.
- Les versions publiées contiennent du code éteint. Il se relit et s'essaie comme du code livré : un essai prouve que la barre d'onglets n'est pas montée quand aucune intégration n'est allumée.
- Allumer une intégration est un geste sur le poste, fait par quelqu'un qui a la main sur son dossier de réglages. Il n'y a ni allumage par erreur, ni allumage à distance.
- Ouvrir une intégration à tous les agents est une autre décision, qui demandera son ADR.
- La coque n'existe que sur Mac et sous Windows. Ailleurs, le code compile et n'ouvre rien.

## Options écartées

Ajoutées le 2026-12-26 (#1318).

- **Une case éteinte, visible de tous dans les réglages** : la première forme du réglage. N'importe quel agent aurait pu allumer une page pas encore prête, ou qui ne le concerne pas.
- **Garder la coque hors de `main` jusqu'à la première intégration** : elle touche des fichiers que le chat change souvent. La branche s'en éloignait chaque jour, et sa relecture grossissait d'autant.
- **La page dans un cadre (`iframe`) de celle du chat** : le même processus que les messages, et une politique de contenu du chat à ouvrir aux serveurs de l'intégration. Le filtre du micro ne distinguerait plus la page du chat.
- **Une seconde fenêtre, collée à celle du chat** : l'ordre des fenêtres, le plein écran et le lecteur d'écran s'y comportent mal.
- **Les vues enfants de Tauri** (`Window::add_child`) : elles demandent sa fonction `unstable`, qui change la façon dont la vue du chat est posée dans sa fenêtre, même sans onglet. La coque passe par `wry`, sans toucher à celle du chat.
