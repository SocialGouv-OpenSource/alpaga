# Accessibilité : essais avec les lecteurs d’écran

Un essai automatique ne fait pas parler un lecteur d’écran. Ces essais se font donc à la main, sur de vrais appareils, à la recette de chaque version (voir [la recette](../recette.md)) :

- l’app Mac, avec VoiceOver ;
- l’app Windows, avec NVDA ;
- le build de test de l’iPhone, avec VoiceOver ;
- l’APK de test d’Android, avec TalkBack.

Copier les cases d’une plateforme dans le ticket de la version, puis cocher. Une case qui échoue devient un ticket, sous #30. Compter trois quarts d’heure par plateforme.

## Ce qui est déjà automatique

`npm run verifier` lance des essais d’accessibilité (`e2e/`) dans deux moteurs. Chromium tient lieu de Windows et d’Android, WebKit de l’app Mac et de l’iPhone. Les essais tournent sur le mode démo et vérifient :

- **les repères** : « Équipes », « Canaux », le canal ouvert, la barre du haut sur Mac. Ils vérifient aussi le titre du canal et la présence des régions d’annonce ;
- **les noms** : aucun bouton, champ, image ni fenêtre sans nom. Les rangées de canaux et les onglets disent leur état, par exemple « équipe-produit, sur invitation, 2 mentions » ;
- **le clavier, sur le bureau** :
  - les liens d’évitement ;
  - l’ordre du focus, sans piège ;
  - un focus visible en clair et en sombre ;
  - dans les fenêtres, les menus et le panneau de droite, le focus entre, reste, puis revient au bouton qui les a ouverts ;
