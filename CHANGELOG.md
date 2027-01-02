# Notes de version

Ce qui change pour vous, agents, à chaque version d’Alpaga. Les versions se téléchargent sur le [site d’Alpaga](https://socialgouv-opensource.github.io/alpaga-website/).

<!--
Pour les contributeurs : aucune PR ne modifie ce fichier. Une PR qui change ce
que voient les agents le décrit pour eux, en une phrase simple et au
vouvoiement, dans sa description. RELEASE reprend cette phrase dans le commit
de fusion (ligne « Pour les agents : … »), puis, à chaque version, rassemble
ces lignes ici, sous le numéro et la date de la version. Ce texte sert aussi
de description à la version publiée.
-->

## À venir

## 0.4.39 — 2 janvier 2027

- **Menu au clic droit.** Sur ordinateur, un clic droit sur un message ouvre son menu à l’endroit du clic. Au clavier, Maj F10 l’ouvre sur le message choisi. Pas encore essayé dans l’application sous Windows ni sous Linux.
- **Rappels.** Un rappel dont vous avez manqué la bannière reste dans « Rappels » jusqu’à ce que vous l’ouvriez ou le retiriez, et « Reporter… » choisit une autre heure.
- **Faire un lien d’un texte.** Sélectionnez un texte dans la zone de saisie et collez une adresse web : le texte devient un lien vers elle.
- **Continuer une liste.** Dans la zone de saisie, au bout d’un élément, Maj + Entrée écrit la puce ou le numéro suivant, ou « > » dans une citation. Sur un élément vide, il l’efface et vous sortez de la liste. Si vous envoyez avec ⌘ ou Ctrl + Entrée, Entrée seule fait de même.
- **Copier un tableau.** Un tableau reçu se copie avec « Copier », pour le coller dans un tableur. Le collage dans un vrai Excel, Calc ou Grist n’a pas encore été essayé.
- **Description d’un canal.** Sur ordinateur, elle se lit en entier d’un clic, et ses adresses sont des liens.
- **Se déconnecter.** S’il vous reste un message programmé, Alpaga vous demande d’abord confirmation.
- **Mentions.** Un nom tapé sans le choisir dans la liste ne prévient plus personne, et « @room » écrit dans du code ou dans la réponse d’une notification ne prévient plus tout le canal. Les notifications reçues n’ont pas encore été vérifiées sur un vrai Tchap.
- **Après un message refusé.** Un message écrit pendant l’envoi du précédent ne reste plus bloqué derrière un message refusé. Pas encore essayé sur un vrai serveur.
- **Actions.** Une action écrite avec « /me » reste une action quand vous la modifiez. Pas encore vérifié dans l’application ni dans Tchap web.
- **Canal privé.** Dans une fenêtre étroite, l’avertissement « son nom sera lu ici » se lit en entier.
- **Accessibilité des messages programmés.** Après « Supprimer », un second appui sur Entrée n’envoie plus le message voisin.
  - Chaque bouton dit de quel message il s’agit, et la suppression est annoncée.
  - Une heure ou une date refusée dit pourquoi, sous le champ.
- **Version terminal.** Un message qui n’est pas parti se renvoie avec « r », ou se supprime avec Suppr. Le renvoi n’a pas encore été essayé sur un vrai serveur.
  - Quand une version plus récente est publiée, elle vous le dit et vous donne en quittant la commande pour l’installer.

## 0.4.38 — 2 janvier 2027

- **Liste des canaux au clavier.** La liste ne compte plus qu’un arrêt de Tab : ↑ et ↓ passent d’une ligne à l’autre, Début et Fin vont aux deux bouts, et Entrée ouvre le canal.
- **Zones de la fenêtre.** Sur ordinateur, F6 passe d’une zone à la suivante, et Maj F6 à la précédente : équipes, canaux, messages, zone de saisie et panneau de droite. Sur Mac, appuyez souvent sur fn en même temps.
- **Personnes.** La fiche d’une personne montre les canaux que vous avez en commun avec elle. Quand la liste est peut-être incomplète, « Compléter la liste » la demande au serveur.
- **Canaux du même nom.** Cités avec « # » dans un message, deux canaux du même nom gardent chacun leur lien.
- **Accessibilité.** Dans « Membres », après un rôle changé ou un retrait, le focus reste dans la liste et le changement est annoncé.
  - Quand vous ôtez une réaction ou retirez un signet au clavier, le focus reste à côté.
  - Créer, renommer, trier, déplacer ou supprimer une section de la liste des canaux est annoncé aux lecteurs d’écran.
  - Retirer un message enregistré, annuler un rappel, refuser une invitation ou choisir un emoji est aussi annoncé.
- **Version terminal.** Ctrl+S cherche dans le canal ouvert, et Tab étend la recherche à tous vos canaux.
  - Sur un message choisi, « + » permet de réagir avec n’importe quel emoji, cherché par son nom.
  - « f » enregistre un fichier reçu dans Téléchargements, après l’analyse antivirus. Pour une image ou un PDF seulement, Alpaga demande ensuite à votre ordinateur de l’ouvrir.
  - Un message que le serveur refuse après son envoi est annoncé en bas de l’écran, avec le nom du canal.
- **Message programmé.** Quand vous modifiez un message programmé qui est peut-être déjà parti, la zone de saisie vous le rappelle.
- **Répondre depuis la notification, sous Windows.** La bannière d’un nouveau message propose une zone de réponse, dans l’application installée. Cette nouveauté n’a pas encore été essayée sur un PC.
- **Deux personnes du même nom.** Citées dans un même message, elles sont maintenant prévenues toutes les deux.

## 0.4.37 — 2 janvier 2027

- **Envoi.** Quand le serveur refuse un message après l’avoir accepté, Alpaga vous le dit, avec le nom du canal, même si vous en avez changé.
  - Un message refusé par le serveur ne bloque plus les suivants. Vous pouvez le renvoyer ou le supprimer.
  - Sur ordinateur, l’horloge à côté d’« Envoyer » programme votre message pour plus tard. Alpaga doit être ouvert à l’heure choisie ; sinon le message ne part pas, et Alpaga vous prévient.
- **Saisie.** Tapez « # » et le début d’un nom pour citer un canal : Alpaga propose ceux de l’équipe ouverte d’abord, puis les autres, et le canal cité devient un lien. Citer un canal ne notifie personne.
- **Équipes.** Vous pouvez choisir l’ordre des équipes dans la colonne de gauche, en les glissant ou avec « Monter l’équipe » et « Descendre l’équipe » dans le menu de l’équipe. Le téléphone suit cet ordre.
- **Conversations privées.** « Masquer de la liste » retire une conversation sans la quitter : elle revient au message suivant, ou dès que vous l’ouvrez.
- **Canaux.** Si le serveur ne répond pas pendant la création d’un canal, un second essai ouvre le canal déjà créé au lieu d’en créer un deuxième.
- **Fils de discussion.** Une réponse lue dans un fil ouvert ne repasse plus en non lue quand l’horloge de l’ordinateur retarde.
- **Accessibilité.** Quand vous supprimez un de vos messages au clavier, le focus reste sur ce message.
  - Sous Windows, dans « Emoji », la grille n’est donnée aux lecteurs d’écran qu’une seconde après son affichage. Dans « Aller à… » et « Transférer le message », la ligne choisie suit le résultat sur lequel se pose le lecteur d’écran. Nous ne savons pas encore si cela règle la saisie avec le Narrateur.
- **Android.** Un tiroir ou une fenêtre rouvert aussitôt après sa fermeture se ferme de nouveau avec le bouton Retour, sans mettre Alpaga en arrière-plan.
- **Version terminal.** Les messages s’affichent avec leur mise en forme : gras, listes, citations, code et tableaux.
  - Un canal signale le fil qui a de nouvelles réponses.
  - Ctrl+G ouvre le canal non lu suivant, Ctrl+T revient au canal précédent.

## 0.4.36 — 2 janvier 2027

- **Canaux.** Vous pouvez créer un forum depuis « Nouveau canal ». Les agents de Tchap peuvent le trouver, le rejoindre sans invitation et lire tous ses messages ; sur le serveur Intradef, seuls les agents de ce serveur le peuvent. Un forum n’est pas chiffré : n’y écrivez rien de confidentiel.
- **Saisie.** Vous pouvez coller un tableau de tableur ou un texte mis en forme, et garder sa mise en forme. Pour coller le texte seul, faites Ctrl Maj V, ou ⌘ ⇧ V sur Mac.
  - Une liste à plusieurs niveaux, collée depuis Word par exemple, garde ses niveaux.
  - Tapez « @ » et au moins deux lettres pour citer aussi une personne que vous connaissez et qui n’est pas dans le canal. Alpaga vous dit qu’elle ne recevra pas de notification, et vous propose de l’inviter si vous en avez le droit.
- **Recherche.** Dans le panneau de recherche, « Fichiers » trouve un fichier par un mot de son nom ou de sa légende, dans tous vos canaux. Un clic vous mène au message qui le porte. Au téléphone, la recherche ne porte que sur les messages chargés sur l’appareil.
- **Connexion.** Seulement sur un poste réglé pour un autre serveur que Tchap : l’écran « Autre serveur » propose aussi « Se connecter par le navigateur ». Rien ne change pour Tchap.
- **Fils de discussion.** Un fil que vous venez de lire ne reste plus marqué non lu quand l’horloge de l’ordinateur retarde.
- **Accessibilité.** Dans « Réunion Visio », Alpaga attend un moment avant d’annoncer le résultat de la recherche aux lecteurs d’écran, pour laisser finir l’annonce précédente.
- **Version terminal.** Un message reçu garde ses tabulations et le retrait de ses lignes.
  - Dans iTerm2, WezTerm, Ghostty, kitty et foot, Alpaga demande au terminal une notification du système quand on vous mentionne, sans le texte du message.

## 0.4.35 — 2 janvier 2027

- **Mise à jour sur Mac.** Si Alpaga reste figé après « Installer et redémarrer », forcez-le à quitter, puis rouvrez-le : la nouvelle version est déjà installée. Cette version change la façon dont Alpaga se relance. La mise à jour qui l’installe peut encore se figer ; nous saurons à la suivante si le blocage a disparu.
- **Fils de discussion.** Vous pouvez suivre un fil sans y écrire, ou cesser de le suivre, sur ordinateur comme au téléphone. Le choix est gardé avec votre compte.
  - « Tous les fils » n’attend plus que vous ouvriez vos canaux : il montre les 20 fils les plus récemment actifs de chaque canal de l’équipe ouverte.
- **Messages.** « @room » dans un canal d’au moins 20 membres vous demande confirmation avant de prévenir tout le monde.
- **Affichage.** Dans « Brouillons », « Enregistrés » et « Rappels », un nom long ne passe plus sous le bouton de droite.
  - Un clic sur la poignée d’un panneau, sans glisser, ne fait plus oublier la largeur que vous aviez choisie.
  - Au téléphone, la ligne « … écrit » ne cache plus le dernier message.
- **Accessibilité sous Windows.** Dans « Aller à… », « Transférer le message » et « Emoji », le champ est devenu un simple champ de texte, et le résultat choisi est annoncé avec son rang. Avec le Narrateur, la saisie passe maintenant dans « Aller à… » et « Transférer le message », mais elle se bloque après deux ouvertures de « Emoji » : écrivez alors une lettre dans la zone de saisie du canal pour la débloquer. La correction est en cours (constat du 2 janvier).
- **Version terminal.** « N » dans la liste crée un canal.
  - Un message envoyé depuis un appareil non vérifié est signalé.
  - Une tabulation collée s’affiche.

## 0.4.34 — 1er janvier 2027

- **Fils de discussion.** Sur ordinateur, le fil ouvert à droite reste affiché quand vous changez de canal : il se ferme par sa croix, ou quand vous ouvrez un autre fil ou un autre panneau.
  - « Fils de discussion » ne montre plus que les fils de l’équipe ouverte et de vos conversations privées ; un point signale les fils qui attendent dans une autre équipe.
- **Messages.** Sur ordinateur, « Nouveau message » vous permet d’écrire à plusieurs personnes à la fois : Alpaga crée un canal chiffré avec elles, et le rouvre la fois suivante.
  - Sous un lien vers un message, vous voyez qui l’a écrit, dans quel canal, et le début de son texte. Un clic vous y mène.
  - Un message chiffré par un appareil que son propriétaire n’a pas vérifié porte une marque grise, sur ordinateur comme au téléphone.
  - Quand une personne lit plus loin dans un canal, sa pastille « Lu par » descend jusqu’au nouveau message.
- **Liste des canaux.** Sur ordinateur, sa largeur se règle : glissez sa limite avec la conversation, ou utilisez « Rétrécir » et « Élargir » dans « Apparence ». Un double clic rend la largeur de départ.
- **Notifications.** « Me prévenir seulement à ces heures », dans « Notifications », limite les bannières et le son aux jours et aux heures que vous choisissez. Le réglage est éteint par défaut.
- **Images.** Sur ordinateur, une flèche sous chaque image la replie, et « Replier les images », dans « Apparence », les replie toutes.
- **Brouillons.** Quand le serveur est lent, le brouillon d’un premier message à quelqu’un ne retarde plus l’enregistrement de vos autres brouillons.
- **Version terminal.** Alpaga rouvre l’équipe et le canal où vous étiez. Ctrl+J passe à la ligne, pour écrire un message de plusieurs lignes. Un message commencé s’enregistre pendant la frappe, au plus tard deux secondes après un changement.

## 0.4.33 — 1er janvier 2027

- **Fils de discussion.** « Mes fils » se remplit sans que vous ayez à ouvrir vos canaux un à un : Alpaga y cherche parmi les 100 fils les plus récents de chaque canal.
  - Sur ordinateur comme au téléphone, un petit point signale un canal où un fil auquel vous n’avez pas participé a reçu de nouvelles réponses.
  - Sur ordinateur, « Voir dans le canal », en haut d’un fil, ouvre le canal sur le message qui a lancé ce fil.
- **Images.** Une image ouverte en grand se voit en entier, même plus haute que la fenêtre, sur ordinateur comme au téléphone. Sur Mac, les boutons de la fenêtre ne recouvrent plus le nom du fichier.
- **Brouillons.** Le premier message d’une nouvelle conversation directe est gardé si Alpaga se ferme avant l’envoi : vous le retrouvez dans « Brouillons ».
- **Recherche.** Sous Windows, avec le Narrateur, Échap ferme « Aller à ou rechercher » (Ctrl K) au premier appui. La saisie y reste bloquée : la correction est en cours.
- **Longs canaux.** Dans un canal dont vous avez remonté l’historique, les nouveaux messages s’affichent plus vite.
- **En cas d’erreur.** Si une partie d’Alpaga rencontre une erreur, le reste continue de fonctionner, et « Réessayer » la réaffiche.
- **Version terminal.** Choisissez un message, puis « o » ouvre son lien, « c » copie son texte et « l » copie le lien vers ce message.
  - Vous pouvez corriger un mot au milieu de votre message, avec les flèches gauche et droite.
  - « Fils » ne montre que les fils de l’équipe ouverte et de vos conversations privées ; avec Tab, vous passez à l’équipe suivante.
  - Vos messages arrivent dans l’ordre où vous les envoyez, et un message refusé revient dans la saisie.
  - Une phrase vous prévient quand la connexion est coupée et que les nouveaux messages n’arrivent plus.

## 0.4.32 — 31 décembre 2026

- **Vérifier un appareil.** Quand vous lancez une vérification depuis un autre de vos appareils, Alpaga vous la montre. Vous l’acceptez ou la refusez, puis vous comparez les emojis.
- **Votre rôle dans un canal.** Si votre rôle change pendant que vous êtes dans un canal, Alpaga en tient compte tout de suite pour épingler, supprimer un message ou gérer les membres. Si le serveur refuse un changement dans « Membres », Alpaga vous le dit même si vous avez fermé le panneau.
- **Réunion Visio.** La fenêtre vérifie d’abord si le canal a déjà une salle, avant de vous proposer d’en lancer une. Les lecteurs d’écran annoncent la recherche et son résultat.
- **Téléphone.** Les actions d’un message proposent « Épingler au canal », et la feuille du canal a « Messages épinglés ».
  - La feuille du canal propose aussi de rejoindre la réunion Visio du canal, ou d’en lancer une.
  - L’onglet « Compte » a la liste de vos brouillons.
  - Quand vous touchez un message dans « Messages enregistrés » ou « Rappels », son canal s’affiche directement.
- **Linux.** Le composant qui relie Alpaga à votre bureau passe à sa version corrigée.

## 0.4.30 — 28 décembre 2026

- **Envoi des messages.** Vos messages arrivent dans l’ordre où vous les envoyez, même quand le premier contient un lien avec aperçu. Si un message est refusé, son texte revient sans effacer ce que vous avez commencé à écrire. Si un envoi prend du temps, « Envoi en cours… » s’affiche près de la zone de saisie.
  - Si Alpaga se ferme pendant « Envoi en cours… », le texte de votre message vous attend au retour dans la zone de saisie.
  - Un message envoyé avec « /msg » part toujours à la personne nommée, sans toucher à ce que vous prépariez dans sa conversation.
- **Vitesse de lecture.** Un bouton permet d’écouter les messages vocaux et les sons plus vite, à 1,5× ou 2×.
- **Pendant une panne.** Si le serveur ne répond pas quand vous allez à un message ou à une date, Alpaga vous le dit en moins d’une demi-minute, et vos autres canaux continuent de s’ouvrir.
- **Non-lus.** Quitter un canal au moment où le message visé s’affiche n’empêche plus ses messages d’être marqués comme lus à votre visite suivante.
- **Retour dans un canal.** « … écrit » n’affiche plus une personne qui a cessé d’écrire pendant votre absence.
- **Après une déconnexion.** Le bandeau « Sortie de veille » ne reste plus affiché quand vous vous reconnectez.
- **Téléphone.** Les actions d’un message proposent « Copier le lien » et « Marquer comme non lu ».
  - « Ne pas déranger » est dans l’onglet « Compte ».
- **Version terminal.** La touche « i », dans la liste des canaux, permet d’inviter quelqu’un dans un canal.

## 0.4.29 — 28 décembre 2026

- **Trouver une personne.** Les personnes que vous connaissez s’affichent en premier, sans attendre l’annuaire de Tchap. « Inviter des personnes » vous en propose avant même que vous tapiez un nom.
- **Connexion et lancement.** À la première connexion, l’écran qui demande votre clé de récupération s’affiche directement. Quand le serveur Tchap ne répond pas, Alpaga s’ouvre en quelques secondes, avec votre nom et votre photo. Si le serveur ne répond pas quand vous saisissez votre clé de récupération, Alpaga vous le dit au lieu d’annoncer une clé incorrecte.
- **Sons et vidéos.** Les sons et les messages vocaux ont un nouveau lecteur, plus lisible, qui s’utilise entièrement au clavier et permet partout de couper le son. Les vidéos ont le même, avec le plein écran sur ordinateur et sur iPhone.
- **« Général » en tête.** Dans la liste des canaux, « Projet / Général » vient en tête des canaux du projet, juste après « Projet ».
- **Serveur lent.** Vous pouvez ouvrir et changer de canal même quand le serveur tarde à répondre. Un canal ou un fil quitté pendant son chargement ne revient plus s’afficher. Un message qui n’a pas pu s’afficher à cause d’une coupure reste accessible, sans relancer Alpaga.
- **Se déconnecter.** La déconnexion aboutit même quand le serveur Tchap ne répond pas : votre session s’efface de l’appareil en quelques secondes, et l’écran de connexion vous dit s’il reste quelque chose à faire.
- **Bandeau de panne.** Il reste affiché jusqu’au vrai retour du serveur, sans disparaître puis revenir.
- **Non-lus.** Après le choix « mentions seules », un message ordinaire ne fait plus revenir le point. Sur téléphone, un canal que vous avez marqué non lu redevient lu quand vous y revenez.
- **Grand texte et fenêtre étroite.** Sur téléphone, avec un texte agrandi, les boutons se lisent en entier. Sur ordinateur, les sous-titres des volets et les thèmes de la fenêtre « Apparence » ne sont plus coupés, et la recherche d’un canal reste lisible dans une fenêtre très étroite.
- **Mises à jour.** Alpaga ne propose plus une mise à jour que le macOS de votre poste ne peut pas ouvrir.
- **Version terminal.** « Général » vient aussi en tête de son groupe. La touche « o » montre les fichiers d’un canal : vous pouvez en télécharger un ou aller à son message. Ctrl+E montre les messages épinglés d’un canal.

## 0.4.28 — 28 décembre 2026

- **Serveur en panne.** Quand le serveur Tchap est en panne, Alpaga s’ouvre quand même : vous relisez les messages déjà reçus, et les nouveaux arrivent au retour du serveur. Si c’est votre appareil qui n’a plus de réseau, Alpaga vous le dit.
- **Mac.** Alpaga demande maintenant macOS 13 ou une version plus récente. Sur macOS 13.0 à 13.2, téléchargez de nouveau Alpaga depuis son site : la mise à jour automatique ne s’y fait pas. Sur macOS 11 ou 12, n’installez pas cette version : elle ne s’y ouvre pas.
  - Vous pouvez couper le son d’un enregistrement pendant que vous l’écoutez.
- **Ordinateur.** Alpaga se rouvre sur le canal que vous aviez ouvert, même après une mise à jour. Un canal ouvert au lancement n’est plus marqué comme lu tant que vous ne l’avez pas sous les yeux.
  - Sous Windows, quand Alpaga s’ouvre seule à l’ouverture de session, elle ne prend plus le clavier à l’application que vous utilisez.
- **Téléphone.** Glissez un message vers la droite pour y répondre en le citant.
  - Sur iPhone, glissez le doigt depuis le bord gauche de l’écran pour revenir en arrière.
  - Les fenêtres longues, comme « Apparence » ou « Mon compte », défilent jusqu’en bas.
- **Retrouver un message.** Ouvrir un ancien message depuis la recherche ou un lien vous y mène aussi dans un canal dont vous aviez déjà remonté l’historique.
  - Dans « Enregistrés » et « Rappels », choisir un message vous y mène directement, même au clavier.
  - Fermer « Brouillons », « Mentions », « Enregistrés » ou « Rappels » ne fait plus remonter la liste des canaux.
  - Dans « Filtrer les membres », les noms qui correspondent viennent d’abord. Quelques lettres d’un nom d’organisation ne gardent plus toute la liste.
- **Grand texte.** Le bouton « Envoyer » et les autres boutons de la zone de saisie restent visibles. Sur ordinateur, les boutons des fenêtres et les sous-titres des volets ne sont plus coupés. Sur téléphone, les menus, les liens vers les fils et les noms de canaux se lisent en entier.
- **Noms longs.** Les noms de fichiers, de canaux et de personnes se lisent en entier quand vous joignez un fichier, transférez un message ou invitez quelqu’un.
- **Taille du texte.** Sous Windows et Linux, Ctrl et la touche « à 0 » d’un clavier français remettent la taille normale. Le zoom au pavé tactile ne s’emballe plus. Sur Mac, ⌘ + agrandit le texte, comme ⌘ =.
- **Connexion.** Après un court moment sans rien faire, une action risque moins d’échouer. Sur l’écran de connexion, vous vous connectez bien au serveur affiché dans la liste.
- **Image en grand.** Ses raccourcis figurent maintenant dans la fenêtre « Raccourcis clavier ». Quand vous zoomez au clavier, aux boutons ou d’un double clic, les lecteurs d’écran annoncent le niveau de zoom.
- **Lecteurs d’écran.** Au lancement, « Chargement de vos salons… » est annoncé si l’attente dure. La liste de « Aller à… » est annoncée avec son nom, et votre signature mail n’est plus lue comme un tableau. Une recherche sans résultat et l’essai de notification sont annoncés.
- **Champs de saisie.** Laissez la souris sur un champ de recherche ou de filtre : son nom s’affiche, même quand vous avez commencé à taper.
- **Version terminal.** Avec « t » sur un message, vous pouvez le transférer dans un canal ou une conversation. « Lu par … », à côté du nom de l’auteur, vous dit qui a lu un message.

## 0.4.27 — 26 décembre 2026

- **Mises à jour.** Dès la prochaine mise à jour, le bouton « Nouveautés » vous montrera ce qu’elle change, avant de l’installer.
- **Réponses.** Dans une réponse, une première ligne tapée comme « > <3 merci » n’est plus effacée. Transférer une réponse, ou la copier au téléphone, ne reprend plus par erreur le message cité.
- **Messages.** L’affichage des messages très longs est plus régulier.
- **Linux.** Rouverte depuis son icône, une notification ou un lien, la fenêtre d’Alpaga passe devant les autres.
- **Téléphone.** La liste des équipes a une croix pour la refermer sans changer d’équipe.
- **Version terminal.** PgPréc et PgSuiv avancent d’une page dans un canal ou un fil, et chargent la suite s’il le faut.

## 0.4.26 — 23 décembre 2026

- **Mac.** ⌃⌘F passe en plein écran et en sort, comme dans les autres apps. Les boutons de la fenêtre sont alignés avec le reste de la barre du haut.
- **Téléphone.** Si Alpaga se ferme plusieurs fois de suite à l’ouverture, il attend votre choix avant de charger vos conversations, et propose de se mettre à jour. Vos messages ne sont pas perdus.
- **Version terminal.** Un résultat de recherche ou une mention ouvre le canal sur le message trouvé, même ancien ; Ctrl+D ramène aux derniers messages. « a » sur un message permet d’y répondre en le citant. Si votre réglage « Ignorer les mentions @room » n’a pas pu être gardé, Alpaga vous le dit.

## 0.4.25 — 23 décembre 2026

- **Ouverture.** Si Alpaga se ferme plusieurs fois de suite à l’ouverture, il attend votre choix avant de charger vos conversations, et propose de se mettre à jour. Vos messages ne sont pas perdus.
- **Appels de groupe.** Quand un appel de groupe est en cours dans un de vos canaux, Alpaga l’affiche dans la liste et en haut du canal, sur ordinateur, et vous propose de le rejoindre dans Tchap web.
- **Mentions.** En tapant « @ », vous trouvez aussi les personnes invitées dans le canal qui n’ont pas encore accepté. Elles ne sont prévenues qu’une fois entrées.
- **Invitations.** Une invitation refusée ne reste plus affichée après avoir fermé puis rouvert Alpaga.
- **Notifications.** Si votre réglage « Ignorer les mentions @room » n’a pas pu être gardé en changeant le niveau de notification d’un canal, Alpaga vous le dit.
- **Version terminal.** « alpaga-tui --version » et l’aide (« ? ») donnent le numéro de la version installée.

## 0.4.24 — 23 décembre 2026 (non publiée)

- Ses nouveautés sont dans la 0.4.25.

## 0.4.23 — 23 décembre 2026

Cette version corrige surtout la stabilité et la sécurité : installez-la sans attendre, sur tous vos appareils.

Si Alpaga se ferme dès son ouverture, téléchargez cette version sur le site et installez-la par-dessus l’ancienne, sans désinstaller ni rien effacer. Sur iPhone, passez par TestFlight.

- **Canaux.** Un canal remplacé par une nouvelle version n’apparaît plus en double. Si vous ouvrez l’ancien, Alpaga vous conduit au nouveau.
- **Notifications.** Le texte d’une notification s’affiche sans les marques de mise en forme.

## 0.4.22 — 23 décembre 2026

Cette version améliore aussi la stabilité et la sécurité : installez-la dès que possible.

- **Canaux.** Quitter un canal ne vous fait plus quitter son ancienne version.
- **Messages.** Alpaga limite la mise en forme qu’il lit dans un message reçu : un message démesuré ne le ralentit plus. L’aperçu d’un message cité s’affiche sans les marques « ** » et « _ ».
- **Vérification par emojis.** La demande parvient aussi à un appareil ajouté juste avant, et Alpaga vous dit quand aucun de vos appareils ne peut la recevoir. « Annuler » l’arrête vraiment, y compris sur votre autre appareil.
- **Recherche.** Sous Windows, les mots que Windows avait pu garder de vos recherches sont effacés au premier lancement. Vous restez connecté, et vos réglages ne changent pas.

## 0.4.21 — 23 décembre 2026

- **Partager vers Alpaga.** Sur Android, envoyez une photo, un fichier ou un lien depuis une autre app : choisissez Alpaga, puis le canal. Rien ne part avant que vous n’appuyiez sur « Envoyer ».
- **Canaux.** Un canal quitté depuis Tchap ou un autre appareil ne reste plus dans la liste après une longue absence. Si le canal ouvert disparaît, Alpaga dit pourquoi. Dans « Quitter le canal », les boutons ne bougent plus quand un avertissement s’affiche.
- **Équipes.** Sur le téléphone aussi, une invitation à une équipe s’affiche sous « Invitations » : touchez-la pour rejoindre l’équipe ou refuser.
- **Recherche.** Sous Windows, la petite fenêtre de suggestions ne s’ouvre plus sous le champ, et les mots que vous tapez ne sont plus gardés par Windows.
- **Version terminal.** Tapez « @ » et choisissez une personne du canal pour la mentionner : elle est maintenant prévenue. « x » permet de quitter un canal, après une confirmation.

## 0.4.20 — 23 décembre 2026

- **Messages cités.** Quand on revient dans un canal, ou après un saut à une date, un message cité ne reste plus bloqué sur « Recherche du message cité… ». En affichage compact, la citation, le code et les listes ne recouvrent plus le nom de l’auteur.
- **Équipes.** Une invitation à une équipe s’affiche maintenant sous « Invitations » : cliquez-la pour rejoindre l’équipe ou refuser. Sur ordinateur et dans la version terminal pour l’instant.
- **Apparence.** « Contraste » permet de renforcer les textes, les traits et les bords d’Alpaga, sans changer le réglage de votre appareil.
- **Recherche.** Elle ne dit plus « Indexation en cours » à chaque lancement, une fois votre historique indexé.
- **Emoji.** Le sélecteur s’ouvre plus vite, et ne fige plus Alpaga sur les ordinateurs lents.
- **Images.** Une image que le serveur refuse ne reste plus en chargement pendant de longues minutes.
- **Téléphone.** Sur Android, le trombone permet aussi de prendre une photo ou d’en choisir une.
- **Version terminal.** Ctrl+P crée un sondage et « c » clôt le vôtre. « t » montre aux autres quand vous écrivez ; c’est coupé au départ.

## 0.4.19 — 23 décembre 2026

- **Recherche.** Sur Mac et Linux, la recherche retrouve des messages anciens qui manquaient dans certains canaux. La remise en état se fait seule, au premier lancement.
- **Barre latérale.** Pour mettre un canal en favori ou en basse priorité, glissez-le sur la section, même quand elle est vide : elle s’affiche le temps du geste.
- **Messages.** Un message modifié le dit toujours, même quand il suit un autre message de la même personne. Sur Mac, « Confirmer la clôture » d’un sondage s’annule dès que vous cliquez ailleurs.
- **Téléphone.** Après une déconnexion, Alpaga se rouvre sur la liste de vos canaux. Un message supprimé ne propose plus d’actions. Sur Android, le texte suit la taille de police du téléphone sans déformer les avatars ni les onglets, et Alpaga ne se recharge plus quand vous la changez.
- **Accessibilité.** Avec un lecteur d’écran, un canal ou un fil qui ne se charge pas est annoncé tout de suite. Sur téléphone, VoiceOver et TalkBack disent le résultat de vos actions, comme « Tout marquer comme lu » ou un rappel programmé.
- **Version terminal.** Vous pouvez maintenant modifier et supprimer vos messages, joindre un fichier et enregistrer une pièce jointe, voter à un sondage, rejoindre un canal de l’équipe et répondre à une invitation. Un message commencé reste dans son canal, même après fermeture. Une mention fait sonner le terminal. Les rappels, les messages enregistrés, les membres et les notifications d’un canal y sont aussi. Dans la liste des canaux, « ? » montre toutes les touches.

## 0.4.18 — 23 décembre 2026

- **L’app Mac est signée et contrôlée par Apple.** Alpaga s’ouvre dès l’installation, sans passer par « Ouvrir quand même ». Après cette mise à jour, macOS peut vous redemander l’accès au trousseau : choisissez « Toujours autoriser ».

## 0.4.17 — 23 décembre 2026

- **Messages vocaux.** Sur Mac, cliquez sur le micro de la zone de saisie pour enregistrer un message vocal. Réécoutez-le, puis envoyez-le.
- **Ignorer une personne.** Sur sa fiche (un clic sur son nom), « Ignorer cette personne… » masque ses messages et ses invitations, dans Alpaga comme dans Tchap. « Mon compte », puis « Personnes ignorées », permet de revenir en arrière.
- **Répondre depuis une notification.** Sur Mac, « Répondre » envoie une réponse sans ouvrir Alpaga, dans le canal ou dans le fil du message. Les notifications d’un canal quittent aussi le centre de notifications quand vous l’avez lu.
- **Messages.** Un message très long se replie, avec « Afficher plus ». Un clic sur « (modifié) » montre les versions successives d’un message. Un bloc de code qui annonce son langage est coloré.
- **Dates.** Le jour reste visible en haut de la conversation pendant le défilement. Un clic sur le jour, ou `/date`, mène à une autre date du canal.
- **Apparence.** Au choix : un affichage compact des messages, une conversation centrée ou en pleine largeur, et les noms des auteurs en couleur. Le sélecteur d’emoji propose la couleur de peau, et la retient.
- **Barre latérale.** Glissez un canal sur une section pour l’y ranger ; au clavier, « Ranger dans ».
- **Téléphone.** Les actions d’un message proposent « Signaler… » et « Me le rappeler… ». Vous pouvez aussi créer un sondage et retrouver la liste de vos rappels. Sur iPhone, le texte suit la taille choisie dans les Réglages.
- **Recherche.** Une recherche ne reste plus vide parce qu’un seul de ses résultats n’a pas pu être relu.
- **Accessibilité.** Alpaga suit le contraste élevé de Windows et « Augmenter le contraste » du Mac et de l’iPhone. Dans l’image en grand, les flèches du clavier déplacent l’image zoomée.
- **Linux.** Un clic sur l’icône ouvre ou range la fenêtre, et le menu s’ouvre au clic droit. Alpaga joue lui-même le son de ses notifications, réglable. Avec le paquet `.deb`, « À propos d’Alpaga » renvoie au site pour les mises à jour.
- **Position.** La précision d’une position partagée s’affiche correctement (« à 30 m près »).
- **Sécurité.** La fenêtre d’Alpaga refuse par défaut le micro, la caméra et le partage d’écran. Le micro ne s’ouvre que le temps d’enregistrer un message vocal, à votre demande.

## 0.4.15 — 22 décembre 2026

- **Sécurité.** La bibliothèque Matrix passe en 0.20.1, qui corrige six failles du chiffrement et de la vérification des sessions, dont des messages qui pouvaient partir en clair dans un salon chiffré tout juste créé. Mettez à jour.
- **Signaler.** « Signaler… », dans le menu « Plus d’actions » d’un message, prévient l’équipe de modération de Tchap (message choquant, hameçonnage), avec un motif si vous le souhaitez.
- **Position.** Une position partagée depuis Tchap s’affiche dans le message, avec un lien vers une carte.
- **Visio.** Pour lancer une visio depuis un canal, cliquez sur « Visio » dans son en-tête puis « Lancer une visio », ou envoyez `/visio` : le lien d’une nouvelle salle Visio est posé dans la conversation.
- **Première connexion.** Sur Mac et Linux, la première connexion d’un compte qui a beaucoup de canaux n’échoue plus par manque de fichiers ouverts.

## 0.4.14 — 22 décembre 2026

- **Linux.** Alpaga ne gèle plus pendant la saisie sur les ordinateurs à carte graphique NVIDIA. La fenêtre se figeait après quelques phrases tapées, jusqu’au redémarrage de l’app.
- **Mots-clés.** Dans « Notifications », la liste « Mots-clés » permet de suivre un mot (un projet, une astreinte) : un message qui le contient vous prévient comme une mention, dans Alpaga et dans Tchap.
- **Sons et vidéos.** Les messages vocaux et les vidéos s’écoutent et se regardent dans la conversation, avec « Écouter » ou « Regarder ».
- **Blocs de code.** Un bouton « Copier » sur chaque bloc de code.
- **Démarrage.** Au lancement, Alpaga affiche la liste et le canal ouvert avant de compléter son index de recherche.
- **Non lu.** Un canal marqué comme non lu le reste quand on passe aussitôt à un autre canal.

## 0.4.13 — 22 décembre 2026

- **Commandes « / ».** Tapez « / » dans la zone de saisie : Alpaga propose ses commandes, comme Mattermost. Une commande inconnue ou impossible ne part pas : la raison s’affiche, et votre texte reste.
- **Démarrage.** Les règles d’accès des salons sont gardées sur l’appareil : au lancement, Alpaga fait beaucoup moins de requêtes au serveur.
- **Accessibilité.** Les vues Mentions, Enregistrés, Brouillons et Rappels annoncent qu’elles sont ouvertes. Après une suppression, le focus passe à l’entrée voisine. ⌥ clic (Alt clic sous Windows et Linux) figure dans la liste des raccourcis.
- **Windows.** Les installateurs des mises à jour précédentes ne s’accumulent plus dans le dossier temporaire.
- **À propos.** La case « Recevoir les versions de test » disparaît : chaque version publiée est stable, et Alpaga vous propose toujours la dernière.

## 0.4.12 — 21 décembre 2026

- **Liste des salons.** Les salons qui ont des messages à lire passent tout en haut de la liste, au-dessus des Favoris. Pour revenir à l’ancien classement, décochez « Regrouper les non-lus en tête » dans les Préférences.
- **Non lu.** « Marquer comme non lu » n’est plus annulé quand un message vient d’arriver dans le canal.
- **Envoi.** Un message en cours d’envoi ne bouge plus : il reste simplement plus pâle jusqu’à ce qu’il soit parti.
- **Dans le terminal (aperçu).** alpaga-tui s’installe en une ligne, sur Mac Apple Silicon et sous Linux : `curl -fsSL https://raw.githubusercontent.com/SocialGouv-OpenSource/alpaga/main/tui/installer.sh | sh`. La connexion revient d’elle-même dans le terminal, sans lien à copier.

## 0.4.11 — 21 décembre 2026

- **Mac.** Alpaga s’ouvre de nouveau sur Mac. Depuis la 0.4.7, l’app installée ou mise à jour refusait de s’ouvrir (« L’application ne peut pas être ouverte »). Si c’est votre cas, réinstallez Alpaga depuis le site : la mise à jour automatique ne peut pas le faire à votre place.
- **Raccourcis.** De nouveaux raccourcis, comme dans Mattermost. Maj ↑ pour répondre dans le fil du dernier message, ⌘[ et ⌘] pour revenir au canal d’avant, ⌘. pour le panneau de droite, ⌘⇧L pour la zone de saisie. « +:+1: » envoyé seul réagit au dernier message.
- **Non lu.** Sur un message, « Marquer comme non lu », dans le menu ⋯ ou par ⌥ clic (Alt clic sous Windows et Linux) : le canal repasse en gras, et la ligne « Nouveaux messages » se pose au-dessus de ce message.
- **Linux.** Le paquet .deb installe aussi desktop-file-utils, nécessaire au retour de la connexion dans Alpaga.

## 0.4.10 — 20 décembre 2026

- **Recherche.** Sur ordinateur, la recherche trouve aussi les messages anciens, environ trois mois d’historique, salons chiffrés compris, même dans les canaux pas ouverts depuis le lancement. Le premier lancement indexe l’historique en tâche de fond pendant quelques minutes. Après avoir choisi une personne, un canal ou un jour dans les suggestions, on continue d’écrire sans recliquer dans le champ.
- **Recherche sous Windows.** Alpaga ne recrée plus son index de recherche en boucle. En attendant une correction de la bibliothèque Matrix, la recherche y porte sur les messages de la séance, et le panneau de recherche l’indique.
- **Sondages.** Vous pouvez créer un sondage et le clore.
- **Liste des salons.** Avec beaucoup de salons, Alpaga travaille moins à chaque message reçu (processeur, batterie), et la liste suit plus vite.

## 0.4.9 — 20 décembre 2026

Testeurs Windows : à partir de cette version, les mises à jour automatiques s’installent sans échec. Jusqu’à la 0.4.8, l’installateur pouvait renoncer pendant qu’Alpaga se fermait encore, et vous laisser sans Alpaga.

- **Mises à jour sous Windows.** L’installateur attend la fin d’Alpaga avant de s’installer, et relance l’ancienne version si l’installation échoue malgré tout.
- **Raccourcis clavier.** Sur Mac, « Raccourcis clavier » (⌘/) est dans le menu Aide.
- **Alpaga dans le terminal (aperçu).** `alpaga-tui`, pour Mac et Linux : connexion, canaux, lecture et envoi, vérification de l’appareil.

## 0.4.8 — 20 décembre 2026

À essayer sur Mac : fermez le capot puis rouvrez-le, et passez du Wi-Fi au partage de connexion. Alpaga doit reprendre sa synchronisation tout de suite, sans attendre.

- **Reprise.** Sur ordinateur, la synchronisation repart dès la sortie de veille et au changement de réseau. La page montre « Mise à jour des messages… » jusqu’à la réponse du serveur, et les mentions et messages directs reçus pendant la veille ont leur bannière : trois au plus, puis une qui compte les autres.
- **Menus du Mac.** La barre des menus est en français, avec les raccourcis habituels : Réglages… ⌘,, taille du texte ⌘= ⌘- ⌘0, Aller à… ⌘K, Rechercher ⌘F. « Découvrir Alpaga » est dans le menu Aide.
- **Fichiers d’un canal.** « Fichiers du canal », dans le menu du canal, ouvre à droite les fichiers de l’historique de l’appareil, les plus récents d’abord, avec les filtres Tout, Images et Documents. Au téléphone, la feuille du canal les ouvre aussi, avec Enregistrer dans Téléchargements (Android) et Partager.
- **Brouillons.** Un crayon marque dans la liste les canaux qui ont un brouillon.
- **Mentions récentes.** L’historique reprend aussi les notifications du serveur.

## 0.4.7 — 20 décembre 2026

Première version reçue par la mise à jour automatique : si vous avez installé la 0.4.6, Alpaga vous la propose de lui-même.

- **Mentions récentes.** Alpaga garde, chiffré sur votre appareil, le journal des messages où l’on vous a mentionné, pour les retrouver (⌘⇧M).
- **Barre latérale.** Un réglage regroupe les canaux non lus en tête de la liste.
- **Accessibilité.** Le lecteur d’écran annonce à quel message vous répondez, ou que vous modifiez un message, quand vous arrivez dans la zone de saisie.

## 0.4.6 — 20 décembre 2026

Les versions arrivent maintenant toutes seules : à partir de cette version, Alpaga installe lui-même les suivantes, sur Mac, sous Windows et en AppImage.

- **Mises à jour.** Le bandeau qui annonce une nouvelle version est violet, couleur d’information, et le pourcentage d’installation se voit sans être lu à voix haute à chaque pas.
- **Répondre en citant.** Vous pouvez répondre à un message en le citant, comme dans Tchap, et Tchap affiche la citation.
- **Transférer un message.** « Transférer… » dans le menu d’un message l’envoie tel quel vers un autre canal ou une conversation, avec recherche de la destination. Un fichier chiffré ne part que vers un salon chiffré.
- **Sondages.** Vous voyez les sondages reçus, vous votez et vous changez votre vote.
- **Ne pas déranger.** Dans le menu du compte, il coupe les bannières et les sons pendant 30 min, 1 h, 2 h, jusqu’à demain 9 h, ou jusqu’à ce que vous l’arrêtiez.
- **Premier lancement.** Sur ordinateur, un accueil en trois écrans aide à trouver ses repères. « Découvrir Alpaga », dans le menu du compte, le rouvre.
- **Aperçus de liens.** Ceux de service-public.gouv.fr s’affichent, et un aperçu retiré se remet d’un clic.
- **Non lu.** Un canal marqué non lu depuis la liste redevient lu dès que vous l’ouvrez.
- **Signaler quand j’écris.** Un réglage, activé par défaut, permet de ne pas signaler aux autres que vous écrivez.

## 0.4.5 — 20 décembre 2026

Alpaga sait désormais proposer lui-même ses nouvelles versions.

- **Mises à jour.** Sur Mac, sous Windows et en AppImage, Alpaga cherche une nouvelle version au lancement, puis toutes les 6 heures, et l’installe en un clic, sans tout retélécharger. Le réglage « Recevoir les versions de test » est dans « À propos d’Alpaga ». Cette version apporte le moteur de mise à jour : les versions arriveront toutes seules à partir de la 0.4.6, pour qui a installé la 0.4.5.
- **Réponses.** Une réponse venue de Tchap montre le message auquel elle répond.
- **Canaux.** Vous pouvez quitter un canal, sur le bureau comme au téléphone : une confirmation dit comment revenir, et prévient le seul administrateur.
- **Qui écrit.** Vous voyez qui écrit dans le canal, sous la zone de saisie, et les autres voient quand vous écrivez.
- **Tout marquer comme lu.** « Tout marquer comme lu… » dans le menu d’une équipe ou d’une section marque tous ses canaux comme lus d’un coup, après confirmation.
- **Sans trousseau.** Sous Linux sans trousseau, l’écran de connexion l’explique dans une note d’information, plus dans une erreur.

## 0.4.4 — 20 décembre 2026

- **Android.** L’APK est de nouveau joint à la version.

## 0.4.3 — 20 décembre 2026

Complète les aperçus de liens.

- **Aperçus de liens.** L’aperçu d’un lien que vous envoyez emporte aussi la vignette de la page, chiffrée dans un salon chiffré.

## 0.4.2 — 20 décembre 2026

Les aperçus de liens, « Marquer comme non lu » au téléphone, et une sonde de connexion pensée pour la batterie.

- **Aperçus de liens.** Quand l’expéditeur utilise une application qui prépare les aperçus, Alpaga montre le titre et la description du lien sous le message, sans contacter le site, et la vignette une fois passée l’antivirus de Tchap. Quand vous écrivez un lien, Alpaga propose l’aperçu de la page au-dessus de la zone de saisie (on peut le retirer) et le joint au message. Le réglage « Aperçus de liens », dans Apparence, permet de n’en lire aucun. Au téléphone, un aperçu montre son titre sur deux lignes, et son bouton s’ouvre plus facilement au doigt.
- **Canaux.** Au téléphone, un appui long sur un canal permet de le marquer comme non lu, ou comme lu.
- **Batterie.** Au téléphone, Alpaga sonde la connexion au serveur Tchap toutes les 45 secondes, pour ménager la batterie ; son effet n’est pas encore mesuré.

## 0.4.1 — 20 décembre 2026

Corrige Linux et WSL, la synchronisation qui restait en panne après une mise à jour, et apporte la fiche d’une personne, « Quitter Alpaga » et la clé de récupération.

- **Linux et WSL.** Avec l’AppImage, la connexion ouvre de nouveau la page de Tchap dans le navigateur, sous WSL dans celui de Windows, avec son propre thème, clair ou sombre. Si le navigateur ne s’ouvre pas, « Copier le lien », sur l’écran « Connexion en cours », permet de l’ouvrir soi-même. Les liens des messages s’ouvrent aussi de nouveau, sauf ceux vers l’ordinateur lui-même (localhost). Sans trousseau (Secret Service), Alpaga dit quoi installer et demande de se reconnecter à chaque lancement, au lieu d’une erreur en anglais.
- **Synchronisation.** Après une mise à jour, si les nouveaux messages n’arrivent plus, Alpaga se remet de lui-même en moins d’une minute, sans redémarrage. Quand la connexion au serveur Tchap est perdue plus de 15 secondes, un bandeau le dit en haut de l’écran ; il disparaît au retour.
- **Fiche d’une personne.** Un clic sur le nom ou la photo de l’auteur d’un message ouvre sa fiche, avec son adresse e-mail à copier et un bouton « Envoyer un message ». Au téléphone, il suffit de toucher son nom ou sa photo.
- **Quitter Alpaga.** « Quitter Alpaga », dans le menu du compte, ou Ctrl+Q sous Windows et Linux.
- **Clé de récupération.** Si d’anciens messages restent « clé pas encore disponible » sur un appareil déjà vérifié, le message propose « Saisir la clé de récupération », qui les déchiffre.
- **Canaux et fils.** « Marquer comme non lu », dans le menu d’un canal, le laisse en gras jusqu’à ce qu’on y revienne ; Tchap web voit la même marque. Quand les réponses d’un fil ne peuvent pas être chargées, un bandeau le dit au lieu d’un panneau vide, et le panneau d’un fil ne reste plus vide à la première ouverture après une mise à jour. Un fil dont la dernière réponse a été supprimée ne reste plus non lu après sa lecture. Le bouton « ↓ N nouveaux messages » compte juste, même quand l’horloge d’un autre serveur Tchap dérive.
- **Saisie et affichage.** Une personne mentionnée apparaît dans une étiquette violette ; après une mention, taper « ? » ou une autre ponctuation n’ouvre plus la liste des personnes, et Entrée envoie le message. L’infobulle d’une réaction, et sa liste au téléphone, montrent la photo de ceux qui ont réagi. Un message d’erreur qui contient une longue adresse reste dans son cadre. Les boutons radio et les cases à cocher sont plus lisibles, surtout sous Linux.

## 0.4.0 — 19 décembre 2026

Des pastilles qui comptent ce qui vous attend, les notifications de chaque canal expliquées, et des corrections dans « Fils de discussion ».

- **Pastilles de la liste.** Sur ordinateur comme au téléphone, la pastille rouge d’une conversation privée, à deux ou à plusieurs, compte tous ses messages non lus, comme des mentions. Un canal réglé sur « Tous les messages » garde une pastille grise avec le nombre de ses messages non lus, et ne passe au rouge que si vous y êtes mentionné. Une conversation privée marquée non lue, sans nouveau message, montre un point au lieu de « 1 ».
- **Canaux non lus.** Un changement de nom ou de sujet, une arrivée ou un départ ne font plus passer un canal en non lu. Une mention déjà lue ne reste plus affichée sur un salon.
- **Icône d’Alpaga sur le téléphone.** Sur iPhone, l’icône affiche le nombre de mentions et de messages privés qui vous attendent ; il faut avoir autorisé les notifications, et le nombre se met à jour quand Alpaga est ouvert ou quand iOS le réveille. Sur Android, Alpaga retire ses notifications d’un salon quand ce salon est lu, sur le téléphone ou ailleurs. Alpaga n’y pose pas de nombre sur son icône : la pastille est celle que le téléphone tire des notifications encore affichées (un point, ou un nombre selon le téléphone), et elle suit donc les non-lus.
- **Notifications par canal.** Sur ordinateur, « Préférences de notification… », dans le menu d’un canal, ouvre une fenêtre qui explique chaque niveau de notification. Au téléphone, la feuille « Notifications » d’un canal explique aussi chaque niveau, reste ouverte après un choix et se ferme par « Fermer » ; elle dit si les notifications sont activées ou coupées sur le téléphone. Quand Tchap refuse un réglage, elle le dit une seule fois, avec « Votre choix précédent est conservé. ».
- **Ignorer @room.** Dans un canal, vous pouvez ignorer les mentions de tout le canal (@room) : sur ordinateur, depuis sa fenêtre de notifications ; au téléphone, avec l’interrupteur « Ignorer les mentions @room » de la feuille « Notifications ». Les mentions de votre nom vous préviennent toujours.
- **Fils de discussion.** La pastille de « Fils de discussion » compte dès le démarrage vos fils qui ont de nouvelles réponses ; elle ne monte plus quand vous ouvrez vos canaux un à un. Un fil que vous venez d’ouvrir reste dans la liste quand vous y revenez.
- **Date d’un message.** Au survol de l’heure d’un message, une infobulle donne sa date complète, avec le jour de la semaine.

## 0.3.1 — 15 décembre 2026

Corrige les défauts trouvés à la recette de la 0.3.0.

- **Fils.** Un fil ouvert affiche tous ses messages, jusqu’au premier, même quand il est long ou que la synchronisation en a laissé passer. Le fait de l’avoir lu est enregistré sur sa dernière réponse, et non plus sur le message qui l’ouvre.
- **Salons.** L’étiquette « EXT » des salons ouverts aux personnes extérieures apparaît dès la liste, sans ouvrir le salon.
- **Pièces jointes.** Avant d’envoyer une photo ou une vidéo dont le lieu de prise de vue n’a pas pu être effacé, Alpaga vous demande : par défaut, elle ne part pas. Sur Android, une image ou un fichier reçu se partage, ou s’enregistre dans Téléchargements, depuis la visionneuse, la carte du message ou ses actions ; aucune copie déchiffrée ne reste.
- **Noms.** Un canal ou une personne dont le nom n’est fait que de caractères invisibles s’affiche comme un nom absent (« Canal sans nom », ou le nom tiré de l’identifiant).

## 0.3.0 — 14 décembre 2026

Pour Mac, Windows, Linux, iPhone et Android.

- **Linux.** Alpaga s’installe maintenant sous Linux, avec le paquet `.deb` (Debian, Ubuntu) ou l’AppImage, sur un ordinateur x86-64 récent. La session est gardée dans le trousseau du bureau (GNOME Keyring ou KWallet), et les notifications et le lien de retour de la connexion marchent comme ailleurs.
- **Android.** Chaque version publie `Alpaga-Android.apk`, pour les téléphones Android 8 ou plus. Alpaga reste connecté en arrière-plan, même après l’avoir retiré des apps récentes, et vous prévient des nouveaux messages sans service de Google ; une notification discrète « Alpaga reste connecté » le signale, et vous pouvez la masquer dans les réglages du téléphone. Les notifications montrent la tête de l’alpaga. Si l’affichage plante, l’app ne se ferme plus : la page se recharge d’elle-même en moins d’une seconde et vous restez connecté.
- **iPhone.** Alpaga peut vous signaler les nouveaux messages même quand il n’est pas ouvert. C’est iOS qui choisit quand le réveiller : de quelques minutes à plusieurs heures, et plus du tout si vous fermez Alpaga en le balayant vers le haut. Les menus du système (choix d’une photo ou d’un fichier, Copier-Coller) sont en français, et l’historique de vos conversations ne part plus dans les sauvegardes iCloud ou de l’ordinateur : sur un nouvel iPhone restauré depuis une sauvegarde, reconnectez-vous.
- **Pièces jointes.** Vous pouvez joindre des fichiers à vos messages, dans la limite de taille fixée par Tchap : par le trombone, en les glissant sur la conversation, ou en collant une image. Une photo (HEIC et GIF compris) ou une vidéo part sans sa position ni le modèle de l’appareil, et le nom du fichier ne garde aucun caractère invisible. Un fichier trop volumineux ou qui n’a pas pu partir est signalé sous la zone de saisie et annoncé aux lecteurs d’écran. Les images et fichiers reçus s’affichent dans les messages après l’analyse de l’antivirus de Tchap ; un fichier refusé apparaît en rouge, sans aperçu. Une image s’ouvre en grand et se copie, et une pièce jointe s’enregistre dans votre dossier Téléchargements. Au téléphone, l’image en grand se zoome en la pinçant ou en la touchant deux fois, et se ferme en la faisant glisser vers le bas.
- **Notifications par canal.** Pour chaque canal, depuis son menu : tous les messages, mentions et mots-clés, ou aucune. Ce choix vaut aussi dans Tchap web et sur votre téléphone. Un canal dont vous avez coupé les notifications reste discret dans la liste, ses fils aussi : seule une mention y met une pastille rouge. Sur ordinateur, la pastille de l’icône compte toujours les mentions et les messages privés, et un point signale quand il ne reste que des messages ordinaires non lus ; dans « Mon compte », puis « Notifications », vous pouvez ne compter que les mentions et les messages privés. L’icône d’Alpaga change : c’est la tête de l’alpaga, plus simple, sur un carré violet, comme sur le site.
- **Messages non lus.** Sur ordinateur comme au téléphone, la liste des salons montre le nombre de messages non lus de chaque salon dans une pastille grise, et les salons déjà lus passent en gris plus clair ; la pastille rouge reste celle des mentions. À l’ouverture d’un salon non lu, une ligne rouge « Nouveaux messages » marque où reprendre la lecture. Quand des messages arrivent pendant que vous lisez plus haut, un bouton « ↓ N nouveaux messages » vous ramène en bas. Quand vous quittez un canal, ou qu’Alpaga passe en arrière-plan ou se ferme dessus, Alpaga retient que vous l’avez lu, et Tchap web et vos autres appareils en tiennent compte.
- **Messages enregistrés.** Ils vous suivent sur tous vos appareils, bureau et téléphone. Seuls leurs identifiants sont gardés sur le serveur Tchap, jamais leur texte, qui reste chiffré sur chaque appareil.
- **Brouillons.** Un message commencé reste dans sa zone de saisie, celle du canal ou celle du fil, même après avoir quitté Alpaga ou si le téléphone l’a arrêté ; il en part quand vous l’envoyez.
- **Réactions.** Vous pouvez réagir avec n’importe quel emoji : « Réagir » dans la barre d’actions sur le bureau, « Plus de réactions » après un appui long sur le téléphone. Pour savoir qui a réagi, passez sur une réaction, ou atteignez-la au clavier ; sur le téléphone, faites un appui long dessus.
- **Emoji et saisie.** Un bouton Emoji ouvre un sélecteur, avec recherche en français, catégories et emojis récents. Tapez `:pou` pour choisir 👍 dans une liste, ou `:+1:` en entier ; `:)` devient 🙂 dès l’espace qui suit (effacez juste après pour garder le texte, ou désactivez les raccourcis dans Apparence). Sur le téléphone, le code redevient un emoji même quand le clavier corrige le mot, et la barre de suggestions de l’iPhone ne vous propose plus l’ancien mot. La mise en forme (gras, italique, listes…) s’ouvre avec le bouton « Aa », sous la zone de saisie.
- **Recherche.** ⌘ K (Ctrl K) sert à la fois à aller à un canal et à chercher dans vos messages ; ⌘ F cherche dans le canal ouvert, et vos mentions s’ouvrent dans le même panneau, avec des filtres par canal, auteur et date.
- **Mes fils.** Les fils sont rangés selon leur dernière réponse, avec « dernière il y a … », et un fil où quelqu’un a répondu depuis votre dernière lecture est de nouveau signalé comme non lu. Le nombre de réponses d’un fil, sous le message qui l’ouvre, ne reste plus parfois trop petit.
- **Panneau de droite.** Il s’ouvre plus large, et vous réglez sa largeur en faisant glisser son bord gauche, avec les boutons « Élargir » et « Rétrécir », ou au clavier ; Alpaga la retient.
- **Téléphone.** Vos équipes ne prennent plus la gauche de l’écran : touchez l’image de l’équipe, ou faites glisser la liste des canaux vers la droite. Les pages des onglets n’ont plus de bandeau en haut. Chaque message a un bouton « Plus d’actions », qui ouvre les mêmes actions que l’appui long. Les boutons de la zone de saisie sont plus faciles à toucher.
- **Liens.** Sur le téléphone, quand le texte d’un lien ne montre pas le site où il mène, Alpaga vous montre ce site et son adresse complète avant de l’ouvrir ; un appui long sur un lien montre son adresse sans l’ouvrir. Sur ordinateur, l’adresse s’affiche aussi quand un lien prend le focus au clavier.
- **Accessibilité.** Avec un lecteur d’écran, vous savez où vous êtes et combien d’éléments compte chaque liste, et le nombre de résultats d’une recherche est annoncé. Le titre de la fenêtre dit l’écran affiché (« #général – Alpaga »). Sur ordinateur, ↑ et ↓ passent d’un message à l’autre dans la liste, et Échap masque la barre d’actions d’un message. Sur téléphone, VoiceOver et TalkBack annoncent le sélecteur d’emoji dès son ouverture, et disent quel réglage des notifications d’un canal est coché.
- **Typographie et sens d’écriture.** Un guillemet, un deux-points ou un point d’interrogation ne reste plus seul au bout d’une ligne. Un nom écrit en arabe ou en hébreu ne met plus dans le désordre le texte qui l’entoure, dans les messages, les notifications, l’infobulle « qui a réagi » et le titre de la fenêtre. Un canal ou une personne dont le nom n’a aucun caractère visible s’affiche comme « Canal sans nom », « Conversation sans nom », ou avec le nom tiré de son identifiant ; un message direct à deux prend le nom de l’autre personne. Un nom sans caractère visible est refusé, avec un message qui dit pourquoi, quand vous nommez un canal ou une section.
- **Session et sécurité.** Si vous fermez votre session depuis un autre appareil, Alpaga efface ses données locales et revient à l’écran de connexion. Après la saisie de la clé de récupération, la session n’est plus affichée comme vérifiée quand le coffre ne permet pas de la signer. La fenêtre d’Alpaga n’affiche que ses propres pages : un lien qu’on y lâche s’ouvre dans le navigateur. À la déconnexion, Alpaga efface aussi vos sections repliées. Sur ordinateur, Alpaga garde un journal technique sur le poste, effacé quand vous vous déconnectez.
- **Apparence.** Les boutons d’action sont violets, comme l’accent, et l’alpaga prend les nouveaux dessins du site à la connexion et sur les écrans vides. Dans une fenêtre étroite, « Aller à ou rechercher… » tient sur une ligne. Le site d’Alpaga a une nouvelle adresse (https://socialgouv-opensource.github.io/alpaga-website/), et « Toutes les versions », dans « À propos », mène aux versions publiées dans le dépôt alpaga.
- **Documentation.** Un guide, à jour pour cette version, explique comment installer Alpaga, vous connecter et vous en servir. Le modèle de menaces dit ce qu’Alpaga protège, contre qui, et comment, et une page explique comment Alpaga vous prévient des nouveaux messages, sans rien envoyer à Apple ni à Google. Le code est publié sous licence MIT.

## 0.2.0 — 13 décembre 2026

Pour Mac et Windows.

- **Nouvelle apparence.** Thème clair en blanc et gris, avec un accent violet. La mascotte d’Alpaga apparaît sur la page de connexion, dans les listes vides et dans « À propos d’Alpaga » (menu du compte), qui donne la version et le site. Nouvelle icône : l’alpaga sur fond violet, aussi dans la barre des menus (Mac) et près de l’horloge (Windows).
- **Modifier et supprimer vos messages.** Par le menu « ⋯ » d’un message, ou avec la flèche du haut pour modifier votre dernier message. Ce menu copie aussi le lien d’un message, pour le coller dans un document. Si le serveur refuse une modification ou une suppression, Alpaga vous le dit et le message reste tel qu’il était.
- **Mes fils.** La vue « Fils de discussion » montre d’abord les fils auxquels vous avez participé, dans tous vos canaux et conversations, et non plus seulement ceux des canaux ouverts sur cet appareil. Les fils qui ont de nouvelles réponses passent en tête. « Tous les fils » reste proposé, et Alpaga retient votre choix. Dans un panneau de fil étroit, le lien vers les réponses tient sur une ligne, et la pastille « Nouvelles réponses » reste lisible.
- **Mentions.** Tapez « @ » pour choisir une personne du canal dans une liste : elle est prévenue. Les modérateurs peuvent aussi prévenir tout le canal avec « @room », qui s’affiche en pastille ambre. Votre nom cité dans un message, même sans lien (« @Prénom », « @Prénom Nom » ou « Prénom Nom »), est mis en avant, comme dans Mattermost. Une personne citée apparaît sous son vrai nom, et non plus sous le texte choisi par l’auteur du message ; son identifiant s’affiche au survol.
- **« Lu par ».** Les avatars de ceux qui ont lu un message s’affichent à droite de sa dernière ligne, sans faire bouger la conversation.
- **Barre du haut sur Mac.** Boutons Précédent et Suivant entre les canaux ouverts, et « Aller à… » au centre (⌘ K), qui trouve aussi les équipes et peut chercher un texte dans les messages.
- **Boutons.** Envoyer, la visio de l’en-tête et les boutons des cartes de lien n’affichent plus qu’une icône, avec une infobulle ; « Inviter des personnes » devient « Inviter ».
- **Lisibilité.** Textes et repères mieux contrastés, surtout en thème sombre (indications dans les champs, pastilles rouges, bouton Supprimer). Les champs de saisie ont un bord plus visible, et le canal ouvert est marqué d’un trait violet à gauche dans la liste. Au clavier, le contour de l’élément choisi se voit partout.
- **Clavier et lecteurs d’écran.** Au premier Tab, des liens mènent à la zone de saisie ou à la liste des canaux. Les fenêtres et les menus gardent le focus puis le rendent à la fermeture, et les menus se parcourent avec les flèches. Sur Mac, Tab passe par tous les boutons et champs d’une fenêtre, même quand la navigation au clavier de macOS est coupée. Avec un lecteur d’écran, les messages qui arrivent dans le canal ou le fil ouvert sont annoncés, les pastilles de mentions et de non-lus sont lues avec le nom du canal, et les grandes zones de l’écran sont nommées. Vous pouvez aussi aller de titre en titre : la colonne des canaux et chacune de ses sections ont le leur.
- **Zoom.** ⌘ + et ⌘ − (Ctrl + et Ctrl − sous Windows) agrandissent ou réduisent l’interface, et ⌘ 0 la remet à sa taille ; elle reste utilisable jusqu’à 200 %. Dans une fenêtre très étroite ou très agrandie, la liste des canaux se range dans un tiroir : ouvrez-la avec le bouton ☰ en haut à gauche, refermez-la avec Échap ou d’un clic à côté. Si vous avez demandé à votre système de réduire les animations, Alpaga les réduit aussi.
- **Messages piégés.** Un message piégé ne peut plus bloquer Alpaga. Un très long message envoyé sans mise en forme (plus de 10 000 caractères) s’affiche en texte brut.
- **Après une coupure du réseau.** Alpaga reprend de lui-même, sans redémarrage : les nouveaux messages arrivent de nouveau, et les vôtres en attente partent, en général dans la minute qui suit le retour de la connexion.
- **Mise à jour sur Mac.** À la première ouverture de cette version, macOS demande une fois l’accès au trousseau, où Alpaga garde votre session : saisissez le mot de passe de votre session Mac, puis choisissez « Toujours autoriser ».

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
