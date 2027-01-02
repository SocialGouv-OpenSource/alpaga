# Guide d’Alpaga

Alpaga est une autre façon d’utiliser Tchap. Vous y retrouvez vos salons et vos conversations, organisés comme dans Mattermost : des équipes, des canaux et des fils de discussion.

- Alpaga n’est pas une application officielle : il n’est édité ni par la DINUM ni par l’équipe Tchap.
- Vos messages restent sur les serveurs de Tchap. Tchap et Alpaga peuvent servir en même temps, sur le même compte.

Ce guide décrit la dernière version d’Alpaga, pour Mac, Windows et Linux, et les versions de test pour iPhone et Android. Les images viennent du mode démo : les noms, les canaux et les messages sont fictifs.

## Installer Alpaga

Téléchargez Alpaga sur le [site d’Alpaga](https://socialgouv-opensource.github.io/alpaga-website/). Il n’y a pas besoin de compte.

Les installateurs ne portent pas encore de signature reconnue par macOS ou Windows. Au premier lancement, le système vous demande donc une confirmation.

### Sur Mac

Alpaga demande macOS 13 ou plus, sur Apple Silicon ou Intel.

1. Téléchargez `Alpaga-macOS.dmg`, ouvrez-le et glissez Alpaga dans Applications.
2. Lancez Alpaga. macOS refuse de l’ouvrir : fermez le message, sans mettre l’app à la corbeille.
3. Ouvrez Réglages Système > Confidentialité et sécurité. En bas, sous « Sécurité », cliquez sur « Ouvrir quand même » en face d’Alpaga.
   - Ce bouton reste affiché environ une heure.
4. Confirmez si macOS le redemande, saisissez le mot de passe de votre session Mac, puis cliquez sur OK.

Ensuite, Alpaga s’ouvre normalement.

### Sur Windows

Alpaga demande Windows 10 ou 11, en 64 bits.

1. Téléchargez `Alpaga-Windows-x64-setup.exe`. Il installe Alpaga pour vous seul, sans droits d’administrateur. Si votre navigateur dit que le fichier est peu téléchargé, choisissez de le conserver.
2. Lancez l’installateur. Windows affiche « Windows a protégé votre ordinateur ».
3. Cliquez sur « Informations complémentaires », puis sur « Exécuter quand même ».

### Sur iPhone

L’app pour iPhone est en test. Elle s’installe par TestFlight, sur invitation de l’équipe d’Alpaga.

### Sur Linux

Alpaga demande un ordinateur 64 bits (x86-64), avec Ubuntu 22.04 ou une distribution aussi récente.

- Sous Debian, Ubuntu et leurs dérivées : téléchargez `Alpaga-Linux-x64.deb`, puis installez-le depuis le dossier du téléchargement avec `sudo apt install ./Alpaga-Linux-x64.deb`. Alpaga rejoint la liste de vos applications.
- Sur une autre distribution : téléchargez `Alpaga-Linux-x64.AppImage`, rendez-la exécutable (`chmod +x Alpaga-Linux-x64.AppImage`), puis lancez-la.

Votre session est gardée dans le trousseau de votre bureau (« Mots de passe et clés » sous GNOME). Sans trousseau (bureau léger, WSL), Alpaga vous le dit à l’ouverture et vous demande de vous reconnecter à chaque lancement : installez et démarrez gnome-keyring, ou KeePassXC avec son intégration Secret Service, pour qu’il garde votre session.

### Sur Android

L’app pour Android est en test. Depuis la 0.3.0, elle est jointe à chaque version, signée. Elle demande Android 8.0 ou plus, sur un téléphone 64 bits.

1. Depuis le téléphone, téléchargez `Alpaga-Android.apk` sur le site d’Alpaga ou sur la [page des versions](https://github.com/SocialGouv-OpenSource/alpaga/releases), puis ouvrez-le.
2. Android vous demande d’autoriser votre navigateur à installer des applications : ouvrez les paramètres proposés, activez l’autorisation, puis revenez.
3. Touchez « Installer ». Si Play Protect signale une application inconnue, choisissez « Plus de détails », puis « Installer quand même ».

### Mettre à jour

**Sur Mac, sous Windows et avec l’AppImage de Linux**, Alpaga cherche une nouvelle version à chaque lancement, puis toutes les 6 heures. Quand il en trouve une, un bandeau l’annonce : « Alpaga 0.5.0 est disponible. »

- **Installer et redémarrer.** Alpaga télécharge la nouvelle version, l’installe et se relance seul. Vous restez connecté, et un message commencé vous attend dans la zone de saisie.
- **Plus tard.** Le bandeau se ferme jusqu’au prochain lancement. La nouvelle version reste proposée dans « À propos d’Alpaga ».

Rien ne s’installe sans votre clic. Dans « À propos d’Alpaga », le bouton « Rechercher une mise à jour » cherche tout de suite.

Avant d’installer, le bouton « Nouveautés », dans le bandeau et dans « À propos d’Alpaga », montre ce que changent toutes les versions plus récentes que la vôtre, la dernière en tête.

**Sur un Mac dont le système est trop ancien**, une nouvelle version peut demander un macOS plus récent. Alpaga ne vous la propose alors pas. « À propos d’Alpaga » dit quel macOS il faut, et lequel vous avez. Mettez macOS à jour pour la recevoir ; en attendant, votre version continue de marcher.

**Avec le paquet `.deb` de Linux et sur Android**, Alpaga ne se met pas à jour tout seul. Téléchargez chaque nouvelle version sur le site, et refaites les étapes de l’installation. Sous Linux, « À propos d’Alpaga » vous le rappelle, avec un bouton « Télécharger la dernière version » qui ouvre le site. Sur Android, la nouvelle version s’installe par-dessus la précédente, et vous restez connecté.

**Sur iPhone**, TestFlight vous propose chaque nouvelle version.

Sur Mac, au premier lancement d’une nouvelle version, macOS demande l’accès au trousseau, où Alpaga garde votre session. Saisissez le mot de passe de votre session Mac, puis choisissez « Toujours autoriser ».

### Si Alpaga ne s’ouvre pas normalement

Si Alpaga se ferme plusieurs fois de suite à l’ouverture, il affiche un écran de secours au lieu de vos conversations. Vos messages ne sont pas perdus : ils sont toujours dans Tchap. Vous avez trois choix :

- **Mettre à jour Alpaga.** À essayer en premier. Sur Mac, sous Windows et avec l’AppImage de Linux, Alpaga installe la nouvelle version et se relance seul. Avec le paquet `.deb` et sur Android, le bouton ouvre le site d’Alpaga. Sur iPhone, ouvrez TestFlight.
- **Ouvrir quand même.** Alpaga charge vos conversations comme d’habitude.
- **Ouvrir Tchap web.** Vos conversations s’ouvrent dans votre navigateur, en attendant.

### Si une partie d’Alpaga ne s’affiche pas

Une phrase le dit à sa place : « Cette conversation ne s’affiche pas », par exemple. Cliquez sur « Réessayer ». Le reste d’Alpaga continue de fonctionner : vous pouvez ouvrir un autre canal. Si l’erreur revient, quittez Alpaga, puis rouvrez-le.

### Si le serveur Tchap est en panne

Alpaga s’ouvre quand même, avec les canaux et les messages déjà reçus sur cet appareil. Un bandeau vous dit que la connexion au serveur est perdue. Si c’est votre appareil qui n’a plus de réseau, le bandeau vous le dit aussi. Les nouveaux messages arrivent au retour du serveur, sans relancer Alpaga.

Si votre session n’est pas encore vérifiée, Alpaga attend le retour du serveur pour s’ouvrir, et vous le dit.

Les nouveautés de chaque version sont décrites dans les [notes de version](../CHANGELOG.md).

## Se connecter

1. Dans « Votre serveur Tchap », choisissez le serveur de votre administration, puis cliquez sur « Se connecter ».
2. La page de connexion de Tchap s’ouvre dans votre navigateur. Connectez-vous comme d’habitude. À la fin, acceptez d’ouvrir Alpaga. Alpaga ne voit jamais votre mot de passe. Si le navigateur ne s’ouvre pas, l’écran « Connexion en cours » d’Alpaga donne le lien : « Copier le lien », puis collez-le dans votre navigateur.
3. Alpaga vous demande de vérifier cette session. Sans cette vérification, vous ne pourriez pas lire vos messages chiffrés. Vous avez trois choix :
   - **Vérifier avec un autre appareil.** Ouvrez Tchap sur votre téléphone ou sur un autre ordinateur, et acceptez la demande de vérification. Les deux appareils affichent alors une suite d’emojis : s’ils sont les mêmes, dans le même ordre, confirmez. Rien ne s’affiche ? Laissez Tchap ouvert quelques secondes sur l’autre appareil, puis cliquez sur « Renvoyer la demande ».
   - **Saisir ma clé de récupération.** Tchap vous l’a fait enregistrer quand vous avez activé la sauvegarde de vos messages. Elle commence par « Es ». Si le serveur ne répond pas, Alpaga le dit : votre clé n’a pas été refusée, elle reste dans le champ, et il suffit de réessayer.
   - **Plus tard.** Vous pourrez vérifier la session ensuite, depuis le menu de votre compte : « Vérifier cette session ».
4. Sur ordinateur, à la première connexion, un court accueil en trois écrans vous montre où trouver vos canaux, les raccourcis utiles et les réglages de notification. Passez-le si vous voulez : il ne revient pas, et vous le retrouvez dans le menu de votre compte, sous « Découvrir Alpaga ».

### Essayer sans compte

Sur l’écran de connexion, « Mode démo » ouvre Alpaga avec des données fictives : vous découvrez l’interface sans vous connecter. Pour en sortir, choisissez « Quitter la démo » dans le menu de votre compte.

## Se repérer

![La fenêtre d’Alpaga en mode démo : les équipes à gauche, la liste des canaux, puis la conversation du canal ouvert](../e2e/captures/bureau-chromium/canal-clair.png)

- **À gauche, les équipes.** Ce sont les espaces de Tchap. Le menu de la Suite numérique est aussi dans cette barre.
- **Puis la liste des canaux de l’équipe.** Elle est rangée en sections :
  - Invitations ;
  - Non lus, mentions en premier ;
  - Favoris ;
  - Canaux, le canal Général en premier ;
  - Messages directs ;
  - vos propres sections ;
  - Basse priorité.

  Ces sections sont les mêmes que dans Tchap. Les messages directs restent visibles quelle que soit l’équipe ouverte. Pour laisser chaque canal non lu dans sa section, décochez « Regrouper les non-lus en tête », dans les Préférences. Comme dans Mattermost, un canal ne change pas de place sous vos yeux : celui que vous lisez, et celui que vous marquez lu ou non lu depuis son menu, restent où ils sont jusqu’à ce que vous ouvriez un autre canal. Le bouton « … » d’une section choisit son tri, comme dans Mattermost : par nom, ou par activité récente. Par défaut, les messages directs sont triés par activité, et les autres sections par nom. Dans les noms en plusieurs parties, comme « Projet / Équipe / Général », le canal « Général » vient en tête de son groupe, juste après le canal parent. Ce choix de tri reste sur l’appareil.
- **Au centre, la conversation** du canal ouvert.
- **À droite**, quand vous en ouvrez un, le fil de discussion d’un message. Faites glisser le bord gauche de ce panneau pour l’élargir ou le rétrécir ; un double clic lui rend sa largeur de départ. Sans glisser, les boutons « Élargir le panneau » et « Rétrécir le panneau », en haut du panneau, la changent d’un clic. Au clavier, Tab atteint ce bord, et les flèches ← et → en changent la largeur. Alpaga retient la largeur choisie.

**Aller à ou rechercher.** Appuyez sur Ctrl K (⌘ K sur Mac) et tapez quelques lettres :
- Alpaga propose les canaux, les équipes et les personnes, puis les trois messages les plus récents qui contiennent ce texte ;
- Ctrl Entrée (⌘ Entrée) ouvre tous les messages trouvés dans le panneau de recherche, avec ses filtres : Mentions de moi, Dans (un canal), De (une personne) et Date ;
- dans ce panneau, « Fichiers » cherche un fichier par un mot de son nom ou de sa légende, dans tous vos canaux, avec les mêmes filtres. Un clic mène au message qui le porte. Si trop de messages contiennent le mot cherché, Alpaga s’arrête avant la fin et le dit : ajoutez un mot, ou choisissez un canal avec « Dans » ;
- Ctrl F (⌘ F) cherche dans le canal ouvert ;
- « Mentions » ouvre le même panneau, filtré sur les messages qui vous citent.

Sur Mac et Linux, la recherche porte sur tout ce que votre appareil a reçu, et sur environ trois mois d’historique, canaux chiffrés compris. Sous Windows et au téléphone, elle ne porte pour l’instant que sur les messages chargés ou reçus depuis l’ouverture d’Alpaga. Le panneau dit ce qu’elle couvre.

Sur Mac, la barre du haut d’Alpaga a des boutons Précédent et Suivant, pour revenir aux canaux ouverts juste avant.

**Passer d’un canal à l’autre au clavier.** ⌥ ↓ et ⌥ ↑ (Alt ↓ et Alt ↑ sous Windows et Linux) ouvrent le canal suivant ou précédent de la liste. Avec Maj en plus, ils vont au prochain canal non lu, mentions comprises. Depuis la zone de saisie, ils ne marchent que si elle est vide : sinon, ⌥ ↑ y déplace le curseur.

**Revenir au canal d’avant.** ⌘ [ et ⌘ ] (Alt ← et Alt → sous Windows et Linux) rouvrent le canal ouvert juste avant, puis celui d’après, comme dans Mattermost. ⌘ . (Ctrl .) ferme le panneau de droite, ou rouvre le dernier fermé. ⌘ ⇧ L (Ctrl Maj L) ramène à la zone de saisie.

## Écrire et lire des messages

- **Envoyer.** Entrée envoie le message. Maj + Entrée passe à la ligne.
- **Répondre au dernier message.** Dans la zone de saisie vide d’un canal, Maj ↑ ouvre le fil de son dernier message, prêt pour votre réponse, comme dans Mattermost.
- **Reprendre un message commencé.** Ce que vous tapez reste dans la zone de saisie de son canal ou de son fil, même si vous quittez Alpaga ou si le téléphone l’arrête. Il en part quand vous l’envoyez, et la déconnexion l’efface. Tous vos messages commencés se listent dans « Brouillons », en haut de la liste des canaux sur ordinateur et dans l’onglet Compte sur téléphone : en toucher un ouvre son canal ou son fil, où vous le reprenez. Le premier message d’une nouvelle conversation s’y garde aussi, avec le nom de la personne, jusqu’à son envoi. Si Alpaga s’arrête pendant « Envoi en cours… », le texte vous attend au retour dans la zone de saisie : il ne part pas tout seul. S’il est déjà dans la conversation, effacez-le.
- **Envoyer plus tard.** Sur ordinateur, écrivez votre message, puis cliquez sur l’horloge, à côté d’« Envoyer » : demain à 9 h, lundi à 9 h, ou une autre heure. C’est Alpaga qui envoie le message : il doit être ouvert, et l’ordinateur allumé, à l’heure choisie. Le message part dans les deux minutes qui suivent, ou ne part pas : Alpaga vous prévient, et vous décidez. Pendant « Ne pas déranger », il vous prévient à la fin. « Programmés », dans la liste de gauche, montre les messages en attente, à envoyer tout de suite, à modifier ou à supprimer. Ils sont gardés chiffrés sur cet ordinateur seulement, et s’effacent à la déconnexion. Si le serveur n’a pas confirmé l’envoi, ou si Alpaga s’est arrêté à ce moment-là, le message est peut-être déjà parti : une bannière vous le dit, et Alpaga vous demande confirmation avant de le renvoyer. Un « @room » dans un grand canal se confirme au moment de programmer. Si le canal est devenu grand depuis, ou si vous n’avez plus le droit de prévenir tout le canal, le message ne part pas et Alpaga vous le dit. Un message avec un fichier joint ne se programme pas, et un lien part sans son aperçu.
  - Si vous modifiez un message qui est peut-être déjà parti, la zone de saisie vous le rappelle jusqu’à l’envoi, ou jusqu’à ce que vous effaciez le texte. Si vous quittez Alpaga avant, le texte reste, mais plus le rappel.
- **Aller à une date.** Sur ordinateur, cliquez sur le jour écrit au-dessus des messages d’un canal, par exemple « Aujourd’hui » : choisissez « Hier », « Il y a une semaine », « Il y a un mois », ou une date. Le canal s’ouvre sur le premier message de ce jour ; « Aller aux messages récents » vous ramène en bas. Au clavier, tapez `/date`. Si le serveur ne répond pas, Alpaga vous le dit en moins d’une demi-minute, comme pour un lien ou un résultat de recherche.
- **Commandes.** Tapez « / » au début d’un message : la liste des commandes s’ouvre, chacune avec son aide, comme dans Mattermost. Les lettres suivantes la filtrent ; Entrée ou Tab insère la commande choisie.
  - `/me action` écrit une action à la troisième personne ; `/shrug message` ajoute ¯\\\_(ツ)\_/¯ à la fin.
  - `/msg @personne message` ouvre la conversation directe avec la personne et y envoie le message, sans toucher à ce que vous y prépariez ; `/invite @personne` l’invite dans le canal. Tapez « @ » et choisissez la personne dans la liste.
  - `/join canal` rejoint un canal de l’équipe, par son nom ou son adresse ; `/leave` quitte le canal, après confirmation.
  - `/mute` coupe ou rétablit les notifications du canal ; `/header description` change sa description ; `/dnd` active ou arrête « Ne pas déranger ».
  - `/visio` pose dans la conversation le lien d’une nouvelle salle Visio.
  - `/date` ouvre le choix d’une date ; `/date hier` ou `/date 14/12/2026` va directement au premier message de ce jour.
  - Une commande inconnue ne part pas : Alpaga le dit, et le texte reste dans la zone de saisie. Pour envoyer un texte qui commence par « / », commencez-le par « // ».
- **Mettre en forme.** Utilisez la barre d’outils au-dessus de la zone de saisie, ou le Markdown : `**gras**`, `_italique_`, listes, citations, code. Une citation tapée en tête d’un message (« > ») reste affichée ; seule celle qu’une réponse recopie de l’ancien message s’efface. Un bloc de code qui annonce son langage sur sa première ligne (trois accents graves suivis de `js`, `python`, `sql`…) est coloré. Sur le téléphone, touchez « Aa » : la mise en forme s’ouvre sous la barre, et reste ouverte jusqu’à ce que vous la refermiez.
- **Continuer une liste.** Au bout d’un élément, Maj + Entrée écrit la puce ou le numéro suivant ; dans une citation, « > ». Sur un élément vide, Maj + Entrée l’efface et vous sortez de la liste. Une annulation (Ctrl Z, ⌘ Z) défait la ligne et sa puce. Si vous envoyez avec ⌘ ou Ctrl + Entrée, Entrée seule fait de même.
- **Copier un tableau.** Survolez un tableau reçu, puis cliquez sur « Copier » : il se colle dans Excel, Calc ou Grist avec ses lignes et ses colonnes. Une cellule que le tableur lirait comme une formule garde une apostrophe devant, et reste un texte. Un texte masqué n’est pas copié. Sur le téléphone, le bouton est toujours affiché.
- **Mentionner quelqu’un.** Tapez « @ » et choisissez une personne du canal dans la liste : elle est prévenue. La liste propose aussi, comme Element, les personnes invitées qui n’ont pas encore rejoint le canal : la mention part, mais elles n’en sont pas prévenues tant qu’elles n’y sont pas entrées. Dès deux lettres, elle propose aussi, sous « Pas dans ce canal », des personnes que vous connaissez et qui n’en sont pas membres. Si vous en citez une, Alpaga dit au-dessus de la saisie qu’elle ne recevra pas de notification, avec un bouton « Inviter » si vous en avez le droit. Les modérateurs peuvent prévenir tout le canal avec « @room », qui ne compte que les membres entrés. À partir de 20 membres, Alpaga demande une confirmation avant l’envoi. Deux personnes du même nom citées dans un même message se distinguent : la seconde s’écrit avec son organisation, « @Prénom Nom (Organisation) », ou avec un numéro si elles ont la même. Quand un message vous cite, il est mis en avant.
  - Un nom tapé sans le choisir dans la liste ne prévient personne, ni « @room » écrit dans du code ou dans la réponse d’une notification.
- **Citer un canal.** Tapez « # » et le début de son nom, puis choisissez-le dans la liste : ceux de l’équipe ouverte d’abord, puis les autres. Le message porte un lien qui ouvre le canal, dans Alpaga comme dans Tchap. La liste signale les canaux privés : leur nom sera lu par tous ceux qui lisent votre message. Deux canaux du même nom se distinguent par leur nombre de membres et leur objet ; cités dans un même message, le second s’écrit « #nom (2) » dans la zone de saisie, et chacun garde son lien. Avec une espace après « # », vous écrivez un titre, comme avant.
- **Ajouter un emoji.**
  - Le bouton « Insérer un emoji », dans la zone de saisie, ouvre la liste de tous les emojis. Cherchez en français (« cœur », « pouce »), parcourez les catégories, ou retrouvez vos emojis récents. Au clavier, les flèches parcourent la liste, Entrée insère l’emoji et Échap ferme la liste.
  - Tapez deux-points et le début d’un nom, par exemple `:pou` : Alpaga propose 👍 et les autres emojis qui conviennent. Choisissez avec les flèches et Entrée, ou du doigt. Un code entier, comme `:+1:`, devient son emoji.
  - `:)` devient 🙂 dès l’espace qui suit, comme les autres émoticônes courantes. Appuyez sur Retour arrière juste après pour garder le texte tapé. Pour ne plus les transformer, décochez « Transformer les émoticônes en emojis », dans « Apparence ».
- **Réagir.**
  - Passez sur un message : sa barre d’actions propose vos trois derniers emojis (au début, 👍, ❤️ et 😂). Le bouton « Réagir » ouvre la liste de tous les emojis, comme « Ajouter une réaction », au bout des réactions du message.
  - Cliquez sur une réaction déjà présente pour vous y joindre, ou pour retirer la vôtre.
  - Envoyez « +:+1: » seul, ou « +👍 », pour réagir au dernier message du canal ou du fil, comme dans Mattermost. Renvoyé, il retire votre réaction.
  - Sur le téléphone, faites un appui long sur le message : six réactions sont proposées, et « Plus de réactions » ouvre la liste de tous les emojis.
  - Pour savoir qui a réagi, passez sur une réaction, ou atteignez-la au clavier : dix noms au plus, puis le nombre des autres. Sur le téléphone, faites un appui long sur la réaction : la liste est complète.
- **Modifier ou supprimer un de vos messages.**
  - Passez sur le message, ouvrez « Plus d’actions » (⋯), puis choisissez « Modifier » ou « Supprimer ».
  - Pour modifier votre dernier message, appuyez sur la flèche du haut dans la zone de saisie.
  - Si le serveur refuse la modification ou la suppression, Alpaga vous le dit, et le message reste tel qu’il était.
- **Relire les versions d’un message modifié.** Un message modifié porte la mention « (modifié) », à côté de son heure, ou sous son texte quand il suit un autre message de la même personne. Cliquez dessus pour voir ses versions successives, de la plus récente à celle d’origine, avec leurs heures ; cela vaut pour vos messages comme pour ceux des autres. « Historique des modifications » est aussi dans « Plus d’actions » (au téléphone, dans les actions du message).
- **Aperçu d’un lien.** Quand vous écrivez un lien, Alpaga propose au-dessus de la zone de saisie une carte avec le titre et la description de la page : elle part avec le message. Une adresse derrière un autre texte, comme « [cliquez ici](https://…) », n’a pas d’aperçu. Le × la retire ; « Remettre l’aperçu », qui prend sa place tant que le lien est dans le texte, la fait revenir. Pour ne plus en avoir, décochez « Aperçus de liens », dans « Apparence ».
- **Lien vers un message.** « Copier le lien » d’un message, collé dans un autre, montre sous le lien une carte : l’auteur du message, son canal, sa date et le début de son texte. Un clic y mène. Chacun ne voit que la carte d’un message qu’il peut lire : pour un canal dont il n’est pas membre, le lien reste seul.
- **Partager un message.** Le menu « Plus d’actions » propose aussi « Copier le texte » et « Copier le lien ». Le lien se colle dans un document.
- **Ouvrir le menu d’un message d’un clic droit.** Sur ordinateur, un clic droit sur un message ouvre « Plus d’actions » à l’endroit du clic. Sur un lien, une image ou du texte sélectionné, c’est le menu habituel de l’ordinateur, pour copier. Au clavier, Maj + F10 ou la touche Menu l’ouvrent sur le message choisi.
- **Transférer un message.** « Transférer… », dans le même menu (au téléphone, dans les actions du message), ouvre la liste de vos canaux et conversations : tapez quelques lettres, puis choisissez la destination. Le message y part de votre part, tel quel, avec sa mise en forme ou son fichier, sans prévenir de nouveau les personnes qu’il mentionnait. Un fichier d’un canal chiffré ne se transfère que vers un canal ou une conversation chiffrés.
- **Signaler un message.** « Signaler… », dans le menu « Plus d’actions » du message d’une autre personne (au téléphone, dans les actions du message), prévient l’équipe de modération de Tchap : un message choquant, un hameçonnage. Écrivez un motif si vous le souhaitez, puis « Signaler ». Dans un canal chiffré, la modération ne peut pas lire le message : dites dans le motif ce qu’il contient. L’auteur du message n’est pas prévenu.
- **Un message venu d’un appareil non vérifié.** « Chiffré par un appareil non vérifié par son propriétaire. », en gris sous un message, veut dire que son auteur n’a pas confirmé que cet appareil est bien à lui. C’est le plus souvent un nouvel appareil qu’il n’a pas encore vérifié, mais ce peut être quelqu’un d’autre, connecté à son compte. Avant de donner suite à une demande sensible, assurez-vous auprès de lui, de vive voix par exemple. La mention disparaît dès qu’il vérifie son appareil. Vos messages écrits depuis cet appareil-ci ne la portent jamais ; si un autre de vos messages la porte et que vous ne reconnaissez pas l’appareil, déconnectez-le. « Chiffré par un appareil inconnu ou supprimé. » appelle la même prudence. En rouge, « L’auteur affiché n’est pas le propriétaire de l’appareil qui a chiffré ce message. » est plus grave : ne vous fiez pas à ce message. Ces mentions ne sont que dans la conversation et dans les fils : ni dans les messages épinglés, ni dans les fichiers du canal, ni sur un message cité, ni dans « Fils de discussion », ni dans les notifications.
- **Répondre à un sondage.** Un sondage créé dans Tchap s’affiche avec sa question et ses réponses. Cochez votre réponse : votre vote part aussitôt, et vous pouvez en changer jusqu’à la clôture. Selon le sondage, les votes se voient tout de suite, ou seulement une fois clos ; « Sondage clos » met la réponse gagnante en gras. Pour créer un sondage dans un canal, utilisez le bouton « Créer un sondage » de la zone de saisie (au téléphone, dans la barre au-dessus du clavier) : une question, de 2 à 20 réponses, des votes visibles tout de suite ou à la clôture, une ou plusieurs réponses possibles. Vous seul pouvez le clore, avec « Clore le sondage », sous ses réponses.
- **Position partagée.** Une position envoyée depuis Tchap ou Element s’affiche en carte : « Position partagée », ses coordonnées et, si elle est connue, sa précision. Le bouton à droite l’ouvre sur OpenStreetMap, dans le navigateur. Aucune carte n’est chargée avant ce clic.
- **Ignorer une personne.** Cliquez sur son nom dans une conversation : sa fiche propose « Ignorer cette personne… ». Après confirmation, vous ne voyez plus ses messages ni ses invitations, dans Alpaga comme dans Tchap, sur tous vos appareils ; elle n’en est pas prévenue. Pour revenir en arrière, rouvrez sa fiche, ou « Mon compte », puis « Personnes ignorées ».
- **Le jour en haut.** Quand vous remontez dans une conversation, le jour des messages affichés (« Aujourd’hui », « Hier », une date) reste en haut de la liste.
- **Savoir qui a lu.** Les avatars des personnes qui ont lu un message s’affichent à droite de sa dernière ligne. Quand une personne lit plus loin, son avatar descend jusqu’au nouveau message. Si votre système demande de réduire les animations, il change de place sans bouger.
- **Voir qu’un message attend.** Vos messages arrivent dans l’ordre où vous les envoyez. Si l’un met du temps à partir, « Envoi en cours… » s’affiche près de la zone de saisie jusqu’à ce qu’il soit dans la conversation : inutile de le retaper.
- **Savoir qu’un message n’est pas parti.** Si le serveur refuse votre message, par exemple parce que vous n’avez plus le droit d’écrire dans ce canal, Alpaga vous le dit, avec le nom du canal, même si vous en avez ouvert un autre. Le message y reste, avec « Échec de l’envoi » et deux boutons : « Renvoyer » et « Supprimer ». Ceux que vous écrivez ensuite partent normalement. Une réaction ou un vote refusé s’efface, et Alpaga vous le dit aussi.
- **Savoir qui écrit.** Sous la zone de saisie d’un canal, « Marie écrit… » signale qu’une personne est en train d’écrire. Les autres voient de même quand vous écrivez, mais pas ce que vous écrivez. Pour ne plus le signaler, décochez « Signaler quand j’écris », dans « Apparence ».
- **Noms en couleur.** Dans « Apparence », cochez « Noms en couleur » : le nom de chaque auteur prend la couleur de son avatar, pour mieux suivre qui parle. Ce choix vaut pour cet appareil.
- **Garder un message de côté.** Le bouton « Enregistrer » d’un message l’ajoute à « Enregistrés », en haut de la liste des canaux. Vous les retrouvez sur tous vos appareils connectés à votre compte, le bureau comme le téléphone, et vous seul les voyez. Un message en cours d’envoi s’enregistre une fois parti.
- **Se faire rappeler un message.** Dans le menu « Plus d’actions » d’un message, « Me le rappeler… » propose une heure : une bannière vous y ramène, Alpaga ouvert. Vos rappels sont dans « Rappels », en haut de la liste des canaux. Un rappel échu y reste, en tête, jusqu’à ce que vous l’ouvriez ou le retiriez, et un nombre à côté de « Rappels » le signale. « Reporter… » choisit une autre heure, pour un rappel échu ou à venir. Ils sont gardés sur cet ordinateur seulement.
- **Coller un tableau ou un texte mis en forme.** Copiez des cellules dans Excel, Calc ou Grist, puis collez-les dans la zone de saisie (Ctrl V, ⌘ V sur Mac) : elles deviennent un tableau, dont la première ligne fait l’en-tête. Un texte copié d’un document ou d’une page garde son gras, son italique, ses listes et ses liens. Un lien dont le texte montre une autre adresse que la sienne n’est pas repris : seul son texte se colle. Une annulation (Ctrl Z, ⌘ Z) rend le texte brut. Pour coller directement le texte brut : Ctrl Maj V, ou ⌘ ⇧ V et le menu Édition sur Mac.
- **Faire un lien d’un texte.** Sélectionnez un texte dans la zone de saisie, puis collez une adresse web (Ctrl V, ⌘ V sur Mac) : le texte devient un lien vers elle. Une annulation (Ctrl Z, ⌘ Z) rend le texte. Pour mettre l’adresse à la place du texte : Ctrl Maj V, ou ⌘ ⇧ V sur Mac.
- **Joindre un fichier.** Touchez ou cliquez le trombone de la zone de saisie, glissez des fichiers sur la conversation, ou collez une image (Ctrl V, ⌘ V sur Mac). Chaque fichier s’affiche au-dessus de la zone de saisie, avec un bouton pour le retirer, et part quand vous envoyez le message. Au téléphone, le trombone propose de choisir des photos, d’en prendre une ou de choisir des fichiers. Un fichier peut faire 20 Mio au plus. Une photo part sans sa position ni le nom de l’appareil qui l’a prise.
- **Recevoir une image ou un fichier.** L’antivirus de Tchap l’analyse d’abord : « Analyse antivirus… » s’affiche en attendant sa réponse. Ensuite, une image s’affiche dans le message, et un fichier apparaît en carte, avec son nom, son type et sa taille. Un fichier refusé par l’antivirus apparaît en rouge, sans aperçu : Alpaga ne le télécharge jamais. Cliquez une image pour l’ouvrir en grand, entière dans la fenêtre, et la copier. Sur ordinateur, ← et → (ou les flèches de part et d’autre de l’image) passent aux autres images du canal ; « + » et « − » (ou les boutons de la barre, un double clic, ou un pincement du pavé tactile) zooment, « 0 » rend l’image entière, et l’image zoomée se déplace en la faisant glisser ou avec les quatre flèches du clavier (les flèches de part et d’autre de l’image passent toujours aux autres images) ; « Télécharger » enregistre une pièce jointe dans votre dossier Téléchargements. Chaque cran de zoom est annoncé aux lecteurs d’écran (« Zoom 150 % », « Taille d’origine » quand l’image redevient entière).
- **Envoyer un message vocal.** Sur Mac, cliquez sur le micro de la zone de saisie : l’enregistrement commence, avec sa durée. « Arrêter » le termine ; réécoutez-le, puis « Envoyer », ou « Jeter ». Il part comme ceux de Tchap, que les autres écoutent dans Tchap ou dans Alpaga, et s’arrête de lui-même au bout de 5 minutes. La première fois, macOS vous demande d’autoriser Alpaga à utiliser le micro. Alpaga n’y accède qu’après votre clic. Sous Windows, sous Linux et au téléphone, l’enregistrement viendra plus tard.
- **Écouter un message vocal, regarder une vidéo.** Sur la carte d’un son ou d’une vidéo, après l’antivirus, le bouton « Écouter » (ou « Regarder ») le lit dans la conversation, avec lecture, pause, durée et avancée. Au clavier, sur le curseur, ← et → avancent ou reculent de 5 secondes, Début et Fin vont aux deux bouts, et un bouton coupe le son. Pour un son, un bouton change la vitesse : 1×, 1,5× ou 2× ; les sons suivants gardent ce choix jusqu’à la fermeture d’Alpaga. Une vidéo passe aussi en plein écran, sauf sous Android. Rien n’est téléchargé avant ce clic, et le fichier n’est jamais enregistré sur l’ordinateur. Si votre système ne sait pas lire ce format, la carte le dit : téléchargez alors le fichier. Au téléphone, enregistrez-le ou partagez-le sous Android ; sur iPhone, ouvrez le fichier depuis un ordinateur.

**Nouveaux messages.** Un canal qui a des messages non lus s’affiche en gras, avec leur nombre dans une pastille grise ; les canaux déjà lus passent en gris. Une pastille rouge passe avant la grise : elle compte les messages qui vous mentionnent et, pour une conversation privée, à deux ou à plusieurs, tous ses messages non lus. Un canal réglé sur « Tous les messages » garde la pastille grise : le rouge est pour les mentions. Une conversation privée marquée non lue depuis une autre application, sans nouveau message, montre un point, sans nombre. Les réponses dans les fils ne rendent pas un canal non lu : l’ouvrir suffit à le marquer comme lu, et les fils qui attendent restent dans « Fils de discussion ». Une réponse de fil qui vous mentionne garde la pastille rouge du canal jusqu’à ce que vous lisiez le fil. Pour ne pas oublier un canal, faites un clic droit sur son nom puis « Marquer comme non lu » : il reste en gras jusqu’à ce que vous y reveniez, ou que vous choisissiez « Marquer comme lu ». Tchap web voit la même marque. Pour reprendre plus tard à un message précis, choisissez « Marquer comme non lu » dans le menu « Plus d’actions » (⋯) de ce message, ou faites ⌥ clic sur lui (Alt clic sous Windows et Linux), comme dans Mattermost : le canal redevient non lu, et la ligne « Nouveaux messages » se pose au-dessus de ce message jusqu’à votre prochaine visite. Tchap web voit le canal non lu, mais pas l’endroit où reprendre, qui reste sur cet appareil le temps de la séance. Pour tout lire d’un coup, au retour de congés par exemple, choisissez « Tout marquer comme lu… » dans le menu de l’équipe (son nom, en haut de la liste) ou dans celui d’une de vos sections ; sur le téléphone, dans les options de l’équipe. Alpaga dit combien de canaux passeront en lus et demande confirmation. Les fils, et pour une équipe les messages directs, ne changent pas. Dans la colonne des équipes, la pastille rouge d’une équipe donne le total des mentions de ses canaux. Dans le canal, une ligne « Nouveaux messages » marque l’endroit où reprendre la lecture. Si d’autres messages arrivent pendant que vous lisez plus haut, le bouton « ↓ nouveaux messages » vous ramène en bas.

## Fils de discussion

![La vue « Fils de discussion » en mode démo : vos fils, ceux qui ont de nouvelles réponses en tête](../e2e/captures/bureau-chromium/fils-clair.png)

- **Répondre dans un fil.** Passez sur un message et cliquez sur « Répondre dans le fil » : le fil s’ouvre à droite, sans quitter le canal.
- **Retrouver le message d’origine.** Sur l’ordinateur, « Voir dans le canal », en haut du fil, montre dans le canal le message qui l’a lancé, parmi ceux qui l’entourent. Le fil reste ouvert à côté.
- **Suivre un fil sans y écrire.** « Suivre ce fil », en haut du fil ou dans « Plus d’actions » du message qui l’a lancé, le met dans « Mes fils ». Sur le téléphone, touchez « Suivre » en haut du fil, ou appuyez longuement sur le message qui l’a lancé : le fil entre dans l’onglet « Fils ». Sa pastille compte alors ses nouvelles réponses. « Ne plus suivre ce fil » l’en retire, même si vous y avez écrit : ses réponses ne vous signalent plus rien, sauf une mention. Si vous y écrivez de nouveau depuis Alpaga, vous le suivez de nouveau. Ce choix vaut sur tous vos appareils.
- **Garder un fil sous les yeux.** Sur l’ordinateur, le fil ouvert à droite reste affiché quand vous changez de canal, d’équipe ou de conversation. Le haut du fil dit de quel canal il vient, et de quelle équipe si ce n’est pas celle affichée. Votre réponse part dans ce fil, pas dans le canal affiché au centre. Il se ferme avec la croix, ou quand vous ouvrez un autre fil ou un autre panneau. Dans une fenêtre de 600 px de large ou moins, il se ferme quand vous choisissez un canal, pour ne pas le cacher.
- **Nouvelles réponses.** Quand un fil reçoit une réponse, le message qui ouvre le fil affiche « Nouvelles réponses ». Son canal ne passe pas en gras.
  - Si vous avez participé au fil, la pastille de « Fils de discussion » le compte.
  - Sinon, un petit point apparaît à droite du nom du canal. Il s’efface quand vous ouvrez le canal ou le marquez comme lu. Un canal en sourdine n’en a pas.
  - Ouvrir le fil le marque comme lu, dans Tchap aussi.
  - Ouvrir le canal ne marque comme lue que la conversation principale.
- **« Fils de discussion »**, en haut de la liste des canaux, rassemble vos fils :
  - « Mes fils » montre ceux auxquels vous avez participé, dans l’équipe ouverte et dans vos conversations privées, ceux qui ont de nouvelles réponses en tête ;
  - « Tous les fils » montre les autres aussi.

  Pour « Mes fils », Alpaga cherche parmi les 100 fils les plus récemment actifs de chaque canal, sans que vous ayez à l’ouvrir. Pour « Tous les fils », il demande au serveur les 20 plus récents de chaque canal de l’équipe ouverte. Un fil plus ancien s’ajoute quand vous ouvrez son canal et remontez jusqu’à lui. Si le serveur ne répond pas pour certains canaux, une phrase dit combien.

  Alpaga retient votre choix. La pastille de « Fils de discussion » compte ceux de vos fils qui ont de nouvelles réponses, quel que soit l’affichage choisi.

  Pour voir les fils d’une autre équipe, ouvrez cette équipe : l’en-tête dit laquelle est affichée. Quand un de vos fils a de nouvelles réponses dans une autre équipe, un point s’allume sur elle, dans la colonne des équipes ; un canal en sourdine n’en allume pas. Depuis la recherche et les mentions, un fil s’ouvre quelle que soit son équipe ; une notification et un lien ouvrent le canal du message, dans son équipe.

## Messages directs

- Pour écrire à quelqu’un, cliquez sur « Nouveau message », dans la section Messages directs, et cherchez la personne par son nom.
- Pour écrire à plusieurs personnes, sur ordinateur, cliquez sur « Ajouter » à côté de chacune. Une conversation directe de Tchap n’est qu’à deux : Alpaga crée donc un canal chiffré, sur invitation, avec ces personnes. La fenêtre vous le dit avant, et propose un nom fait de vos prénoms, que vous pouvez changer. Le canal se range dans vos « Messages directs », et chacun doit accepter l’invitation. Si l’une des personnes est externe, le canal s’ouvre aux externes, pour toujours. Si vous choisissez plus tard exactement les mêmes personnes, Alpaga rouvre cette conversation au lieu d’en créer une autre. Chez elles, et dans Tchap, c’est un canal sur invitation comme un autre : si l’une vous écrit de son côté au même groupe, un second canal se crée.
- Dans toutes les recherches de personnes, les personnes que vous connaissez viennent en premier : celles de vos conversations privées, les plus récentes en tête, puis les membres des canaux de l’équipe ouverte. L’annuaire de Tchap s’ajoute dessous dès qu’il répond. D’un canal que vous n’avez jamais ouvert sur cet appareil, Alpaga ne connaît souvent que les personnes qui y ont écrit récemment : les autres se trouvent par l’annuaire. Une personne que vous ignorez ne se trouve que par l’annuaire.
- Si vous avez déjà une conversation avec elle, cette conversation s’ouvre. Sinon, elle n’est créée qu’à votre premier message.
- Cliquez sur le nom ou la photo de l’auteur d’un message (au téléphone, touchez-les) : sa fiche s’ouvre, avec son adresse e-mail à copier et un bouton « Envoyer un message ». Elle liste aussi vos canaux en commun, et un clic sur l’un d’eux l’ouvre. Alpaga les lit sur votre appareil, qui ne connaît pas les membres de tous vos canaux. Si la liste est peut-être incomplète, la fiche vous le dit : « Compléter la liste » les demande à Tchap.

## Canaux

- **Rejoindre un canal.** « Parcourir les canaux » liste les canaux de l’équipe que vous pouvez rejoindre.
- **Créer un canal.** Choisissez « Nouveau canal », dans la section Canaux. Vous choisissez :
  - « Toute l’équipe » ou « Sur invitation » : le canal est chiffré. Vous choisissez aussi de l’ouvrir ou non aux externes ; ce choix est définitif ;
  - « Forum » : tous les agents de Tchap peuvent le trouver, le rejoindre sans invitation et lire tous ses messages, même anciens. Un forum n’est pas chiffré : n’y écrivez rien de confidentiel. Son nom et son objet sont publics dès la création. Les externes n’y ont pas accès. Sur le serveur Intradef, le forum reste réservé aux agents de ce serveur, pour toujours ; la fenêtre le dit, et le début du forum aussi. Créé depuis une équipe, il est rangé avec ses canaux. Ce choix n’existe que sur Tchap.
  Si le serveur ne répond pas au moment de la création, un message dit que le canal a peut-être été créé. Validez de nouveau : s’il existe déjà, Alpaga l’ouvre au lieu d’en créer un second.
- **Gérer un canal.** Le menu du canal permet, selon vos droits :
  - d’inviter des personnes, par leur nom ou par adresse e-mail. Sans rien taper, la fenêtre propose déjà des personnes que vous connaissez et qui ne sont pas dans le canal ;
  - de voir les membres, de changer leur rôle ou de les retirer. « Filtrer les membres » montre d’abord les personnes dont le nom correspond, puis celles de l’organisation cherchée ;
  - de modifier le nom et la description ;
  - de copier le lien du canal ;
  - de voir ses fichiers (« Fichiers du canal ») et ses messages épinglés (« Messages épinglés »).
- **Lire la description d’un canal.** Sur ordinateur, elle s’affiche sous le nom du canal, et ses adresses s’ouvrent dans votre navigateur. Trop longue pour la ligne, elle s’ouvre en entier d’un clic ; Échap la referme. Dans une fenêtre étroite, choisissez « Lire la description » dans le menu du canal.
- **Retrouver un fichier.** « Fichiers du canal », dans le menu du canal, ou « Fichiers… » au clic droit sur un canal ou une conversation, ouvre à droite les images et documents partagés, les plus récents d’abord. Alpaga les cherche dans l’historique enregistré sur votre appareil, car le serveur ne lit pas les canaux chiffrés : le panneau dit jusqu’à quelle date il a cherché, et « Chercher plus loin » remonte encore. Rouvert pendant la même séance, il s’affiche aussitôt. Sur le téléphone, « Fichiers du canal » est dans le menu qui s’ouvre en touchant le nom du canal.
- **Appel de groupe en cours.** Quand un appel de groupe a lieu dans un canal, lancé depuis Tchap web, un combiné et le nombre de participants s’affichent à côté de son nom dans la liste, même si le canal est en sourdine. Dans le canal, un bandeau sous l’en-tête le dit aussi : « Ouvrir dans Tchap web » ouvre le canal dans votre navigateur, où vous pouvez rejoindre l’appel. Le signe disparaît quand l’appel se termine. Ce n’est pas une réunion Visio, qui s’ouvre avec un lien (voir [La Suite numérique](#la-suite-numérique)). Sur ordinateur seulement pour l’instant.
- **Rejoindre un appel dans Alpaga (à l’essai, sur Mac à partir de macOS 27).** Cette fonction n’est proposée que sur les postes où elle a été activée : la case « Appels de groupe dans Alpaga » paraît alors dans les réglages, décochée. Cochée, le bandeau d’un canal chiffré propose « Rejoindre l’appel », qui ouvre un onglet « Appel » dans Alpaga. « Rejoindre », dans cet onglet, vous fait entrer, le micro ouvert et la caméra éteinte ; deux cases au-dessus du bouton permettent de changer. La première fois, macOS vous demande l’accès à ce que vous ouvrez. Si le système refuse le micro, vous entrez quand même et vous entendez les autres. Dans l’appel, les boutons du bas coupent et ouvrent le micro et la caméra, ou quittent l’appel. Chaque participant a sa vignette ; la vôtre est la dernière, et celle de la personne qui parle est entourée. Quand vous ne pouvez ni voir ni entendre quelqu’un, sa vignette dit pourquoi : par exemple parce que son appareil n’est pas vérifié. Le choix du micro et de la caméra parmi plusieurs n’est pas encore proposé. Depuis le chat, « Revenir à l’appel » ramène à l’onglet. Fermer l’onglet quitte l’appel. Un appel à la fois : en rejoindre un autre propose de quitter le premier. Un canal non chiffré ne se rejoint pas dans Alpaga, et Alpaga ne lance pas d’appel.
- **Messages épinglés.** « Messages épinglés », dans le menu du canal, ou le nombre à côté de la punaise dans l’en-tête, ouvre à droite tous les messages épinglés du canal, avec ou sans lien, les plus récents d’abord. Un clic mène au message. Si vous pouvez épingler, la croix d’un message le retire des épinglés ; il reste dans le canal.
- **Ranger un canal.** Vous pouvez le mettre en favori, en basse priorité, ou dans une de vos sections. Sur ordinateur, glissez sa rangée sur la section voulue : elle s’encadre quand elle peut le recevoir. Favoris et Basse priorité, même vides, s’affichent le temps du geste. Au clavier, « Ranger dans », dans le menu « … » de la rangée, fait la même chose.
- **Changer l’ordre des équipes.** Sur ordinateur, glissez une équipe dans la colonne de gauche : un trait montre où elle ira. Sans glisser, ouvrez l’équipe, puis le menu de son nom, et choisissez « Monter l’équipe » ou « Descendre l’équipe ». L’ordre est gardé dans votre compte : vous le retrouvez sur vos autres appareils, téléphone compris. « Autres canaux » reste en tête.
- **Répondre à une invitation.** Les invitations sont en tête de la liste, sous « Invitations ». Cliquez une invitation à un canal ou à une conversation pour la rejoindre ou la refuser. Une invitation à une équipe s’y affiche aussi, dans toutes vos équipes : cliquez-la (au téléphone, touchez-la), puis « Rejoindre l’équipe » ou « Refuser ». L’équipe rejointe s’ouvre, et « Parcourir les canaux » montre ceux que vous pouvez rejoindre.
- **Quitter un canal.** Choisissez « Quitter le canal… » dans le menu du canal, ou faites un clic droit sur son nom dans la liste (au téléphone, touchez le nom du canal). Alpaga vous dit d’abord comment y revenir : « Parcourir les canaux » pour un canal ouvert à l’équipe, une nouvelle invitation pour un canal sur invitation. Si vous en êtes le seul administrateur, il vous conseille de donner ce rôle à un autre membre avant de partir. Une conversation privée se quitte de la même façon.
- **Masquer une conversation privée.** Pour garder une liste courte sans quitter la conversation, choisissez « Masquer de la liste » dans le menu « … » de sa rangée, ou au clic droit (au téléphone, par un appui long). Elle disparaît de la liste sur tous vos appareils où Alpaga est installé, et y revient seule au message suivant, ou dès que vous l’ouvrez par « Aller à… », « Nouveau message » ou la fiche de la personne. Une conversation non lue ou en favori ne se masque pas : lisez-la, ou retirez-la des favoris d’abord. Tchap web, lui, continue de la montrer.
- **Canal remplacé.** Un administrateur peut remplacer un canal par une nouvelle version. L’ancien canal affiche alors un bandeau : cliquez sur « Aller au nouveau canal » pour le rejoindre. L’ancien disparaît ensuite de votre liste, sans que vous l’ayez quitté : la recherche et vos messages enregistrés mènent encore à ses messages. Un canal d’équipe reste dans la liste, avec son bandeau, tant que le nouveau n’a pas été ajouté à l’équipe.
- **Liens Tchap.** Un lien vers un canal ou vers une personne s’ouvre directement dans Alpaga.

## Notifications

Ouvrez le menu de votre compte, puis « Notifications ». Ces réglages valent pour cet appareil :
- « Me prévenir des messages qui me concernent » ;
- « Jouer un son » ;
- « Montrer le texte des messages ». Le texte s’affiche sans ses marques de mise en forme ; un passage masqué par son auteur le reste. Sans ce réglage, la notification ne dit que qui écrit et où, pas ce qui est écrit.

**Vos heures.** « Me prévenir seulement à ces heures » choisit des jours et deux heures, par exemple du lundi au vendredi de 9 h à 18 h. En dehors, ni bannière ni son : les pastilles et la liste des canaux restent à jour, et un rappel demandé attend la reprise. Le menu de votre compte dit quand les notifications reprennent. Une fin avant le début est celle du lendemain. « Ne pas déranger » peut s’y ajouter.

**Le son, sous Linux.** Alpaga joue lui-même le son de ses notifications, même fenêtre fermée : certains bureaux, comme Cinnamon sous Linux Mint, ne jouent pas celui des applications. Il se tait quand le bureau ne montre pas la notification : sous Cinnamon, notifications coupées dans ses paramètres ; sous GNOME, « Ne pas déranger ». Sous « Jouer un son », réglez le volume, puis « Écouter » pour l’essayer. Le son d’Alpaga est joué par défaut ; « Choisir un son… » prend à la place un fichier de votre ordinateur, en MP3, OGG ou WAV, de 2 Mo et 10 secondes au plus : un son plus long est refusé quand la durée qu’il annonce dépasse 10 secondes. Alpaga le garde, même si le fichier d’origine est déplacé ou effacé. « Revenir au son d’Alpaga » l’oublie. Si un son manque, le journal `alpaga.log` dit pour chaque notification si Alpaga a joué le son ou l’a retenu, et pourquoi. Sur Mac, sous Windows et sur le téléphone, le son est celui du système : il se règle dans les réglages du système, et se tait avec son mode « Ne pas déranger ».

Les messages qui vous concernent suivent les règles de votre compte Tchap : messages privés, mentions, mots-clés, invitations.

**Mots-clés.** Dans la même fenêtre, « Mots-clés » liste les mots que votre compte suit : un message qui en contient un vous prévient comme une mention. Tapez un mot puis « Ajouter », ou « Retirer » en face d’un mot. La casse ne compte pas. Ces mots sont enregistrés dans votre compte Tchap : ils valent aussi dans Tchap et sur vos autres appareils.

**Canal par canal**, ouvrez le menu du canal (son nom, en haut) et choisissez « Par défaut », « Tous les messages », « Mentions et mots-clés » ou « Aucune ». Sur le téléphone, touchez le nom du canal, ou appuyez longuement sur le canal dans la liste, puis touchez « Notifications » : la feuille explique chaque choix et reste ouverte jusqu’à « Fermer » ; sa dernière ligne dit si les notifications sont activées ou coupées sur ce téléphone. Ce choix vaut aussi dans Tchap web et sur votre téléphone. Un canal sans notification n’a plus de pastille, et une cloche barrée le signale dans la liste.

Sur ordinateur, « Préférences de notification… », dans le même menu, ouvre la fenêtre « Notifications de #canal » : elle explique chaque choix, et rappelle si les notifications sont activées sur cet ordinateur. Pour régler un canal sans l’ouvrir, faites un clic droit sur son nom dans la liste, puis « Notifications… ».

Dans cette fenêtre, « Ignorer les mentions de tout le canal (@room) » fait d’un message adressé à tout le canal un message ordinaire : il ne compte plus comme une mention. Sur le téléphone, c’est l’interrupteur « Ignorer les mentions @room » de la feuille « Notifications » du canal. Les mentions de votre nom vous préviennent toujours. Ce choix vaut aussi dans Tchap web et sur votre téléphone ; mettre le canal en sourdine l’efface.

**Sur Mac et sur le téléphone**, le système vous demande une fois d’autoriser les notifications d’Alpaga. Toucher ou cliquer une notification ouvre Alpaga ; sur ordinateur, directement sur le canal du message.

**Sur Mac, vous pouvez répondre depuis la notification** d’un message, sans ouvrir Alpaga : passez sur la notification, cliquez « Répondre » (dans « Options », selon votre réglage), tapez votre texte, puis « Envoyer ». La réponse part dans le canal, ou dans le fil du message. Si elle ne peut pas partir, une notification « Réponse non envoyée » vous rend votre texte.

**Sous Windows aussi, vous pouvez répondre depuis la notification** d’un message, tant qu’elle est à l’écran : tapez votre texte dans « Votre réponse », puis « Répondre ». La fenêtre d’Alpaga ne s’ouvre pas. Une fois la notification rangée dans le centre de notifications, un clic ouvre la conversation, où vous pouvez répondre.

**Sur Mac**, le centre de notifications range les notifications d’Alpaga par canal et par conversation. Celles d’un canal en partent quand vous l’avez lu, dans Alpaga ou ailleurs (Tchap, téléphone), et toutes à la déconnexion.

**Quand vous fermez la fenêtre**, Alpaga reste ouvert pour vous prévenir :
- une pastille s’affiche sur son icône ;
- son icône reste dans la barre des menus (Mac), près de l’horloge (Windows) ou dans la zone de notification (Linux) ;
- sous Windows et Linux, un clic sur cette icône rouvre la fenêtre, ou la range si elle est déjà à l’écran ; le clic droit ouvre son menu, « Ouvrir Alpaga » ou « Quitter Alpaga » ;
- s’il n’y a que des messages ordinaires non lus, sans mention, la pastille montre un point (« • » dans le Dock, point sur le bouton de la barre des tâches, alpaga à point dans la barre des menus). Pour ne compter que les mentions et les messages privés, choisissez « Mentions et messages privés seulement » dans « Notifications ».

Pour quitter Alpaga pour de bon : « Quitter Alpaga » dans le menu de votre compte, Ctrl+Q sous Windows et Linux, ⌘Q sur Mac, ou le clic droit sur son icône près de l’horloge ou dans la zone de notification.

**Ouvrir Alpaga à l’ouverture de session.** Sur ordinateur, cochez cette case dans « Apparence » (menu de votre compte ; « Réglages… » sur Mac). Alpaga s’ouvre alors seul à chaque ouverture de session, fenêtre fermée : seule son icône apparaît, dans la barre des menus (Mac) ou près de l’horloge (Windows). La case est décochée au départ.

**Sur iPhone**, l’icône d’Alpaga porte le nombre de messages qui vous attendent : ceux qui vous mentionnent, et les messages privés non lus. Ce nombre se met à jour quand Alpaga est ouvert, ou quand iOS le réveille en arrière-plan ; il demande d’avoir autorisé les notifications.

**Sur Android**, la pastille de l’icône dépend du téléphone : elle signale les notifications d’Alpaga encore affichées. Alpaga retire les notifications d’une conversation ou d’un canal quand vous l’avez lu, sur le téléphone ou ailleurs : la pastille disparaît avec la dernière.

**Sur Android**, Alpaga reste connecté en arrière-plan tant que votre session est ouverte, même retiré des apps récentes. Il vous prévient des nouveaux messages sans passer par les services de Google. Une notification discrète, « Alpaga reste connecté », le signale : vous pouvez la masquer dans les réglages du téléphone.

**Sur iPhone**, Alpaga vous prévient aussi quand il n’est pas ouvert, mais c’est iOS qui choisit quand le réveiller : de quelques minutes à plusieurs heures après le message. Si vous fermez Alpaga d’un balayage vers le haut, il n’est plus réveillé jusqu’à sa prochaine ouverture.

## Synthèse

Sur ordinateur, la Synthèse résume pour vous les messages récents des canaux que vous choisissez. Un modèle d’IA écrit ce résumé : Alpaga lui envoie les messages par un service dont vous saisissez l’adresse et la clé. La Synthèse est désactivée tant que vous ne l’activez pas, et n’existe pas sur le téléphone.

**Ce qui sort de votre appareil.** Les messages de Tchap sont chiffrés ; pour les résumer, Alpaga les déchiffre sur votre ordinateur, puis en envoie une partie hors de Tchap :
- vers le service dont vous saisissez l’adresse : le texte des messages des canaux choisis, le nom affiché de leur auteur, le nom du canal et l’heure, avec votre consigne ;
- vers GitHub : rien de vos messages. Quand Alpaga y télécharge le moteur de synthèse (iterion), GitHub voit l’adresse IP de votre poste, l’heure, qu’il s’agit d’Alpaga (sa version) et, par le fichier demandé, le système de l’ordinateur.

Les synthèses, vos réglages et la clé du service restent sur l’appareil, chiffrés, et sont effacés à la déconnexion. Vérifiez que votre administration autorise ce service pour ces échanges.

**L’activer.** Dans le menu de votre compte, « Synthèse… » ouvre un assistant en six étapes. « Précédent » et « Suivant » passent de l’une à l’autre ; « Suivant » dit ce qui manque quand il est inactif.
1. **Ce qui sort de l’appareil.** Cochez la case pour continuer. Le téléchargement du moteur de synthèse (iterion) commence dès votre accord, en passant à l’étape 2 : rien ne part vers GitHub avant.
2. **Le service.** Saisissez son adresse, en https. La clé ne se saisit pas ici : elle se saisit dans une fenêtre à part, après « Activer ». Le modèle non plus : il est choisi à la confirmation de la clé. Plus bas, une barre montre l’avancée du téléchargement du moteur de synthèse (iterion), qui continue pendant les étapes suivantes. S’il échoue, la raison s’affiche, avec « Réessayer ».
3. **Les canaux.** La liste ne propose que les canaux que la Synthèse peut lire : jamais un message direct, un salon ouvert aux externes, ni un salon dont la règle d’accès n’est pas encore connue ; une ligne dit combien n’en sont pas proposés, et pourquoi. « Les canaux que je coche » : les canaux d’équipe et les forums sont cochés d’avance, pas les canaux sur invitation. Ou « Tous les canaux que la synthèse peut lire » : ceux d’aujourd’hui ; un canal rejoint plus tard n’est lu qu’une fois ajouté dans les réglages.
4. **Ce qui compte pour vous.** Votre rôle et vos sujets, ce qui compte, ce qui ne compte pas, et la forme voulue.
5. **La consigne.** Alpaga l’écrit d’après vos réponses ; vous pouvez la modifier, dans la limite de 8000 caractères. Modifiée à la main, elle ne suit plus vos réponses : « Reconstruire depuis mes réponses » la refait, après vous avoir demandé si vous gardez la vôtre. « Essayer », qui montre une synthèse d’essai, attend la clé du service : il est possible dans les réglages, une fois la clé confirmée.
6. **Le rythme.** À la demande, toutes les 2 heures, toutes les 4 heures, ou une fois par jour à l’heure choisie. Alpaga doit être ouvert pour écrire une synthèse.

« Activer » enregistre le tout. Si un réglage est refusé, la raison s’affiche et l’assistant reste ouvert. Sinon l’assistant laisse la place aux réglages, qui disent « Confirmez l’adresse et saisissez la clé dans la fenêtre qui s’est ouverte. ».

**La fenêtre de confirmation.** Une fenêtre à part s’ouvre : elle montre l’adresse du service en entier, et l’adresse confirmée jusqu’ici s’il y en a une. Vérifiez que c’est bien celle du service autorisé, saisissez sa clé, puis confirmez ; le bouton reste inactif une seconde, le temps de lire. Alpaga range la clé chiffrée sur cet appareil, pour cette adresse seulement : elle ne s’affiche plus ensuite, et ne part jamais vers une autre adresse. L’enregistrement peut prendre quelques secondes : Alpaga demande alors au service la liste de ses modèles, sans lui envoyer de message, et choisit le vôtre (voir « Le modèle »). Dès « Activer », la ligne « Synthèse » apparaît en haut de la liste des canaux ; tant qu’aucune clé n’est confirmée, sa vue dit que rien ne s’écrit. Une fois la clé confirmée, la vue s’ouvre, et « Synthèse activée. » est annoncé. Si vous refusez, ou fermez la fenêtre sans décider, la Synthèse garde ses réglages sans clé : elle n’écrit rien, et la vue comme les réglages proposent « Saisir la clé… », qui rouvre la fenêtre. Si la fenêtre ne s’ouvre pas, les réglages sont gardés quand même, et le message le dit : « Rouvrir la fenêtre de confirmation » la rouvre.

Vous pouvez fermer l’assistant et y revenir : vos réponses sont gardées jusqu’à ce que vous quittiez Alpaga ou vous déconnectiez. Une barre à la fin de l’adresse, ou des majuscules dans le nom du serveur, n’en font pas une autre adresse ; des majuscules dans la suite de l’adresse, si.

**La lire.** La ligne « Synthèse » ouvre les synthèses, de la plus ancienne à la plus récente. Chaque point cite les messages dont il vient : un clic ouvre le message dans son canal. « Actualiser » écrit une synthèse tout de suite. Une synthèse qui n’a pas pu tout lire le dit : « des messages sont restés hors de la synthèse ». Si aucune clé n’est confirmée pour l’adresse, la vue le dit sans attendre un échec, avec « Saisir la clé… », ou « Rouvrir la fenêtre de confirmation » quand celle-ci attend votre réponse ; la clé confirmée ensuite, elle dit qu’« Actualiser » relance la synthèse. S’il manque un modèle, elle le dit aussi, avec « Choisir un modèle… ». Si les messages sont trop longs pour le modèle, ou si le budget de la clé est épuisé, la vue le dit avec ce qu’il faut faire. Une synthèse arrivée pendant que vous en lisez une plus ancienne ne vient pas à l’écran : « ↓ 1 nouvelle synthèse », en bas de la vue, y mène. Une synthèse en cours s’arrête quand ses réglages, sa clé ou ses canaux changent : la vue le dit, sans parler d’échec, et la suivante part au prochain rythme ou à « Actualiser ».

**La régler.** « Réglages », en haut de la vue « Synthèse », ou « Synthèse… » dans le menu de votre compte : le service, les canaux, la consigne et le rythme, puis « Enregistrer ». La clé confirmée ne s’affiche pas : « Changer la clé… » rouvre la fenêtre de confirmation pour en saisir une autre. « Vérifier » demande au service ses modèles, et « Essayer » montre une synthèse d’essai des dernières 24 heures, qui n’est pas gardée ; tous deux emploient la clé confirmée, et attendent qu’elle le soit. Si le moteur de synthèse (iterion) manque, par exemple après une mise à jour d’Alpaga qui en demande une autre version, son téléchargement part seul à l’ouverture des réglages, avec la même barre et « Réessayer » en cas d’échec. L’essai montré vaut pour ce qui est saisi : il s’efface si vous changez l’adresse, le modèle, les canaux ou la consigne. Si vous remplacez l’adresse du service par une autre, « Enregistrer » ouvre la fenêtre de confirmation pour cette adresse et sa clé ; la clé rangée ne part jamais vers la nouvelle adresse. Un canal que vous quittez sort des réglages ; si vous le rejoignez de nouveau, il attend d’être coché, ou ajouté. Les canaux des réglages que la Synthèse ne lit pas, à cet instant, sont listés avec leur raison. Avec « Tous les canaux que la synthèse peut lire », les réglages disent combien de canaux sont lus, et un canal rejoint depuis attend : « Ajouter » ou « Écarter », enregistré tout de suite. Le canal choisi reste à sa place, marqué « Ajouté » ou « Écarté », jusqu’à la fermeture de la fenêtre ; un refus est dit juste sous les canaux, qui ne bougent pas : « Ajouter » de nouveau, au même endroit, vise le même canal. Si vous fermez la fenêtre pendant l’enregistrement, un message vous dit ensuite s’il a abouti ; ce que vous auriez changé après avoir cliqué « Enregistrer » n’en fait pas partie, et le message le dit. Si les réglages sont remplacés par autre chose alors que vous y aviez changé quelque chose, un message dit « Les réglages de la Synthèse se sont fermés : vos changements n’ont pas été enregistrés. ».

**Le modèle.** À la confirmation de la clé, Alpaga retient le modèle DeepSeek le plus récent du service, d’après la version et la date écrites dans son nom. Il ne change plus ensuite sans un geste de votre part, même si le service en ajoute un plus récent. Si le service n’a pas de DeepSeek, ou ne répond pas, rien n’est choisi au hasard : aucune synthèse ne part, et Alpaga vous demande de choisir un modèle dans les réglages. Pour en changer, « Vérifier », dans les réglages : le champ « Modèle » donne alors la liste du service. Tapez une partie du nom pour la réduire, puis choisissez à la souris, ou avec les flèches et Entrée ; Échap ferme la liste. Un nom absent de la liste se saisit aussi, et sera demandé tel quel : la ligne sous le champ le dit. Si le service a un DeepSeek plus récent que le vôtre, une ligne le dit sous le champ, avec « Le choisir ». La liste écarte les modèles que le service dit faits pour autre chose que du texte, et marque « ne convient pas, d’après le service » ceux qui ne peuvent pas écrire de synthèse ; un service qui ne dit rien de ses modèles les montre tous.

**La désactiver.** Dans les réglages, « Désactiver et effacer… », puis confirmez : les réglages, la clé et toutes les synthèses sont effacés de l’appareil, et la ligne « Synthèse » disparaît. Si Alpaga ne peut plus lire ce qu’il garde de la Synthèse, « Synthèse… » ouvre une fenêtre qui le dit, avec « Réessayer » et « Désactiver et effacer… ».

## Apparence et confort

- **Thème.** Dans le menu de votre compte, « Apparence » propose le thème Système (celui de votre ordinateur), Clair ou Sombre.
- **Contraste renforcé.** Si vous avez activé « Augmenter le contraste » dans les réglages d’accessibilité du Mac ou de l’iPhone, Alpaga renforce aussi le sien : textes secondaires plus marqués, traits et bords plus visibles, dans les deux thèmes. Pour l’avoir dans Alpaga seulement, sans changer votre appareil, ouvrez « Apparence », puis choisissez « Renforcé » sous « Contraste ».
- **Densité des messages.** Sur ordinateur, « Apparence » propose aussi « Compact » : une ligne par message, l’heure au début, sans avatar. Vous voyez ainsi plus de messages à la fois. « Standard » remet l’avatar et le nom au-dessus du message.
- **Largeur de la conversation.** Sur un grand écran, « Apparence » propose aussi « Centrée » : les messages et la zone de saisie tiennent dans une colonne au milieu de la fenêtre, aux lignes plus courtes. « Pleine largeur » les étend de nouveau.
- **Largeur de la liste des canaux.** Sur ordinateur, faites glisser la limite entre la liste des canaux et la conversation, pour lire les noms longs en entier ou laisser plus de place aux messages. Un double clic lui rend sa largeur de départ. Sans glisser, « Apparence » a les boutons « Rétrécir » et « Élargir ». Au clavier, Tab atteint cette limite après « Parcourir les canaux », et les flèches ← et → la déplacent. Alpaga retient la largeur choisie sur cet ordinateur.
- **Replier les images.** Sur ordinateur, la flèche sous une image d’une conversation la replie : il ne reste que son nom et sa taille. La même flèche l’affiche de nouveau. Repliée, elle n’a plus ses boutons : affichez-la de nouveau pour l’ouvrir en grand, l’enregistrer ou la copier. Pour les replier toutes, cochez « Replier les images » dans « Apparence » : chacune s’affiche alors seulement quand vous cliquez sur sa flèche.
- **Taille du texte.** Ctrl + et Ctrl − agrandissent ou réduisent l’interface, et Ctrl 0 la remet à sa taille. Ctrl et la molette, ou un pincement du pavé tactile, font de même. Sur Mac, ce sont ⌘ + (ou ⌘ =), ⌘ − et ⌘ 0, aussi dans le menu Présentation.
- **Les menus du Mac.** La barre des menus d’Alpaga est en français : « Réglages… » (⌘ ,) ouvre « Apparence », Édition propose « Aller à… » (⌘ K) et « Rechercher dans le canal… » (⌘ F), Présentation la taille du texte et le plein écran, Fenêtre les fenêtres ouvertes, Aide l’accueil (« Découvrir Alpaga ») et le guide. Sous Windows et Linux, Ctrl , ouvre aussi « Apparence ».
- **La fenêtre garde sa place.** Alpaga rouvre à la taille et à l’endroit où vous l’aviez laissé, agrandi ou en plein écran s’il l’était, même après une mise à jour ou un redémarrage de l’ordinateur. Si l’écran où il se trouvait est débranché, il s’ouvre sur l’écran principal.
- **Le canal où vous étiez.** Sur ordinateur, Alpaga se rouvre sur l’équipe et le canal que vous aviez ouverts, même après une mise à jour. Si vous n’avez plus accès à ce canal, il s’ouvre sur le premier canal de votre première équipe.
- **Petite fenêtre.** Dans une fenêtre étroite ou très agrandie, la liste des canaux se range dans un tiroir. Ouvrez-la avec le bouton ☰ en haut à gauche. Refermez-la avec Échap, ou d’un clic à côté.
- **Clavier et lecteurs d’écran.** À la première pression sur Tab, des liens mènent directement à la zone de saisie ou à la liste des canaux. Les menus se parcourent avec les flèches, et Échap les referme. Sur ordinateur, depuis la zone de saisie, Maj + Tab va au dernier message. ↑ et ↓ passent d’un message à l’autre, Tab entre dans ses actions, et Échap revient à la zone de saisie. Dans la liste des canaux, ↑ et ↓ passent d’une ligne à l’autre, titres de section compris, Début et Fin vont aux deux bouts, et Entrée ouvre le canal. Tab va aux options de la ligne, puis sort de la liste.
- **Passer d’une zone à l’autre.** Sur ordinateur, F6 passe d’une zone de la fenêtre à la suivante, et Maj F6 à la précédente : équipes, canaux, messages, zone de saisie, panneau de droite s’il est ouvert. Chaque zone reprend là où vous étiez. Sur Mac, appuyez souvent sur fn en même temps que F6.
- **Contraste élevé de Windows.** Alpaga prend les couleurs du thème de contraste choisi dans Windows. Le canal ouvert, l’équipe ouverte et l’option choisie d’une liste prennent la couleur de sélection du thème. Les pastilles des mentions sont pleines, celles des autres messages non lus cerclées.
- **Tous les raccourcis.** ⌘ / (Ctrl / sous Windows et Linux), ou « Raccourcis clavier » dans le menu de votre compte, et sur Mac dans le menu Aide, en donne la liste.

## Votre compte

Le menu de votre compte, en bas de la barre des équipes, ouvre :
- **Mon compte**, pour :
  - changer votre photo, recadrée avant l’envoi ;
  - choisir d’être ou non sur liste rouge dans l’annuaire ;
  - ouvrir votre page de compte Tchap (mot de passe, appareils connectés) ;
  - copier une signature mail « Me contacter sur Tchap » ;
  - retrouver les personnes que vous ignorez, et cesser de les ignorer ;
- **Notifications** et **Apparence**, décrits plus haut ;
- **À propos d’Alpaga**, qui donne la version installée, et mène au site d’Alpaga et à la page de toutes ses versions ;
- **Se déconnecter.** Alpaga efface alors de cet appareil votre session et la copie de vos conversations. Vos messages enregistrés restent dans votre compte : vous les retrouvez à la connexion suivante. Si le serveur Tchap ne répond pas, la déconnexion se fait quand même sur cet appareil, en quelques secondes. L’écran de connexion vous prévient alors que l’appareil peut rester dans la liste de vos appareils connectés, d’où vous pourrez le retirer.
  - Vos brouillons, vos rappels et vos messages programmés sont effacés aussi. S’il reste un message programmé, Alpaga vous demande d’abord confirmation : vous pouvez le voir, annuler ou vous déconnecter.

## La Suite numérique

Le bouton de la Suite numérique, dans la barre des équipes, mène aux outils de l’État dans votre navigateur : Visio, Docs, Grist, Fichiers, France Transfert.

Dans un canal :
- **Réunion Visio.** Pour réunir des personnes dans le navigateur, y compris hors de Tchap, cliquez sur « Réunion Visio », dans l’en-tête du canal, puis « Lancer une réunion Visio », ou envoyez `/visio` : Alpaga pose dans la conversation le lien d’une nouvelle salle Visio, que chacun ouvre dans son navigateur. La salle se crée quand une personne connectée par ProConnect suit le lien. Ce lien suffit pour entrer dans la salle : il n’est posé que dans la conversation où vous le demandez. Vous pouvez aussi associer une salle Visio au canal : ensuite, « Rejoindre la réunion Visio », dans l’en-tête du canal, l’ouvre en un clic, pour tous ses membres.
- **Signets.** Épinglez des liens utiles en haut du canal, comme dans Tchap : tous ses membres les voient.

## Sur le téléphone

![La liste des canaux sur iPhone, en mode démo](../e2e/captures/iphone-webkit/canaux-clair.png)

L’app pour iPhone et Android reprend les mêmes canaux, fils et messages directs, dans une interface faite pour le téléphone. Elle est en test.

- **En bas, cinq onglets :** Canaux, Fils, Mentions, Rechercher et Compte.
- **Messages non lus.** Comme sur ordinateur, un canal non lu s’affiche en gras, avec le nombre de ses messages non lus dans une pastille grise. La pastille rouge passe avant : elle compte les messages qui vous mentionnent et, pour une conversation privée, à deux ou à plusieurs, tous ses messages non lus.
- **Changer d’équipe.** Touchez l’image de l’équipe, à gauche du titre, ou faites glisser la liste des canaux vers la droite. Pour refermer la liste sans changer d’équipe, touchez la croix, ou à côté. La pastille de chaque équipe donne le total des mentions de ses canaux, et un point signale d’autres messages non lus, ou de nouvelles réponses dans un de vos fils. Sur l’image de l’équipe, elle signale ce qui attend dans les autres équipes. Le point de l’onglet « Canaux » s’allume aussi dans ce cas. L’onglet « Fils » montre les fils de l’équipe choisie ici, et ceux de vos conversations privées.
- **Agir sur un message.** Faites un appui long sur le message : réagir, répondre dans le fil, copier le texte, copier le lien, enregistrer, épingler au canal (ou retirer des épinglés) si vous en avez le droit, vous le faire rappeler, marquer le canal comme non lu, et pour vos messages, modifier ou supprimer. Avec un lecteur d’écran ou un clavier, le bouton « Plus d’actions », après le texte du message, ouvre les mêmes choix.
- **Répondre en citant, d’un geste.** Glissez un message vers la droite, jusqu’à ce que le rond des guillemets se remplisse, puis levez le doigt : le message est cité dans la zone de saisie. Ramenez le doigt avant de le lever pour annuler. « Répondre en citant », dans les actions du message, fait la même chose.
- **Revenir en arrière.** Touchez la flèche en haut à gauche, ou glissez le doigt depuis le bord gauche de l’écran. Sur Android, c’est le geste de retour du téléphone.
- **Me le rappeler.** Dans les actions d’un message (appui long), « Me le rappeler… » propose une heure : une bannière vous ramène au message à l’heure choisie. Vos rappels sont dans l’onglet Compte, « Rappels », où vous pouvez les reporter ou les annuler. Un rappel échu y reste, en tête, jusqu’à ce que vous l’ouvriez ou le retiriez. Ils sont gardés sur ce téléphone seulement : ceux de l’ordinateur ne s’y affichent pas.
- **Messages épinglés.** Touchez le nom du canal, puis « Messages épinglés » : la liste des messages épinglés s’ouvre en plein écran, la plus récente d’abord. « Épingler au canal », dans les actions d’un message, y ajoute le message ; « Retirer des épinglés » l’en ôte. Les deux ne se proposent qu’à qui peut épingler.
- **Réunion Visio du canal.** Touchez le nom du canal : « Rejoindre la réunion Visio » ouvre, dans le navigateur du téléphone, la salle associée au canal ; sans salle associée, « Lancer une réunion Visio » pose le lien d’une nouvelle salle dans le canal, puis l’ouvre. Depuis la liste des canaux, « Réunion Visio » ouvre d’abord le canal.
- **Ne pas déranger.** Dans l’onglet Compte, « Ne pas déranger » coupe les bannières et les sons d’Alpaga sur ce téléphone pendant 30 min, 1 h, 2 h, jusqu’à demain 9 h, ou jusqu’à ce que vous l’arrêtiez. L’heure de fin est dite au choix de la durée ; la ligne devient « Arrêter » pour les reprendre avant la fin.
- **Sur Android,** le bouton Retour ferme la page ouverte, puis met Alpaga en arrière-plan sans le fermer.
- **Taille du texte.** Sur iPhone, le texte d’Alpaga suit le réglage « Taille du texte » de l’iPhone (Réglages › Accessibilité › Affichage et taille du texte), jusqu’à deux fois la taille normale. Sur Android, il suit de même la « Taille de la police » du téléphone (Paramètres › Affichage, ou Accessibilité), sans relancer Alpaga. La barre d’onglets du bas garde sa taille.

Quand le texte d’un lien ne montre pas le site où il mène, par exemple « Plan de migration », Alpaga vous montre ce site et l’adresse complète avant de l’ouvrir. Un appui long sur un lien montre son adresse sans l’ouvrir, et permet de la copier.

Touchez une image pour la voir en grand. Pincez-la, ou touchez-la deux fois, pour zoomer ; zoomée, elle se déplace du doigt. Pour la fermer, faites-la glisser vers le bas, ou touchez « Fermer ».

Sur Android, pour garder une image ou un fichier reçu, touchez « Partager » : dans l’image en grand, sur la carte du fichier, ou dans les actions du message (appui long). « Enregistrer dans Téléchargements » le range dans le dossier Téléchargements du téléphone. Un fichier bloqué par l’antivirus ne se garde pas. Sur iPhone, le partage viendra plus tard.

Sur Android, vous pouvez aussi partager vers Alpaga depuis une autre app : des photos, des fichiers, un lien ou un texte. Touchez « Partager » dans cette app, puis « Alpaga », et choisissez le canal ou la conversation. Rien ne part tout de suite : le contenu attend dans la zone de saisie, à la suite de ce que vous y aviez écrit, et vous l’envoyez vous-même. Vingt fichiers au plus par partage. Si vous n’êtes pas connecté, le partage attend votre connexion, une heure au plus. Sur iPhone, ce sera pour plus tard.

## Vos données

Ce qu’Alpaga garde sur votre appareil, et ce qu’il envoie aux serveurs de Tchap, est décrit dans [Données personnelles](donnees-personnelles.md).

## Signaler un problème

Décrivez le problème dans un ticket, sur le [dépôt d’Alpaga](https://github.com/SocialGouv-OpenSource/alpaga/issues). Ce dépôt est public : n’y mettez ni nom de collègue, ni nom de salon, ni capture de vrais messages.

Sur ordinateur, Alpaga garde un journal technique, le fichier `alpaga.log`, effacé à la déconnexion. Il contient les identifiants de vos canaux et de vos correspondants : ne le joignez jamais à un ticket du dépôt. Si l’équipe d’Alpaga vous le demande, envoyez-le-lui par un canal privé.