- **le téléphone** : l’onglet courant est signalé, et les feuilles ont un nom et un bouton « Annuler ». Deux feuilles disent « Fermer », car rien n’y est annulé : « Qui a réagi » et « Notifications » d’un canal (#500) ;
- **les nouveautés revues dans #315** : dans le tiroir des équipes, le focus va sur l’équipe affichée, y reste, puis revient au bouton ; le sélecteur d’emoji se parcourt au clavier et annonce le nombre d’emojis trouvés ; « Réagir » rend le focus à son bouton.

Ce que ces essais ne savent pas : ce que prononce le lecteur d’écran, ses gestes, l’annonce d’un vrai message qui arrive, et la vraie app (WKWebView, WebView2, Android WebView). C’est l’objet de ce protocole.

Un écart connu peut avoir son essai « en attente » (`enAttente`, dans `e2e/outils.ts`), qui passera avec sa correction. `ESSAIS_EN_ATTENTE=1 npm run test:navigateurs` lance aussi ces essais.

L’[auto-évaluation RGAA](audit-rgaa.md) recense les autres écarts connus ; un passage avec les lecteurs d’écran la confirme ou la corrige.

## Préparation

- Le compte de test et le second compte de la recette. Avec le second, sur Tchap web, écrire dans le canal ouvert pour essayer les annonces.
- Un canal de test avec quelques messages, dont un fil et une mention du compte de test. Le second compte y envoie aussi, depuis Tchap web, une image, un PDF et le fichier de test EICAR, que l’antivirus de Tchap refuse.
- Le lecteur d’écran en français, à son débit habituel.

**Ce qu’on entend ne se compare pas mot pour mot** : chaque lecteur d’écran a ses tournures. On vérifie que l’information y est (le nom, le rôle, l’état), dans un ordre qui a du sens.

## Le parcours

Les mêmes étapes pour les quatre lecteurs d’écran. Leurs gestes sont dans les sections suivantes.

1. **Se connecter.**
   - L’écran « Connexion » : le titre, puis le choix du serveur, lu avec son libellé (« Votre serveur Tchap ») et sa valeur.
   - « Se connecter » ouvre la page de Tchap dans le navigateur. Au retour dans Alpaga, on lit « Connexion en cours », puis la synchronisation, puis l’app.
   - À l’arrivée dans l’app (#1474) : « Chargement de vos salons… » est annoncé tant que la liste des salons n’est pas arrivée.
2. **Repères et titres.**
   - Repères : « Équipes », « Canaux » et le canal ouvert, par exemple « #général ». Sur Mac, il y a aussi « Barre du haut ».
   - Titres, avec #170 :
     - sur le bureau, l’équipe, les sections de la colonne, puis le canal en titre de niveau 1 ;
     - sur le téléphone, un titre de niveau 1 par écran.
   - Avec #194 :
     - le repère « principal » est le canal sur le bureau, et l’écran du dessus sur le téléphone ;
     - les listes annoncent leur nombre d’éléments : équipes, canaux d’une section, messages d’un jour, résultats, membres ;
     - le titre de la fenêtre dit l’écran, par exemple « #général – Alpaga » : le lire avec la commande du lecteur d’écran qui donne le titre de la fenêtre.
3. **Ouvrir un canal.**
   - La rangée est lue avec son état : « équipe-produit, sur invitation, 2 mentions », « annonces, non lu ».
   - Sur le bureau, le canal s’ouvre et le focus va dans sa zone de saisie (« Message dans #canal »).
   - Sur le téléphone, avec #170 : le curseur se pose sur le titre du canal, et la liste du dessous n’est plus lue.
   - Sur le téléphone, le tiroir des équipes (#277) :
     - le bouton « Équipes », à gauche de l’en-tête, dit qu’il ouvre une fenêtre, et ce qui attend ailleurs : « Équipes, 2 mentions dans les autres équipes » ;
     - l’activer ouvre la fenêtre « Équipes » : le curseur se pose sur l’équipe affichée, signalée comme choisie, et la liste annonce son nombre d’équipes. Chaque équipe est lue avec ses mentions ou ses non-lus ;
     - choisir une équipe ferme la fenêtre et rend le curseur au bouton. Noter si le geste Échap la ferme aussi. Le glissement vers la droite, qui ouvre le tiroir sans lecteur d’écran, n’est pas nécessaire.
   - Bureau : le dernier arrêt de Tab de la liste, après « Parcourir les canaux », est sa poignée, lue comme un séparateur « Largeur de la liste des canaux », avec sa largeur (« 264 pixels »). → l’élargit et ← la rétrécit (#1677). Dans « Apparence », « Rétrécir » et « Élargir » font de même, et la nouvelle largeur est dite.
   - Bureau, au clavier (#1920) : les lignes de la liste sont un seul arrêt de Tab, le canal ouvert, suivi de ses options. ↑ et ↓ passent d’une ligne à l’autre, titres de section compris, et chacune est lue avec son état ; Début et Fin vont aux deux bouts. Sous NVDA, le faire en mode formulaire, et noter si les flèches y passent sans changer de mode. En mode navigation, chaque ligne et ses options restent lues.
   - Bureau, F6 et Maj F6 (#1921) : d’une zone à l’autre, le lecteur d’écran dit la zone où l’on arrive (« Équipes », « Canaux »…), puis l’élément. Noter s’il prend F6 pour lui.
4. **Lire les messages.**
   - Pour chaque message : l’auteur, l’heure, puis le texte. Sur le bureau viennent ensuite ses actions : trois réactions rapides (« Réagir 👍 »…), « Réagir », « Répondre dans le fil », « Plus d’actions »…
   - Bureau, au clavier (#133) : la liste des messages est un seul arrêt de Tab.
     - Depuis la zone de saisie, Maj + Tab pose le focus sur le dernier message. Il est lu comme un « message », avec son auteur, son heure et son texte, y compris quand il suit un message de la même personne.
     - ↑ et ↓ passent d’un message à l’autre ; Début et Fin vont au premier et au dernier message chargés.
     - Tab entre dans les actions du message, puis va à la zone de saisie. Échap masque d’abord la barre d’actions, puis rend le focus à la zone de saisie.
     - Même chose dans un fil, message racine compris ; Échap n’y ferme pas le fil.
   - Une réaction est lue avec son nombre et la vôtre : « 👍 : 3 personnes », « 👍 : vous et 2 autres personnes ». « Réagir » ouvre la fenêtre « Réagir avec un emoji » ; Échap la ferme et rend le focus au bouton (#299).
   - Réaction ôtée (#1959) : si personne d’autre n’a réagi avec cet emoji, sa pastille disparaît, et le curseur va à la pastille voisine, sinon au message ; au téléphone, à « Plus d’actions » de ce message. Il ne repart pas en haut de la page.
   - Qui a réagi (#300) : la description de la réaction le dit, après son nom (« Julie Moreau, Karim Benali et vous avez réagi avec ✅ »). Au téléphone, toucher deux fois et maintenir sur la réaction ouvre la feuille « Qui a réagi » ; « Fermer » la ferme. Noter si TalkBack lit la description.
   - Les avatars ne sont pas lus. Les lecteurs se lisent en une phrase, par exemple « Lu par Prénom Nom, Prénom Nom, Prénom Nom et 2 autres personnes ».
   - Une image ou un fichier reçus (#210), envoyés par le second compte depuis Tchap web :
     - pendant l’analyse de l’antivirus de Tchap, on lit « Analyse antivirus… » ;
     - une image est lue par son nom de fichier, puis « plan.png · 86 Ko » ;
     - un fichier est lu par son nom, puis son type et sa taille : « rapport.pdf », « PDF · 120 Ko » ;
     - un fichier refusé, par exemple le fichier de test EICAR : son nom, puis « Bloqué par l’antivirus de Tchap ».
5. **Envoyer un message.** Écrire, puis Entrée (bureau) ou « Envoyer » (téléphone). Le message part et la zone de saisie se vide. Votre propre message n’est pas annoncé.
   - Message refusé par le serveur après coup (#1919) : « Message non envoyé dans « … » : le serveur l’a refusé. » est annoncé une fois, même depuis un autre canal. Un échec déjà là à l’ouverture d’un canal n’est pas annoncé : il se lit sous le message.
   - Le bouton « Insérer un emoji », dans la zone de saisie, ouvre la fenêtre « Emoji » (#275) :
     - le curseur va dans le champ « Rechercher un emoji » ;
     - les flèches passent d’un emoji à l’autre, chacun lu par son nom, par exemple « pouce vers le haut » ;
     - taper « pouce » annonce le nombre d’emojis trouvés, par exemple « 3 emojis trouvés » ;
     - Entrée insère l’emoji ; Échap ferme la fenêtre et rend le focus à la zone de saisie.

     Sur le téléphone, le curseur n’entre pas encore dans la fenêtre à son ouverture : c’est l’écart connu #320, que corrige #324. Noter ce qu’on entend.
   - Taper `:pou` dans la zone de saisie ouvre la liste « Emojis » au-dessus d’elle (#286). Les flèches la parcourent, chaque emoji lu par son nom, et Entrée insère celui qu’on a choisi. Noter ce que le lecteur d’écran annonce quand un code tapé en entier, comme `:+1:`, ou un raccourci comme `:)` devient son emoji.
6. **Recevoir un message**, introduit par #155. Le second compte écrit dans le canal ouvert. Le lecteur d’écran annonce le message une fois, sans couper ce qu’il lisait :
   - un message : « Prénom Nom dans #canal : texte » ;
   - une mention : « Prénom Nom vous mentionne dans #canal : texte » ;
   - un message direct : « Prénom Nom : texte » ;
   - une image : « Prénom Nom dans #canal : une image » ; un fichier : « Prénom Nom dans #canal : fichier rapport.pdf » ;
   - plus de trois messages d’un coup : « 4 nouveaux messages dans #canal ».

   Rien n’est annoncé pour l’historique chargé en remontant, ni pour les arrivées et départs.
7. **Ouvrir un fil, répondre, le fermer.**
   - Bureau : « Répondre dans le fil » ouvre le panneau « Fil de discussion », et le focus va dans sa zone de saisie. Une réponse du second compte est annoncée « … dans le fil ». Échap ferme le panneau et rend le focus au bouton.
   - Bureau : le premier arrêt de Tab du panneau est sa poignée, lue comme un séparateur « Largeur du panneau », avec sa largeur (« 440 pixels »). ← l’élargit et → le rétrécit ; la nouvelle largeur est dite (#344). Après le titre, les boutons « Élargir le panneau » et « Rétrécir le panneau » font de même, de 64 pixels ; à la plus grande ou à la plus petite largeur, le bouton est dit indisponible.
   - Bureau : « Voir dans le canal », après le titre, est un bouton. L’activer met le focus sur le message qui a lancé le fil, dans le canal : il est lu, et le panneau reste ouvert (#1673).
   - Bureau : « Suivre ce fil », juste après le titre, devient « Ne plus suivre ce fil » et garde le focus ; une phrase dit le choix fait (#1773).
   - Téléphone : le même bouton, lu « Suivre ce fil », vient après le titre et « dans #canal » ; l’écran n’en montre que « Suivre » ou « Ne plus suivre » (#1789).
   - Téléphone : « N réponses » ouvre le fil, et le titre « Fil de discussion » est seul lisible (#170). « Retour » le ferme, et le focus revient au bouton qui l’avait ouvert (#170).
8. **Chercher.**
   - Bureau : dans « Aller à ou rechercher » (⌘ K), les messages trouvés suivent les canaux et les personnes, chacun une option lue avec son auteur, son canal et un extrait. ⌘ Entrée (Ctrl Entrée) ouvre le panneau « Recherche », et le champ prend le focus. ⌘ F (Ctrl F) ouvre la même fenêtre, nommée « Rechercher dans #canal » ; le retour arrière, champ vide, la remet sur tous les canaux. Sur le téléphone, c’est l’onglet « Rechercher », qui liste aussi les canaux et les personnes trouvés.
   - Les filtres suivent le champ : « Mentions de moi » est un bouton à bascule (enfoncé ou non) ; « Dans quel canal », « Messages de » et « Date des messages » sont des menus déroulants natifs, lus avec l’option choisie. « Mentions » ouvre le même panneau, nommé « Mentions », le premier filtre enfoncé (#178).
   - Chaque résultat est un bouton, lu avec son canal (« dans un fil » s’il y a lieu), son auteur, sa date et son texte. L’activer ouvre le message, surligné un instant.
   - Le nombre de messages trouvés, sous le titre, est annoncé quand la frappe se pose, une seconde après la dernière lettre : « 12 messages », « Aucun message ». Il l’est de nouveau après une autre recherche, même s’il n’a pas changé. Sans texte, « Tapez au moins deux caractères » (#174).
9. **Fenêtres et menus.**
   - Bureau : « Aller à ou rechercher » (⌘ K, Ctrl K sous Windows) s’annonce comme une fenêtre nommée, et le focus est dans son champ : c’est le champ qui est lu, pas le premier résultat (#1744). Le résultat choisi est lu après une lettre ou une flèche. « Transférer le message » fait de même. Sous Windows, ces champs et celui des emojis s’annoncent comme de simples champs de texte, et le résultat choisi est lu avec son rang, par une annonce : désigné par le champ, il faisait perdre la saisie au Narrateur. Avec lui, ↑ et ↓ font sortir du champ et relancent son mode balayage : il va alors de résultat en résultat, et la ligne choisie suit. Échap ferme la fenêtre et rend le focus.
   - Bureau : « Plus d’actions » sur un message ouvre un menu nommé. Les flèches passent d’un choix à l’autre, et Échap rend le focus au bouton. Après « Supprimer », confirmé, le focus est sur le message, lu « Message supprimé » (#1917).
   - Bureau : « Notifications de #canal » (#500), par « Préférences de notification… » du menu du canal, ou par « Notifications… » du menu d’une rangée de la liste (son bouton « Options de … », la touche Menu ou Maj F10). La fenêtre s’annonce avec son nom. « Me prévenir » est un groupe de quatre boutons radio, un seul arrêt de Tab : chacun est lu avec son libellé, sa position (« 2 sur 4 ») et son explication. ↑ et ↓ changent le choix, qui est enregistré quand on s’arrête : le lecteur d’écran dit alors « Notifications de #général : tous les messages », sans que rien ne s’affiche. Après le groupe vient la case « Ignorer les mentions de tout le canal (@room) », lue avec son explication ; Espace la coche, et le lecteur d’écran dit « Notifications de #général : mentions de tout le canal ignorées ». En sourdine, elle reste atteignable, annoncée inactive, avec « Sans objet : le canal est en sourdine. » Pas de case pour un message direct. Si Tchap refuse, l’erreur est lue aussitôt, le choix revient à sa valeur d’avant et le focus ne bouge pas. Échap ferme, et le focus revient au titre du canal ou au bouton de la rangée.
   - Bureau : « Réunion Visio » dans l’en-tête d’un canal (#1382). Si les messages épinglés du canal ne sont pas encore tous lus, la fenêtre attend sans proposer de salle, et le focus est au champ « Lien de la salle Visio ». Rien n’est dit tant que l’attente ne dure pas ; au-delà d’une demi-seconde, « Recherche d’une salle Visio déjà associée… » est annoncé, puis son résultat, deux secondes et demie plus tard au plus tôt pour ne pas couper cette phrase (#1870) : « Salle … déjà associée à ce canal. », ou « Vous pouvez lancer une réunion Visio. ». Une salle qui arrive met fin à l’attente et se dit, même si un épinglé manque encore ; un résultat ne se dit qu’une fois. Au bout de cinq secondes sans réponse, « Les messages épinglés de ce canal tardent à arriver. Vous pouvez lancer une réunion Visio. ». Le focus ne va jamais de lui-même à « Fermer ».
   - Panneau « Membres » (#1918) : après un changement de rôle, « Nouveau rôle de Prénom Nom : modérateur. » est annoncé, et le focus revient au bouton « Gérer … », ou au titre du panneau si ce bouton n’y est plus, comme pour un nouvel administrateur. Après un retrait, « Prénom Nom ne fait plus partie du canal. » est annoncé, et le focus va au membre voisin, ou au titre du panneau.
   - Téléphone : après le texte de chaque message vient « Plus d’actions » (#197). L’activer, comme l’appui long, ouvre la feuille « Actions du message », annoncée comme une fenêtre. Le curseur entre dans la feuille, et « Annuler » la ferme. Au clavier, Tab atteint le bouton, qui se montre alors.
   - Téléphone, notifications d’un canal (#500) : le titre du canal ouvre la feuille « Options du canal » ; sa rangée « Notifications » ouvre la feuille « Notifications de #canal », annoncée sous ce nom. Le curseur va sur le niveau coché. Quatre boutons radio, lus avec leur explication : « Par défaut, Mentions et mots-clés » (« Par défaut, Tous les messages » dans un message direct), « Tous les messages », « Mentions et mots-clés », « Aucune (sourdine), Ni notification ni non-lu ». Un choix est enregistré aussitôt : la feuille reste ouverte, le curseur reste sur le choix, et « Notifications de #canal : tous les messages » est annoncé (« aucune, en sourdine » pour la sourdine). Dans un canal, l’interrupteur « Ignorer les mentions @room » suit les niveaux, lu avec son explication et son état : « Ignorer les mentions @room, Les mentions de votre nom restent, désactivé ». Toucher deux fois l’allume : « Notifications de #canal : mentions de tout le canal ignorées » est annoncé (« rétablies » quand on l’éteint). En sourdine, il reste atteignable, estompé, et se lit « Ignorer les mentions @room, Sans objet : le canal est en sourdine » ; l’activer ne change rien. Il n’existe pas dans un message direct. Si le serveur refuse un réglage, « Réglage des notifications impossible : … Votre choix précédent est conservé. » (ou « Réglage de @room impossible : … ») est annoncé comme une alerte, une seule fois, et s’affiche dans la feuille ; le réglage d’avant revient. La dernière rangée, « Notifications de ce téléphone, Activées » ou « Coupées », ouvre la fenêtre « Notifications ». « Fermer » ferme la feuille.

## VoiceOver sur Mac (app Mac)

**Gestes**
- Activer : ⌘ F5, ou trois appuis rapides sur Touch ID.
- VO veut dire Contrôle + Option.
- Lire : VO + flèches. Pour entrer dans le contenu de la fenêtre : VO + Maj + ↓.
- Rotor : VO + U. Les flèches ← et → changent de liste (Repères, Titres, Contrôles de formulaire), puis Entrée y va.
- Titre suivant : VO + ⌘ + H.

**Cases**
- [ ] Le parcours, étapes 1 à 9.
- [ ] Réglage « Navigation au clavier » coupé (Réglages Système > Clavier) :
  - Tab va d’un champ de texte à l’autre (zone de saisie, champs de recherche) ;
  - Option + Tab atteint tous les contrôles ;
  - dans une fenêtre, Tab seul fait le tour de ses contrôles, boutons compris, sans en sortir (#172).
- [ ] Réglage « Navigation au clavier » activé : Tab atteint tous les contrôles dans l’ordre de l’écran (liens d’évitement, barre du haut, équipes, colonne, en-tête du canal, messages, zone de saisie). Le contour du focus se voit, en clair et en sombre.
- [ ] Zoom, avec #161 :
  - ⌘ + agrandit l’interface par pas de 20 %, ⌘ − la réduit, ⌘ 0 la remet à 100 % ; sur un clavier AZERTY, ⌘ 0 peut demander ⌘ Maj à ;
  - à 200 % dans une fenêtre de 1280 × 800, rien n’est coupé et rien ne se chevauche.
- [ ] Animations réduites (Réglages Système > Accessibilité > Affichage > Réduire les animations) : les glissements et les fondus deviennent immédiats ; l’indicateur de chargement tourne plus lentement (#161).
- [ ] Lecteur d’un son et d’une vidéo (#1484, critère 4.13) : le lecteur est annoncé avec le nom du fichier, et chaque commande avec le sien. Sur « Position », ← et → font lire la nouvelle position ; pendant la lecture, noter si elle se lit toute seule. « Vitesse de lecture » dit la vitesse choisie (#1572).

## NVDA sur Windows (app Windows)

**Gestes**
- Installer NVDA depuis nvaccess.org. Le démarrer avec Ctrl + Alt + N.
- La touche NVDA est Inser, ou Verr. Maj selon le réglage.
- Il y a deux modes. En mode navigation, NVDA lit la page et l’on saute d’élément en élément :
  - H : titre suivant ;
  - D : repère suivant ;
  - B : bouton suivant ;
  - E : champ de saisie suivant ;
  - NVDA + F7 : liste des titres, des liens et des repères.
- Le mode formulaire sert à écrire. NVDA + Espace passe d’un mode à l’autre.

**Cases**
- [ ] Le parcours, étapes 1 à 9.
- [ ] En entrant dans la zone de saisie, NVDA passe en mode formulaire et l’on peut écrire. Échap revient au mode navigation.
- [ ] Les annonces de l’étape 6 arrivent en mode navigation comme en mode formulaire.
- [ ] Tab suit le même ordre que sur Mac avec la navigation au clavier, et le contour du focus se voit.
- [ ] Zoom : Ctrl +, Ctrl − et Ctrl 0, avec les mêmes attentes que sur Mac (#161).
- [ ] Contraste élevé de Windows (Paramètres > Accessibilité > Thèmes de contraste) : le texte, les bords des boutons et des champs, les pastilles et le focus restent visibles.
- [ ] Liste des messages, un seul arrêt de Tab (#133) :
  - en mode navigation, Tab n’atteint que les contrôles du message choisi ; les touches B (boutons) et K (liens), et la liste NVDA + F7, trouvent ceux de tous les messages ;
  - en lecture continue, noter si le texte d’un message est lu deux fois : d’abord comme nom du message, puis comme contenu. Si oui, ouvrir un ticket sous #30 : le nom pourrait se limiter à l’auteur et à l’heure, avec le texte en description.
- [ ] Poignées du panneau de droite (#344) et de la liste des canaux (#1677) : noter s’il faut passer en mode formulaire (NVDA + Espace) pour que ← et → règlent la largeur. Si oui, le dire dans l’aide des poignées.
- [ ] Lecteur d’un son et d’une vidéo (#1484, critère 4.13) : le lecteur est annoncé avec le nom du fichier, et chaque commande avec le sien. Sur « Position », ← et → font lire la nouvelle position ; pendant la lecture, noter si elle se lit toute seule. « Vitesse de lecture » dit la vitesse choisie (#1572).

## VoiceOver sur iPhone (build de test)

**Gestes**
- Activer : Réglages > Accessibilité > VoiceOver, ou trois clics sur le bouton latéral (Réglages > Accessibilité > Raccourci accessibilité).
- Balayer à droite ou à gauche : élément suivant ou précédent.
- Toucher deux fois : activer.
- Toucher deux fois et maintenir : appui long.
- Rotor : tourner deux doigts sur l’écran, choisir « Titres », puis balayer vers le haut ou le bas.
- Frotter deux doigts en Z : retour ou Échap.

**Cases**
- [ ] Le parcours, étapes 1 à 9.
- [ ] Onglets du bas : chacun est lu avec ce qu’il signale, par exemple « Mentions, 4 non lues ». L’onglet courant est signalé comme tel.
- [ ] Ouvrir un canal, avec #170 :
  - le curseur va sur le titre du canal ;
  - en balayant, on ne lit plus la liste ni les onglets du dessous ;
  - « Retour aux canaux » ramène le curseur sur la rangée du canal.
- [ ] Actions d’un message : toucher deux fois et maintenir sur le message ouvre la feuille « Actions du message ». « Annuler » la ferme. Noter si le geste Échap la ferme aussi.
- [ ] Notifications d’un canal (#500), étape 9 : la feuille est annoncée « Notifications de #canal », chaque niveau est lu avec son explication et son état (coché ou non). Après un choix, noter si « Notifications de #canal : … » est lu, et s’il l’est une seule fois. « Fermer » ferme la feuille.
- [ ] Même feuille, « Ignorer les mentions @room » (#500) : noter si l’interrupteur est lu comme tel, avec son état, et si l’annonce suit quand on l’allume. Canal en sourdine : noter si VoiceOver dit qu’il est estompé ou inactif, et s’il lit « Sans objet : le canal est en sourdine ».
- [ ] Écrire : le clavier s’ouvre dans « Message dans #canal », et « Envoyer » envoie.
- [ ] Taille du texte (Réglages > Accessibilité > Affichage et taille du texte > Police plus grande) : le texte d’Alpaga suit le réglage (#953). Au plus grand, parcourir un canal, une feuille et « Mon compte » : noter ce qui est coupé ou superposé.
- [ ] Répondre d’un glissement (#963) : VoiceOver garde ce geste pour lui. Vérifier que « Répondre en citant », dans la feuille du message, est lu et met le curseur dans la zone de saisie.
- [ ] Vidéo et message vocal reçus (#779, #1484) : « Écouter » ou « Regarder », puis « Pause », « Position » et « Couper le son » se trouvent et se lisent. Balayer vers le haut ou le bas sur « Position » avance ou recule, et la nouvelle position est lue. Pendant la lecture, noter si la position se lit toute seule. Pour un son, « Vitesse de lecture » dit la vitesse choisie (#1572) (critères 4.11 et 4.13).

## TalkBack sur Android (APK de test)

**Gestes**
- Activer : Paramètres > Accessibilité > TalkBack, ou les deux touches de volume maintenues trois secondes (raccourci à activer).
- Balayer à droite ou à gauche : élément suivant ou précédent.
- Toucher deux fois : activer.
- Toucher deux fois et maintenir : appui long.
- Commandes de lecture : choisir « Titres », puis balayer vers le haut ou le bas. Le geste qui les change dépend de la version de TalkBack (voir son tutoriel).

**Cases**
- [ ] Le parcours, étapes 1 à 9.
- [ ] Onglets du bas et ouverture d’un canal : mêmes attentes que sur iPhone, avec #170.
- [ ] Retour d’Android (geste ou bouton) : il ferme la couche du dessus, une à la fois. D’abord la feuille, puis la fenêtre, le fil et le canal ; enfin, il revient à l’onglet « Canaux ».
- [ ] Actions d’un message : toucher deux fois et maintenir ouvre la feuille « Actions du message ».
- [ ] Notifications d’un canal (#500), étape 9 : mêmes attentes que sur iPhone. Noter si TalkBack dit l’état coché de chaque niveau et lit l’annonce après un choix. Interrupteur « Ignorer les mentions @room » : noter s’il est lu « activé » ou « désactivé », et « désactivé » ou « indisponible » en sourdine.
- [ ] Taille de police (Paramètres > Affichage > Taille de police) : le texte d’Alpaga suit le réglage (#1003). Au plus grand, mêmes attentes que sur iPhone.
- [ ] Répondre d’un glissement (#963), vidéo et message vocal (#779, #1484, critère 4.13) : mêmes attentes que sur iPhone.
- [ ] Partager vers Alpaga depuis une autre app (#962) : la fenêtre « Partager dans un canal » est annoncée, ses destinations se parcourent, et le curseur arrive dans la zone de saisie du canal choisi.

## Contrastes et focus dans WebKit (app Mac, iPhone)

Les couleurs viennent des mêmes variables CSS dans tous les moteurs. DESIGN les a mesurées dans Chromium (#30, #102, #171). Les essais automatiques vérifient aussi, dans WebKit, que chaque arrêt du focus se voit, en clair et en sombre.

- [ ] Dans l’app Mac et sur l’iPhone, en clair puis en sombre, regarder ce qui dépend du moteur :
  - les bords et les indications grisées des champs ;
  - la liste déroulante « Votre serveur Tchap » ;
  - les cases à cocher et les boutons d’option des fenêtres ;
  - les barres de défilement ;
  - le contour du focus autour de la zone de saisie.
