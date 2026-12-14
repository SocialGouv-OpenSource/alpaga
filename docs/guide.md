# Guide d’Alpaga

Alpaga est une autre façon d’utiliser Tchap. Vous y retrouvez vos salons et vos conversations, organisés comme dans Mattermost : des équipes, des canaux et des fils de discussion.

- Alpaga n’est pas une application officielle : il n’est édité ni par la DINUM ni par l’équipe Tchap.
- Vos messages restent sur les serveurs de Tchap. Tchap et Alpaga peuvent servir en même temps, sur le même compte.

Ce guide décrit la version 0.2.0, pour Mac et Windows, et la version de test pour iPhone. Les images viennent du mode démo : les noms, les canaux et les messages sont fictifs.

## Installer Alpaga

Téléchargez Alpaga sur le [site d’Alpaga](https://socialgouv-opensource.github.io/alpaga-website/). Il n’y a pas besoin de compte.

Les installateurs ne portent pas encore de signature reconnue par macOS ou Windows. Au premier lancement, le système vous demande donc une confirmation.

### Sur Mac

Alpaga demande macOS 11 ou plus, sur Apple Silicon ou Intel.

1. Téléchargez `Alpaga-macOS.dmg`, ouvrez-le et glissez Alpaga dans Applications.
2. Lancez Alpaga. macOS refuse de l’ouvrir : fermez le message, sans mettre l’app à la corbeille.
3. Ouvrez Réglages Système > Confidentialité et sécurité. En bas, sous « Sécurité », cliquez sur « Ouvrir quand même » en face d’Alpaga.
   - Ce bouton reste affiché environ une heure.
   - Avant macOS 13, il se trouve dans Préférences Système > Sécurité et confidentialité > Général.
4. Confirmez si macOS le redemande, saisissez le mot de passe de votre session Mac, puis cliquez sur OK.

Ensuite, Alpaga s’ouvre normalement.

### Sur Windows

Alpaga demande Windows 10 ou 11, en 64 bits.

1. Téléchargez `Alpaga-Windows-x64-setup.exe`. Il installe Alpaga pour vous seul, sans droits d’administrateur. Si votre navigateur dit que le fichier est peu téléchargé, choisissez de le conserver.
2. Lancez l’installateur. Windows affiche « Windows a protégé votre ordinateur ».
3. Cliquez sur « Informations complémentaires », puis sur « Exécuter quand même ».

### Sur iPhone

L’app pour iPhone est en test. Elle s’installe par TestFlight, sur invitation de l’équipe d’Alpaga.

Pour l’instant, elle ne vous prévient pas des nouveaux messages quand elle est fermée.

### Mettre à jour

Alpaga ne se met pas à jour tout seul. Téléchargez chaque nouvelle version sur le site, et refaites les étapes de l’installation.

Sur Mac, au premier lancement d’une nouvelle version, macOS demande l’accès au trousseau, où Alpaga garde votre session. Saisissez le mot de passe de votre session Mac, puis choisissez « Toujours autoriser ».

Les nouveautés de chaque version sont décrites dans les [notes de version](../CHANGELOG.md).

## Se connecter

1. Dans « Votre serveur Tchap », choisissez le serveur de votre administration, puis cliquez sur « Se connecter ».
2. La page de connexion de Tchap s’ouvre dans votre navigateur. Connectez-vous comme d’habitude. À la fin, acceptez d’ouvrir Alpaga. Alpaga ne voit jamais votre mot de passe.
3. Alpaga vous demande de vérifier cette session. Sans cette vérification, vous ne pourriez pas lire vos messages chiffrés. Vous avez trois choix :
   - **Vérifier avec un autre appareil.** Ouvrez Tchap sur votre téléphone ou sur un autre ordinateur, et acceptez la demande de vérification. Les deux appareils affichent alors une suite d’emojis : s’ils sont les mêmes, dans le même ordre, confirmez.
   - **Saisir ma clé de récupération.** Tchap vous l’a fait enregistrer quand vous avez activé la sauvegarde de vos messages. Elle commence par « Es ».
   - **Plus tard.** Vous pourrez vérifier la session ensuite, depuis le menu de votre compte : « Vérifier cette session ».

### Essayer sans compte

Sur l’écran de connexion, « Mode démo » ouvre Alpaga avec des données fictives : vous découvrez l’interface sans vous connecter. Pour en sortir, choisissez « Quitter la démo » dans le menu de votre compte.

## Se repérer

![La fenêtre d’Alpaga en mode démo : les équipes à gauche, la liste des canaux, puis la conversation du canal ouvert](../e2e/captures/bureau-chromium/canal-clair.png)

- **À gauche, les équipes.** Ce sont les espaces de Tchap. Le menu de la Suite numérique est aussi dans cette barre.
- **Puis la liste des canaux de l’équipe.** Elle est rangée en sections :
  - Invitations ;
  - Favoris ;
  - Canaux ;
  - Messages directs ;
  - vos propres sections ;
  - Basse priorité.

  Ces sections sont les mêmes que dans Tchap. Les messages directs restent visibles quelle que soit l’équipe ouverte.
- **Au centre, la conversation** du canal ouvert.
- **À droite**, quand vous en ouvrez un, le fil de discussion d’un message. Faites glisser le bord gauche de ce panneau pour l’élargir ou le rétrécir ; un double clic lui rend sa largeur de départ. Sans glisser, les boutons « Élargir le panneau » et « Rétrécir le panneau », en haut du panneau, la changent d’un clic. Au clavier, Tab atteint ce bord, et les flèches ← et → en changent la largeur. Alpaga retient la largeur choisie.

« Aller à… » ouvre un canal, une conversation ou une équipe au clavier : appuyez sur Ctrl K (⌘ K sur Mac) et tapez quelques lettres. Il cherche aussi un texte dans les messages déjà chargés sur votre appareil.

Sur Mac, la barre du haut d’Alpaga a des boutons Précédent et Suivant, pour revenir aux canaux ouverts juste avant.

## Écrire et lire des messages

- **Envoyer.** Entrée envoie le message. Maj + Entrée passe à la ligne.
- **Reprendre un message commencé.** Ce que vous tapez reste dans la zone de saisie de son canal ou de son fil, même si vous quittez Alpaga ou si le téléphone l’arrête. Il en part quand vous l’envoyez, et la déconnexion l’efface.
- **Mettre en forme.** Utilisez la barre d’outils au-dessus de la zone de saisie, ou le Markdown : `**gras**`, `_italique_`, listes, citations, code. Sur le téléphone, touchez « Aa » : la mise en forme s’ouvre sous la barre, et reste ouverte jusqu’à ce que vous la refermiez.
- **Mentionner quelqu’un.** Tapez « @ » et choisissez une personne du canal dans la liste : elle est prévenue. Les modérateurs peuvent prévenir tout le canal avec « @room ». Quand un message vous cite, il est mis en avant.
- **Réagir.**
  - Passez sur un message : sa barre d’actions propose vos trois derniers emojis (au début, 👍, ❤️ et 😂). Le bouton « Réagir » ouvre la liste de tous les emojis, comme « Ajouter une réaction », au bout des réactions du message.
  - Cliquez sur une réaction déjà présente pour vous y joindre, ou pour retirer la vôtre.
  - Sur le téléphone, faites un appui long sur le message : six réactions sont proposées, et « Plus de réactions » ouvre la liste de tous les emojis.
  - Pour savoir qui a réagi, passez sur une réaction, ou atteignez-la au clavier : dix noms au plus, puis le nombre des autres. Sur le téléphone, faites un appui long sur la réaction : la liste est complète.
- **Modifier ou supprimer un de vos messages.**
  - Passez sur le message, ouvrez « Plus d’actions » (⋯), puis choisissez « Modifier » ou « Supprimer ».
  - Pour modifier votre dernier message, appuyez sur la flèche du haut dans la zone de saisie.
  - Si le serveur refuse la modification ou la suppression, Alpaga vous le dit, et le message reste tel qu’il était.
- **Partager un message.** Le menu « Plus d’actions » propose aussi « Copier le texte » et « Copier le lien ». Le lien se colle dans un document.
- **Savoir qui a lu.** Les avatars des personnes qui ont lu un message s’affichent à droite de sa dernière ligne.
- **Garder un message de côté.** Le bouton « Enregistrer » d’un message l’ajoute à « Enregistrés », en haut de la liste des canaux. Vous les retrouvez sur tous vos appareils connectés à votre compte, le bureau comme le téléphone, et vous seul les voyez. Un message en cours d’envoi s’enregistre une fois parti.

Un canal qui a des messages non lus s’affiche en gras, avec leur nombre dans une pastille grise ; les canaux déjà lus passent en gris. Une pastille rouge signale les messages qui vous mentionnent.

**Pas encore possible :** envoyer un fichier ou une image, ou ouvrir une pièce jointe reçue.

## Fils de discussion

![La vue « Fils de discussion » en mode démo : vos fils, ceux qui ont de nouvelles réponses en tête](../e2e/captures/bureau-chromium/fils-clair.png)

- **Répondre dans un fil.** Passez sur un message et cliquez sur « Répondre dans le fil » : le fil s’ouvre à droite, sans quitter le canal.
- **Nouvelles réponses.** Quand un fil reçoit une réponse, son canal passe en gras, et le message qui ouvre le fil affiche « Nouvelles réponses ».
  - Ouvrir le fil le marque comme lu, dans Tchap aussi.
  - Ouvrir le canal ne marque comme lue que la conversation principale.
- **« Fils de discussion »**, en haut de la liste des canaux, rassemble vos fils :
  - « Mes fils » montre ceux auxquels vous avez participé, dans tous vos canaux et conversations, ceux qui ont de nouvelles réponses en tête ;
  - « Tous les fils » montre les autres aussi.

  Alpaga retient votre choix.

## Messages directs

- Pour écrire à quelqu’un, cliquez sur « Nouveau message », dans la section Messages directs, et cherchez la personne dans l’annuaire de Tchap.
- Si vous avez déjà une conversation avec elle, cette conversation s’ouvre. Sinon, elle n’est créée qu’à votre premier message.

## Canaux

- **Rejoindre un canal.** « Parcourir les canaux » liste les canaux de l’équipe que vous pouvez rejoindre.
- **Créer un canal.** Choisissez « Nouveau canal », dans la section Canaux. Vous choisissez les mêmes réglages que dans Tchap :
  - chiffré ou non ;
  - ouvert à toute l’équipe, ou sur invitation ;
  - ouvert ou non aux externes. Ce dernier choix est définitif.
- **Gérer un canal.** Le menu du canal permet, selon vos droits :
  - d’inviter des personnes, par l’annuaire ou par adresse e-mail ;
  - de voir les membres, de changer leur rôle ou de les retirer ;
  - de modifier le nom et la description ;
  - de copier le lien du canal.
- **Ranger un canal.** Vous pouvez le mettre en favori, en basse priorité, ou dans une de vos sections.
- **Liens Tchap.** Un lien vers un canal ou vers une personne s’ouvre directement dans Alpaga.

## Notifications

Ouvrez le menu de votre compte, puis « Notifications ». Ces réglages valent pour cet ordinateur :
- « Me prévenir des messages qui me concernent » ;
- « Jouer un son » ;
- « Montrer le texte des messages ». Sans lui, la notification ne dit que qui écrit et où, pas ce qui est écrit.

Les messages qui vous concernent suivent les règles de votre compte Tchap : messages privés, mentions, mots-clés, invitations.

**Canal par canal**, ouvrez le menu du canal (son nom, en haut) et choisissez « Par défaut », « Tous les messages », « Mentions et mots-clés » ou « Aucune ». Sur iPhone, appuyez longuement sur le canal dans la liste, puis touchez « Notifications ». Ce choix vaut aussi dans Tchap web et sur votre téléphone. Un canal sans notification n’a plus de pastille, et une cloche barrée le signale dans la liste.

**Sur Mac**, macOS vous demande une fois d’autoriser les notifications d’Alpaga. Un clic sur une notification ouvre le canal.

**Quand vous fermez la fenêtre**, Alpaga reste ouvert pour vous prévenir :
- une pastille s’affiche sur son icône ;
- son icône reste dans la barre des menus (Mac) ou près de l’horloge (Windows).

**Sur iPhone**, Alpaga ne vous prévient pas encore quand l’app est fermée.

## Apparence et confort

- **Thème.** Dans le menu de votre compte, « Apparence » propose le thème Système (celui de votre ordinateur), Clair ou Sombre.
- **Taille du texte.** Ctrl + et Ctrl − agrandissent ou réduisent l’interface, et Ctrl 0 la remet à sa taille. Sur Mac, ce sont ⌘ +, ⌘ − et ⌘ 0.
- **Petite fenêtre.** Dans une fenêtre étroite ou très agrandie, la liste des canaux se range dans un tiroir. Ouvrez-la avec le bouton ☰ en haut à gauche. Refermez-la avec Échap, ou d’un clic à côté.
- **Clavier et lecteurs d’écran.** À la première pression sur Tab, des liens mènent directement à la zone de saisie ou à la liste des canaux. Les menus se parcourent avec les flèches, et Échap les referme. Sur ordinateur, depuis la zone de saisie, Maj + Tab va au dernier message. ↑ et ↓ passent d’un message à l’autre, Tab entre dans ses actions, et Échap revient à la zone de saisie.

## Votre compte

Le menu de votre compte, en bas de la barre des équipes, ouvre :
- **Mon compte**, pour :
  - changer votre photo, recadrée avant l’envoi ;
  - choisir d’être ou non sur liste rouge dans l’annuaire ;
  - ouvrir votre page de compte Tchap (mot de passe, appareils connectés) ;
  - copier une signature mail « Me contacter sur Tchap » ;
- **Notifications** et **Apparence**, décrits plus haut ;
- **À propos d’Alpaga**, qui donne la version installée et l’adresse du site ;
- **Se déconnecter.** Alpaga efface alors de cet appareil votre session et la copie de vos conversations. Vos messages enregistrés restent dans votre compte : vous les retrouvez à la connexion suivante.

## La Suite numérique

Le bouton de la Suite numérique, dans la barre des équipes, mène aux outils de l’État dans votre navigateur : Visio, Docs, Grist, Fichiers, France Transfert.

Dans un canal :
- **Visio.** Associez une salle de visio au canal. Ensuite, « Rejoindre la visio », dans l’en-tête du canal, l’ouvre en un clic, pour tous ses membres.
- **Signets.** Épinglez des liens utiles en haut du canal, comme dans Tchap : tous ses membres les voient.

## Sur iPhone

![La liste des canaux sur iPhone, en mode démo](../e2e/captures/iphone-webkit/canaux-clair.png)

L’app pour iPhone reprend les mêmes canaux, fils et messages directs, dans une interface faite pour le téléphone. Elle est en test, et ne vous prévient pas encore quand elle est fermée.

Pour changer d’équipe, touchez l’image de l’équipe, à gauche du titre, ou faites glisser la liste des canaux vers la droite. Une pastille sur cette image signale des messages non lus dans une autre équipe.

Quand le texte d’un lien ne montre pas le site où il mène, par exemple « Plan de migration », Alpaga vous montre ce site et l’adresse complète avant de l’ouvrir. Un appui long sur un lien montre son adresse sans l’ouvrir, et permet de la copier.

## Vos données

Ce qu’Alpaga garde sur votre appareil, et ce qu’il envoie aux serveurs de Tchap, est décrit dans [Données personnelles](donnees-personnelles.md).

## Signaler un problème

Décrivez le problème dans un ticket, sur le [dépôt d’Alpaga](https://github.com/SocialGouv-OpenSource/alpaga/issues). Ce dépôt est public : n’y mettez ni nom de collègue, ni nom de salon, ni capture de vrais messages.
