# Notes de version

Ce qui change pour vous, agents, à chaque version d’Alpaga. Les versions se téléchargent sur le [site d’Alpaga](https://gary-van-woerkens.github.io/alpaga-website/).

<!--
Pour les contributeurs : aucune PR ne modifie ce fichier. Une PR qui change ce
que voient les agents le décrit pour eux, en une phrase simple et au
vouvoiement, dans sa description. RELEASE reprend cette phrase dans le commit
de fusion (ligne « Pour les agents : … »), puis, à chaque version, rassemble
ces lignes ici, sous le numéro et la date de la version. Ce texte sert aussi
de description à la version publiée.
-->

## À venir

- **Nouvelle apparence.** Thème clair en blanc et gris, avec un accent violet. La mascotte d’Alpaga apparaît sur la page de connexion, dans les listes vides et dans « À propos d’Alpaga » (menu du compte), qui donne la version et le site. Nouvelle icône : l’alpaga sur fond violet, aussi dans la barre des menus (Mac) et près de l’horloge (Windows).
- **Barre du haut sur Mac.** Boutons Précédent et Suivant entre les canaux ouverts, et « Aller à… » au centre (⌘ K), qui trouve aussi les équipes et peut chercher un texte dans les messages.
- **Mentions.** « @room » s’affiche en pastille ambre. Votre nom cité dans un message, même sans lien (« @Prénom », « @Prénom Nom » ou « Prénom Nom »), est mis en avant, comme dans Mattermost.
- **Boutons.** Envoyer, la visio de l’en-tête et les boutons des cartes de lien n’affichent plus qu’une icône, avec une infobulle ; « Inviter des personnes » devient « Inviter ».
- **Mes fils.** La vue « Fils de discussion » montre d’abord les fils auxquels vous avez participé, dans tous vos canaux et conversations, et non plus seulement ceux des canaux ouverts sur cet appareil. Les fils qui ont de nouvelles réponses passent en tête. « Tous les fils » reste proposé, et Alpaga retient votre choix.

## 0.1.1 — 13 décembre 2026

Première version publiée, pour Mac et Windows. Elle contient tout ce que décrit la 0.1.0, plus :

- **Notifications sur Mac.** Les bannières s’affichent enfin sur Mac : en 0.1.0, aucune n’apparaissait. macOS vous demande une fois d’autoriser les notifications d’Alpaga. Un clic sur une bannière ouvre le canal.
- **Réponses de fil non lues.** Une nouvelle réponse dans un fil met le canal en gras, comme dans Tchap, et le message qui ouvre le fil affiche « Nouvelles réponses ». Ouvrir le fil le marque comme lu, dans Tchap aussi ; ouvrir le canal ne marque comme lue que la conversation principale.

## 0.1.0 — 13 décembre 2026 (non publiée)

Première version de test, pour Mac et Windows. Sa publication a échoué : tout ce qu’elle contient est arrivé avec la 0.1.1.

- **L’organisation de Mattermost.** Les espaces Tchap deviennent des équipes et leurs salons des canaux ; les fils de discussion s’ouvrent dans un panneau à droite. Les messages directs restent visibles depuis toutes les équipes. « Aller à… » (Ctrl K, ou ⌘ K sur Mac) ouvre un canal ou une conversation au clavier.
- **Connexion.** Vous vous connectez sur la page de Tchap, dans votre navigateur : Alpaga ne voit jamais votre mot de passe. La session est gardée dans le trousseau (Mac) ou le gestionnaire d’identifiants (Windows). Vous la vérifiez depuis un autre appareil, en comparant des emojis, ou avec votre clé de récupération.
- **Messages.** Mise en forme en Markdown, avec une barre d’outils et des raccourcis ; réactions ; « Lu par … » ; non-lus et mentions ; recherche dans les messages déjà chargés sur l’appareil.
- **Canaux.** Création avec les réglages de Tchap : chiffré, ouvert à l’équipe ou sur invitation, ouvert ou non aux externes (ce dernier choix est définitif). Parcourir les canaux d’une équipe et les rejoindre. Membres, invitations (par l’annuaire Tchap ou par adresse e-mail), rôles et retraits ; nom et description d’un canal ou d’une équipe.
- **Nouveau message.** Cherchez une personne dans l’annuaire Tchap : la conversation à deux qui existe déjà s’ouvre, sinon elle n’est créée qu’à votre premier message.
- **Barre latérale.** Favoris, basse priorité et sections personnelles, les mêmes que dans Tchap web.
- **Notifications.** Selon les règles de notification de votre compte Tchap (messages privés, mentions, mots-clés, invitations), avec un son et un aperçu du message réglables. Fenêtre fermée, Alpaga reste ouvert : pastille sur l’icône, et icône dans la barre des menus (Mac) ou près de l’horloge (Windows).
- **Mon compte.** Photo de profil recadrée avant l’envoi, liste rouge de l’annuaire, accès à la page de compte Tchap (mot de passe, appareils connectés) et signature mail à copier.
- **Apparence.** Thème clair, sombre ou celui du système.
- **La Suite numérique.** Une carte avec son bouton sous les liens Visio, Docs, Grist, Fichiers et France Transfert ; visio du canal et signets, épinglés comme dans Tchap web ; menu des services dans la barre des équipes.
- **Liens Tchap.** Un lien vers un canal ou une personne s’ouvre dans Alpaga. « Copier le lien du canal » est dans le menu du canal.
- **Mode démo.** Depuis l’écran de connexion : l’interface avec des données fictives, sans compte.

Pas encore : pièces jointes et images, mentions avec autocomplétion, recherche dans tous les messages. Les messages enregistrés restent sur l’appareil, sans synchronisation.
