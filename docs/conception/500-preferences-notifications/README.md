# Préférences de notification d’un canal (#500)

Dossier de conception du ticket [#500](https://github.com/SocialGouv-OpenSource/alpaga/issues/500) : « Ajout de la gestion des préférences de notification comme sur Mattermost ». **Proposition à valider : rien n’est codé.** La capture Mattermost est dans le ticket.

## En bref

- Alpaga a déjà l’essentiel de la capture : les trois niveaux par canal, la sourdine qui garde la pastille des mentions, le son et les bannières par appareil. Ce qui manque est une fenêtre qui les explique, et le réglage « ignorer @room ».
- Deux étages, dits à l’écran : **le canal** se règle pour le compte (tous les appareils, Tchap web) ; **l’appareil** se règle pour tous les canaux (fenêtre « Notifications » d’aujourd’hui).
- Bureau : une fenêtre « Notifications de #canal », ouverte par le menu du canal et par le clic droit sur sa rangée. Téléphone : la feuille « Notifications » d’aujourd’hui, complétée.
- Lot 1, sans toucher au moteur : la fenêtre et la feuille, avec les quatre niveaux, leurs explications et l’état de l’appareil.
- Lot 2, avec le moteur : « Ignorer les mentions de tout le canal (@room) », par une règle de notification sur mesure.
- Hors #500, à confirmer : réglages différents sur bureau et téléphone, suivi des fils, son par canal, arrivées et départs. Tchap n’a pas d’équivalent propre aujourd’hui.

| Bureau | Téléphone |
| --- | --- |
| ![La fenêtre « Notifications de #général » par-dessus le canal, thème clair](captures/bureau-situation-clair.png) | ![La feuille « Notifications de #général », thème sombre](captures/telephone-situation-sombre.png) |

## 1. Écart avec la capture Mattermost

« Règles du compte » : les règles de notification Matrix (*push rules*), rangées sur le serveur Tchap, lues par tous les clients. « Appareil » : `preferences.json` d’Alpaga, sur ce poste seulement.

| Réglage Mattermost | Alpaga aujourd’hui | Ce que Tchap permet proprement | Verdict |
| --- | --- | --- | --- |
| **Mute channel** (« vous verrez encore les pastilles des mentions ») | Niveau « Aucune » : canal en retrait, ni non-lu ni nombre, la pastille rouge des mentions de son nom reste (#24, #378, #391). | Règle `override` du salon, celle d’Element. | **Déjà là.** À mieux nommer et expliquer. |
| **Ignore mentions for @channel, @here and @all** | Rien par canal. `@room` prévient comme une mention. | Tchap n’a que `@room`. Element a un interrupteur pour tout le compte (règle `.m.rule.is_room_mention`), rien par salon. Une règle `override` sur mesure le fait par salon. | **Faisable, sans convention Element.** Lot 2, voir [risques](#lot-2--ignorer-room). |
| **Notify me about… All new messages** | « Tous les messages ». | Règle `room` qui notifie, celle d’Element. | **Déjà là.** |
| **… Mentions, direct messages, and keywords only (default)** | « Par défaut » et « Mentions et mots-clés ». | Règle `room` sans notification, ou aucune règle. | **Déjà là.** Les deux se valent dans Alpaga pour un canal. Ils peuvent différer dans Tchap web, qui suit le réglage général du compte pour un canal « par défaut ». |
| **… Nothing** (pas de bannière, mais non-lus et mentions visibles) | Rien d’identique : « Aucune » retire aussi les non-lus. | Pas d’action « compter sans prévenir » dans les règles. | **Pas d’équivalent.** Ne serait possible que par appareil. |
| **Thread reply notifications** (fils que je suis) | Une réponse de fil suit le niveau du canal. « Mes fils » liste les fils où l’on a participé, calculés sur l’appareil. | Le suivi des fils est MSC4306, que le SDK 0.20 sait faire. Le serveur Tchap ne l’a pas activé (`org.matrix.msc4306: false`, lu le 18 décembre 2026 sur `matrix.agent.dinum.tchap.gouv.fr/_matrix/client/versions`). | **Pas d’équivalent aujourd’hui.** Possible par appareil seulement. À confirmer. |
| **Sounds** : son activé, choix du son | « Jouer un son », par appareil, pour tous les canaux. Un seul son. | Une règle peut porter un son (`sound`), mais le choix du fichier reste à chaque client. | **Par appareil, déjà là.** Son par canal et choix du son : à confirmer, non recommandé. |
| **Desktop Notifications / Mobile Notifications** (réglages distincts, « mêmes réglages que le bureau » coché par défaut) | Le niveau du canal vaut partout. Bannières, son et aperçu se règlent par appareil, pour tous les canaux. | Les règles sont celles du compte, pas d’un appareil. | **Pas d’équivalent par canal.** Alpaga fait toujours « mêmes réglages que le bureau ». |
| **Follow all threads in this channel** | « Fils de discussion → Tous les fils » montre les fils des canaux consultés. | Rien, même avec MSC4306. | **Pas d’équivalent.** À confirmer, non recommandé. |
| Mots-clés (cités par « keywords only ») | Respectés, mais on ne les modifie que dans Tchap web. | Règles `content` ; le SDK sait les lire et les écrire (`enabled_keywords`, `add_keyword`). | **Faisable proprement.** Réglage du compte, donc dans « Notifications », pas par canal. Ticket à part. |
| Commentaire de RealVidy : ignorer « un utilisateur rejoint / quitte le canal » | Ces lignes s’affichent dans le canal, mais ne déclenchent ni bannière ni annonce du lecteur d’écran. | Element a un réglage d’affichage, pas de notification. | **Hors ticket, à confirmer.** C’est de l’affichage. |

## 2. Proposition

### Principe : deux étages, dits à l’écran

1. **Pour ce canal, sur tous vos appareils et dans Tchap web.** Le niveau et « ignorer @room » sont des règles du compte. C’est le sous-titre de la fenêtre.
2. **Sur cet ordinateur (ce téléphone), pour tous les canaux.** Bannières, son, aperçu, pastille : la fenêtre « Notifications » d’aujourd’hui, inchangée. La nouvelle fenêtre en montre l’état et y mène.

Cela remplace les blocs « Desktop » et « Mobile » de Mattermost, que Tchap ne sait pas tenir par canal.

### Bureau

Planches de tous les états : [clair](captures/bureau-etats-clair.png), [sombre](captures/bureau-etats-sombre.png). En situation : [clair](captures/bureau-situation-clair.png), [sombre](captures/bureau-situation-sombre.png).

![Les états de la fenêtre du bureau, thème clair](captures/bureau-etats-clair.png)

**Où on l’ouvre**

- Menu du titre du canal : les quatre choix rapides restent, suivis de « Préférences de notification… ».
- Menu d’une rangée de la barre latérale (clic droit, touche Menu, Maj + F10) : nouvelle entrée « Notifications… ». On règle un canal sans l’ouvrir.

**Contenu**, de haut en bas

| Élément | Libellé | Explication affichée |
| --- | --- | --- |
| Titre | Notifications de #général | Pour ce canal, sur tous vos appareils et dans Tchap web |
| Groupe de boutons radio | Me prévenir | |
| | Par défaut | Dans un canal : les mentions et vos mots-clés. |
| | Tous les messages | Une notification à chaque nouveau message. |
| | Mentions et mots-clés | Seulement quand on vous mentionne ou qu’un de vos mots-clés apparaît. Les autres messages restent comptés comme non lus. |
| | Aucune : mettre en sourdine | Ni notification ni non-lu : le canal passe en retrait dans la liste. Une mention de votre nom garde sa pastille rouge. |
| Case à cocher (lot 2) | Ignorer les mentions de tout le canal (@room) | Un message adressé à tout le canal compte comme un message ordinaire. Les mentions de votre nom vous préviennent toujours. |
| Note | Sur cet ordinateur : bannières activées, avec le son. | Lien « Notifications de cet ordinateur… » |
| Pied | Chaque choix est enregistré aussitôt. | Bouton « Terminé » |

Pas de « Annuler / Enregistrer » comme dans Mattermost : chaque choix part aussitôt, comme dans les menus et la fenêtre « Notifications » d’aujourd’hui.

**États**

| État | Ce qui change |
| --- | --- |
| Canal public ou privé | Aucune différence entre les deux. |
| Sourdine | La case @room est inactive, avec « Sans objet : le canal est en sourdine. » |
| Message direct, conversation à plusieurs | Sous-titre « Pour cette conversation… ». « Par défaut » dit « Dans un message direct : tous les messages. » Pas de case @room. La sourdine dit « la conversation passe en retrait ». |
| Notifications coupées sur l’appareil | La note passe en alerte : « Les notifications sont coupées sur cet ordinateur : ce canal ne vous y préviendra pas. » Lien « Les rétablir… ». |
| Refus du serveur | Le choix revient à sa valeur d’avant. « Réglage des notifications impossible : … » s’affiche dans la fenêtre. |
| Invitation en attente | Pas d’entrée dans les menus, comme aujourd’hui. |

### Téléphone

Planches : [clair](captures/telephone-etats-clair.png), [sombre](captures/telephone-etats-sombre.png). En situation : [clair](captures/telephone-situation-clair.png), [sombre](captures/telephone-situation-sombre.png).

![Les états de la feuille du téléphone, thème clair](captures/telephone-etats-clair.png)

- **Où on l’ouvre** : comme aujourd’hui, feuille « Options du canal » (titre du canal, ou appui long dans la liste), rangée « Notifications ».
- **Une feuille, pas une page** : quatre boutons radio, l’interrupteur « Ignorer les mentions @room » (lot 2), la rangée « Notifications de ce téléphone » avec « Activées » ou « Coupées », qui ouvre la fenêtre du téléphone.
- **Elle reste ouverte après un choix**, puisqu’elle a maintenant plusieurs réglages. Le bouton du bas dit « Fermer », comme la feuille « Qui a réagi », et non plus « Annuler » : rien n’est annulé.
- **Libellés courts** : « Par défaut » avec « Mentions et mots-clés » dessous (« Tous les messages » dans un message direct), « Aucune (sourdine) » avec « Ni notification ni non-lu ».
- Sur un petit écran, la feuille défile déjà (85 % de la hauteur au plus).

### Clavier et lecteur d’écran

Bureau

- Fenêtre : `role="dialog"`, nommée « Notifications de #général ». Le focus y entre, y reste, et revient au bouton qui l’a ouverte (titre du canal ou rangée) : le comportement des autres fenêtres (`Overlay`, `useDialogFocus`).
- Ordre de Tab : « Fermer », le groupe « Me prévenir » (un seul arrêt), la case @room, le lien de la note, « Terminé ». Échap ferme.
- Niveaux : de vrais boutons radio dans un `fieldset` dont la légende est « Me prévenir ». ↑ et ↓ changent le choix et l’enregistrent ; l’envoi attend 400 ms, pour ne pas écrire quatre fois en parcourant la liste.
- Case @room en sourdine : `aria-disabled="true"` et non `disabled`, pour rester atteignable au clavier (convention #172). Sa raison est liée par `aria-describedby`.
- Enregistrement réussi : annoncé dans la région d’état de l’app (`role="status"`), par exemple « Notifications de #général : tous les messages ». Rien de visible en plus, la coche suffit.
- Refus : le message d’erreur a `role="alert"`. Le focus ne bouge pas.
- Nouvelles entrées de menu : `menuitem`, après le groupe de `menuitemradio`. Elles disent qu’une fenêtre s’ouvre par leurs points de suspension.

Téléphone

- Feuille : `role="dialog"`, nommée par son titre. Les niveaux restent des boutons `role="radio"` dans un `radiogroup` (#387). L’interrupteur est un bouton `role="switch"` : toute la rangée est la cible, 50 px de haut au moins.
- VoiceOver et TalkBack ferment par « Fermer ». Après un choix, le curseur reste sur le choix ; l’état est annoncé comme sur le bureau.
- L’essai « les feuilles ont un bouton Annuler » (`e2e/telephone/accessibilite.spec.ts`) est à ajuster pour cette feuille.

Les deux

- Couleurs : seulement des variables de l’app, déjà vérifiées en clair et en sombre. Deux styles nouveaux : l’interrupteur du téléphone (piste à 3:1 contre le fond dans ses deux états) et la rangée de feuille sur deux lignes.
- Aucune information portée par la couleur seule : la note d’alerte a son icône et son texte, l’interrupteur sa position.
- Zoom 200 % et fenêtre basse : la fenêtre défile dans son fond, comme les autres.

### Voir la maquette

- `maquettes/bureau.html` et `maquettes/telephone.html` : planches statiques, avec un bouton clair / sombre. Elles chargent les feuilles de style de l’app par un chemin relatif ; `maquettes/maquette.css` n’ajoute que les styles nouveaux (préfixe `m500-`) et la mise en page des planches.
- Pour les voir avec la police de l’app : `npm run dev -- --port 1437 --strictPort`, puis `http://localhost:1437/docs/conception/500-preferences-notifications/maquettes/bureau.html`. Ouvertes comme fichiers, elles marchent aussi, après `npm ci` pour la police.
- `node docs/conception/500-preferences-notifications/maquettes/captures.mjs` refait les huit captures. Les captures « en situation » posent la fenêtre par-dessus le mode démo, sans modifier le code de l’app.

## 3. Découpage proposé

### Lot 1 : la fenêtre et la feuille, sans le moteur

Tout existe côté moteur : `set_notify_mode`, `notification_prefs`.

| Rôle | Travail | Fichiers |
| --- | --- | --- |
| Bureau | Fenêtre `ChannelNotificationsDialog` (nouvelle valeur de `modal`), réglée par `setNotifyMode`, note lue par `loadNotificationPrefs`. Entrée « Préférences de notification… » du menu du canal, entrée « Notifications… » du menu d’une rangée. Annonce d’état. | `src/components/Dialogs.tsx`, `Main.tsx`, `Navigation.tsx`, `src/lib/store.ts` (libellés et explications à côté de `NOTIFY_CHOICES`) |
| Téléphone | La sous-feuille « Notifications » : explications, reste ouverte, « Fermer », rangée « Notifications de ce téléphone ». | `src/mobile/Sheets.tsx`, `src/mobile/mobile.css` |
| Les deux | Essais : `e2e/bureau` et `e2e/telephone` (nom, focus, radios, retour du focus), captures de référence. Documentation : ligne du tableau du README, `docs/accessibilite/lecteurs-ecran.md`, `docs/recette.md`. | |
| Moteur | Rien. | |

Le libellé « Aucune » des menus rapides ne change pas. Seules la fenêtre et la feuille disent « Aucune : mettre en sourdine ».

### Lot 2 : ignorer @room

| Rôle | Travail | Fichiers |
| --- | --- | --- |
| Moteur | Champ `ignoreRoomMention` du canal, commande `set_room_mention_ignored(room_id, ignored)`. Essais avec le faux serveur. | `src-tauri/src/matrix.rs`, `model.rs`, `notifications.rs`, `lib.rs`, `matrix/notify_tests.rs`, `matrix/alerts_tests.rs` |
| Contrat | Type, méthode de `Backend`, pont et démo. | `src/lib/types.ts`, `tauri.ts`, `demo.ts`, `store.ts` |
| Bureau, téléphone | La case et l’interrupteur, déjà dessinés. | `Dialogs.tsx`, `Sheets.tsx` |

**Risques, à lever par un essai du moteur avant de s’engager.** Lus dans le SDK 0.20 (`notification_settings/rules.rs`) :

- La règle : `override`, conditions « ce salon » et « `m.mentions.room` vaut vrai », placée avant la règle `.m.rule.is_room_mention` du serveur.
- Elle doit garder l’action `notify`, sans son ni surlignage. Sans `notify`, le SDK (donc Alpaga et Element X) lit toute règle `override` de ce salon comme une **sourdine**.
- `set_room_notification_mode` **supprime** toutes les règles sur mesure du salon à chaque changement de niveau : le moteur doit reposer la règle après, sauf en sourdine. Elle ne survit donc pas à une sourdine : la case revient décochée.
- `chosen_by_user` (`notifications.rs`) prend toute règle posée par la personne pour une demande de bannière : il doit ignorer celle-ci.
- Dans Tchap web, la règle n’apparaît nulle part, mais elle agit. En niveau « Mentions et mots-clés », un `@room` ignoré y compte comme une notification simple, pas comme rien.
- Vieux clients sans `m.mentions` : une seconde règle sur `@room` dans le texte, à décider pendant l’essai.

Repli si l’essai déçoit : l’interrupteur d’Element pour tout le compte (`.m.rule.is_room_mention`), rangé dans la fenêtre « Notifications ».

### Hors #500 : options à confirmer

Dessinées dans l’état 6 de la planche du bureau, avec l’étiquette « À confirmer ». Chacune a sa question ci-dessous.

## 4. Questions pour Adrien

| | Question | Recommandation |
| --- | --- | --- |
| 1 | La sourdine : case à part comme Mattermost, ou quatrième niveau comme Element et Alpaga aujourd’hui ? | **Quatrième niveau**, nommé « Aucune : mettre en sourdine ». Tchap n’a qu’une valeur par salon : une case à part créerait des états contradictoires (sourdine et « tous les messages »). |
| 2 | Garder les quatre choix rapides dans le menu du canal, en plus de la fenêtre ? | **Oui.** Un clic pour couper un canal, et rien ne change pour qui s’en sert déjà. |
| 3 | « Ignorer @room » par canal (règle sur mesure, invisible dans Tchap web) ou pour tout le compte (interrupteur d’Element) ? | **Par canal**, comme la capture, en lot 2 après l’essai du moteur. Repli : pour tout le compte. |
| 4 | Des réglages différents sur bureau et téléphone pour un même canal ? | **Non.** Tchap ne le permet pas ; ce serait un réglage local, absent de Tchap web, et faux le jour où le push passe par le serveur. |
| 5 | Prévenir des réponses dans les fils où j’ai participé ? Suivre tous les fils d’un canal ? | **Pas dans #500.** Aujourd’hui ce ne serait possible que par appareil. À reprendre dans un ticket à part, quand Tchap activera le suivi des fils (MSC4306). |
| 6 | Un son par canal, ou le choix du son ? | **Non.** Le son reste un réglage de l’appareil. Le choix du son serait un ticket à part. |
| 7 | La demande de RealVidy : masquer les arrivées et les départs ? | **Hors #500.** Ces lignes ne notifient déjà pas. Si on les masque, c’est un réglage d’affichage, plutôt général (« Apparence ») que par canal. |
| 8 | Un éditeur de mots-clés dans Alpaga ? | **Oui, dans un ticket à part**, dans la fenêtre « Notifications » : c’est un réglage du compte, pas d’un canal. |
| 9 | Téléphone : la feuille reste ouverte après un choix, avec « Fermer » ? Aujourd’hui un choix la ferme. | **Oui**, dès qu’elle porte plus d’un réglage. Si le lot 2 ne se fait pas, on peut garder le comportement d’aujourd’hui. |
