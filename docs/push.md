# Notifications

Comment Alpaga prévient des nouveaux messages, sur ordinateur, sur iPhone et sur Android. Cette page décrit le fonctionnement sans passerelle de push, le seul actif aujourd’hui. La partie avec passerelle sera écrite après l’essai #203.

## En bref

- **Locales.** Les notifications sont calculées sur l’appareil. Le moteur d’Alpaga reçoit et déchiffre les messages, puis le système affiche la notification.
- **Pendant la synchronisation.** Le serveur Tchap n’envoie rien de lui-même. Alpaga prévient seulement quand il se synchronise : pendant qu’il est ouvert, et en arrière-plan quand le système le permet.
- **Pas d’Apple ni de Google.** Les services de push d’Apple (APNs) et de Google (FCM) ne voient rien passer. Alpaga ne demande aucun jeton de push et ne déclare aucun abonnement (pusher) au serveur Tchap.

## Chemin d’une notification

```
Serveur Tchap ──▶ moteur d’Alpaga, sur l’appareil ──▶ notification du système
   (synchronisation)   (déchiffrement, règles du compte)
```

1. **Réception.** Le moteur reçoit les nouveaux événements par la synchronisation, en HTTPS, comme tout client Tchap. Il déchiffre les messages des salons chiffrés.
2. **Règles du compte.** Le SDK applique les règles de notification du compte Tchap : mentions, mots-clés, messages directs, salons en sourdine. Ce sont celles des autres clients Tchap.
3. **Bannière ou pastille.** `notifications.rs` choisit entre une bannière et la pastille seule (`wants_banner`).
   - Une bannière pour une mention, un message direct, un mot-clé, un canal réglé sur « tous les messages », ou une nouvelle invitation.
   - La pastille seule pour un message ordinaire de canal.
   - Essais : `matrix/alerts_tests.rs` (#114).
4. **Pas de bannière :**
   - pour un message de plus de dix minutes, au réveil de l’ordinateur par exemple (l’iPhone fait exception en arrière-plan : voir plus bas) ;
   - pour un message arrivé plus d’une minute avant le lancement d’Alpaga ;
   - pour le canal à l’écran, quand la fenêtre a le focus ;
   - deux fois pour un même message.
5. **Contenu.**
   - **Titre :** l’auteur pour un message direct, sinon le nom du salon.
   - **Texte du message :** il n’apparaît que si « Montrer le texte des messages » est actif, ce qui est le réglage par défaut. Sinon, la bannière dit seulement « Nouveau message », « Nouveau message de … » ou « … vous mentionne ».
   - **Clé manquante :** un message dont la clé n’est pas encore là est signalé de la même façon, sans son texte.

## Pastille de l’icône

La pastille compte ce qui attend la personne (`badge_count`, #491) : les mentions, et les messages non lus des conversations privées, à deux ou à plusieurs, où chaque message compte comme une mention. C’est la somme de ce qui est rouge dans la liste des salons. Un canal réglé sur « Tous les messages » reste un canal : il compte pour ses mentions seulement ; une conversation réglée sur « Mentions et mots-clés » compte comme un canal ; un canal coupé ne compte pas. Une conversation privée où seule une réponse de fil est non lue compte pour 1 ; une conversation seulement marquée non lue ne compte pas (un point dans la liste). La liste des salons montre le même nombre, salon par salon, dans sa pastille rouge (`src/lib/unread.ts`) ; la pastille grise des autres non-lus (#358) et le point n’y comptent pas.

Le moteur refait ce compte à chaque changement de la liste des salons, donc seulement pendant qu’il se synchronise. Une déconnexion remet la pastille à zéro.

| Appareil | Ce que montre l’icône | Alpaga fermé ou en arrière-plan |
| --- | --- | --- |
| Mac, Windows, Linux | Le nombre ; sans rien à compter, un point pour les autres non-lus, selon le réglage « Pastille de l’icône d’Alpaga » (#358). | Fenêtre fermée, Alpaga tourne encore : la pastille suit. Alpaga quitté : plus de pastille à jour. |
| iPhone | Le nombre seul (`UNUserNotificationCenter.setBadgeCount`, iOS 16). iOS ne sait pas montrer de point : sans mention ni message privé, l’icône n’a pas de pastille. Il faut avoir accepté les notifications. | Le dernier nombre posé reste affiché. Il change à chaque réveil d’iOS en arrière-plan, puis à la réouverture. Une app fermée d’un balayage garde son nombre jusqu’à sa réouverture. |
| Android | Rien de plus que les notifications : Android n’a pas de nombre à poser sur une icône. Le lanceur du téléphone tire sa pastille (un point, ou un nombre selon la marque) des notifications d’Alpaga encore affichées, donc des messages qui ont eu une bannière. Alpaga retire les notifications d’un salon quand il est lu, sur ce téléphone ou ailleurs : la pastille suit alors les non-lus (voir « Android » plus bas). | Le service d’arrière-plan garde Alpaga connecté : les notifications continuent d’arriver et d’être retirées, et la pastille du lanceur avec elles. Si Android arrête Alpaga, elles restent affichées jusqu’à sa réouverture. |

Sans passerelle de push, rien ne met la pastille à jour pendant qu’Alpaga ne se synchronise pas.

## Selon l’appareil

### Ordinateur (Mac, Windows)

- **Tant qu’Alpaga tourne,** il prévient, même fenêtre fermée. Il reste alors dans la barre des menus (Mac) ou près de l’horloge (Windows).
- **Quitter Alpaga** arrête les notifications jusqu’à sa prochaine ouverture.

### iPhone (#204)

- **Au premier plan,** comme sur ordinateur.
- **En arrière-plan,** iOS réveille Alpaga de temps en temps.
  - Code : `refresh.rs`, framework BackgroundTasks, tâche `fr.gouv.social.alpaga.actualisation`.
  - À chaque passage en arrière-plan et à chaque réveil, Alpaga demande le réveil suivant, au plus tôt un quart d’heure plus tard.
  - iOS choisit le moment : de quelques minutes à plusieurs heures.
- **À chaque réveil,** la synchronisation reprend pendant 20 secondes, puis la tâche se termine (`MatrixService::catch_up`). iOS accorde une trentaine de secondes.
- **Ce qui est signalé au réveil :**
  - les messages arrivés depuis le passage en arrière-plan, datant d’un jour au plus ;
  - mais rien pour un canal déjà lu sur un autre appareil.
- **Jamais deux fois.** `preferences.json` garde l’heure jusqu’à laquelle les messages ont été vus ou signalés : un message n’est jamais signalé deux fois. Essai : `fresh_messages`.
- **Téléphone verrouillé.** Un réveil doit relire la session dans le trousseau. Elle y est lisible dès le premier déverrouillage après le démarrage du téléphone (#124).
- **Limites :**
  - une app fermée d’un balayage vers le haut n’est plus réveillée jusqu’à sa prochaine ouverture ;
  - le simulateur ne réveille jamais les apps : les réveils se vérifient sur un vrai téléphone.

### Android (#205)

- **Au premier plan,** comme sur ordinateur.
- **En arrière-plan,** un service de premier plan garde Alpaga connecté (`SyncService.kt`, type `specialUse`).
  - Il démarre quand l’app quitte l’écran avec une session ouverte.
  - Il s’arrête au premier passage en arrière-plan sans session, après une déconnexion par exemple.
- **Toujours connecté.** La synchronisation continue même après un retrait d’Alpaga des apps récentes. Elle continue aussi pendant la mise en veille d’Android (Doze), car le service garde le réseau.
- **Notification permanente.** Android l’exige en échange : « Alpaga reste connecté », sur un canal « Connexion » d’importance minimale. On peut la masquer dans les réglages du téléphone.
- **Sans écran.** Quand Alpaga n’a plus d’écran, le module de notification de Tauri ne peut plus rien afficher. `SyncService.showMessage` prend alors le relais, appelé par JNI depuis `notifications.rs`, avec le même canal et la même icône.
- **Salon lu, notifications retirées (#491).** Quand un salon est lu, dans Alpaga sur ce téléphone, sur un autre appareil ou dans Tchap web, ses notifications encore affichées sont retirées. S’il n’en reste aucune, la pastille du lanceur disparaît.
  - **Comment.** Le moteur choisit le numéro de chaque notification de message et retient son salon (`Shown`, dans `notifications.rs`). À chaque nouvelle liste des salons, il fait retirer par Android (`SyncService.cancelMessage`) celles des salons que la liste montre lus : ni non-lu, ni mention, ni invitation en attente. Une déconnexion les retire toutes.
  - **Salon par salon, pas message par message.** Tant qu’un salon garde du non-lu, toutes ses notifications restent, même celles de messages déjà lus.
  - **Pas trop tôt.** Une liste calculée moins de deux secondes après l’affichage d’une notification ne la retire pas : elle peut dater d’avant le message. Le moteur recalcule la liste une fois ce délai passé.
  - **Seulement pendant la synchronisation.** L’accusé de lecture d’un autre appareil arrive par la synchronisation, comme les messages. App au premier plan, en arrière-plan ou retirée des apps récentes : le service garde Alpaga connecté, les notifications sont retirées en quelques secondes.
  - **Alpaga arrêté par Android.** Rien ne synchronise plus : les notifications restent affichées. À la réouverture, celles des salons lus entre-temps sont retirées dès la première liste des salons : `preferences.json` garde leur numéro et leur salon. Les retirer pendant l’arrêt demanderait un push (Firebase ou UnifiedPush, avec une passerelle que le serveur Tchap appelle quand les non-lus changent), qu’Alpaga n’a pas sur Android.
  - **Ce qui reste affiché.** L’invitation refusée, le salon quitté, et l’invitation à un espace : ils ne sont plus dans la liste des canaux, ou n’y sont jamais. Ces notifications partent quand on les touche ou qu’on les balaie.
- **Limite.** Si Android arrête le processus, les notifications s’arrêtent jusqu’à la prochaine ouverture d’Alpaga (`START_NOT_STICKY`).

## Ce qui sort de l’appareil

- **Vers le serveur Tchap :** seulement la synchronisation habituelle d’un client Tchap. Les notifications n’ajoutent aucun échange.
- **Vers Apple et Google :** rien. Alpaga ne demande de jeton de push ni à iOS ni à Firebase, et n’en confie aucun au serveur Tchap.
- **Sur l’appareil :**
  - Le système garde les notifications affichées et peut les montrer sur l’écran verrouillé.
  - Sur ordinateur, « Montrer le texte des messages » retire le texte des messages des bannières.
  - Sur téléphone, les réglages du système peuvent masquer le contenu des notifications sur l’écran verrouillé.
- **Dans `preferences.json` :** sur iPhone, l’heure du dernier message vu ou signalé ; sur Android, pour chaque notification de message encore affichée, son numéro et l’identifiant de son salon (#491), effacés quand elle est retirée et à la déconnexion. Aucun contenu de message n’y est écrit, ni son auteur.

## Clés et secrets

Sans passerelle, Alpaga n’utilise aucune clé de push, ni d’Apple (APNs) ni de Google (FCM). Les seuls secrets en jeu sont ceux de toute session Alpaga, décrits dans [connexion-et-donnees.md](connexion-et-donnees.md) :

- **Jeton d’accès de la session :** dans le trousseau du système (iPhone et ordinateur), ou dans un fichier chiffré par une clé du Keystore (Android) ;
- **Clés de chiffrement des messages :** dans la base chiffrée du SDK, dont la phrase de passe est gardée avec la session.

Le réveil de l’iPhone et le service d’Android utilisent la même session que l’app au premier plan. Ils ne créent ni ne copient aucun secret.

## Avec une passerelle (à venir)

- **Principe.** Le push signale un message dès son arrivée, sans attendre un réveil. Il demande une passerelle propre à Alpaga, que le serveur Tchap appelle, car les clés de push de Tchap sont liées à l’app officielle.
- **Où on en est.** La passerelle de #54 (iPhone) existe, mais le serveur Tchap ne peut pas la joindre pour l’instant (#78). Ce que verraient la passerelle et Apple est décrit dans [donnees-personnelles.md](donnees-personnelles.md).
- **Si elle devient active,** le push serait le chemin rapide, et les réveils de l’iPhone rattraperaient ce qu’il aurait manqué.
- **Suite.** Cette partie sera complétée après l’essai #203.
