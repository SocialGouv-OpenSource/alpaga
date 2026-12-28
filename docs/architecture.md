# Architecture d’Alpaga

Alpaga est une application [Tauri 2](https://tauri.app). Elle a deux parties :

- un **moteur** en Rust (`src-tauri/`), qui parle à Tchap par [matrix-rust-sdk](https://github.com/matrix-org/matrix-rust-sdk) 0.20 et sa surcouche `matrix-sdk-ui`, celles d’Element X et des applis mobiles Tchap ;
- une **interface** en React et TypeScript (`src/`), affichée par la WebView du système : WebKit sur Mac et iOS, WebView2 (Edge) sous Windows, la WebView d’Android.

Le même code donne l’app de bureau (Mac, Windows) et l’app mobile (iOS, Android). Seule l’interface change sur téléphone, avec quelques réglages du moteur.

```mermaid
flowchart LR
  subgraph App["Alpaga"]
    UI["Interface<br/>React, dans la WebView"]
    Moteur["Moteur Rust<br/>Tauri + matrix-rust-sdk"]
    UI -- "commandes (invoke)" --> Moteur
    Moteur -- "événements" --> UI
    UI -- "images : alpaga-media://" --> Moteur
  end
  Moteur -- "HTTPS : sliding sync, API Matrix" --> Tchap[("Serveur Tchap")]
  Moteur --> Base[("Base locale chiffrée")]
  Moteur --> Trousseau[("Trousseau du système")]
  Navigateur["Navigateur"] -- "lien de retour fr.gouv.social.alpaga://sso" --> Moteur
  Moteur -- "lance, sur ordinateur" --> Iterion["iterion<br/>programme à part"]
  Iterion -- "HTTPS : messages à synthétiser" --> Modeles[("Service de modèles<br/>choisi par l’agent")]
```

## Principes

- **La page ne parle jamais à Tchap.** Tout appel réseau passe par le moteur : la page n’a ni le jeton d’accès ni les clés de chiffrement. Sa politique de sécurité (CSP, dans `tauri.conf.json`) ne lui permet d’appeler que le moteur (`connect-src ipc:`). Les images des avatars et des messages passent aussi par le moteur (protocole `alpaga-media`).
- **Le moteur est la source de vérité.** Il pousse l’état vers l’interface par des événements ; l’interface en garde une copie et la met en forme.
- **Un seul contrat entre les deux.** L’interface appelle un objet `Backend` (`src/lib/types.ts`), servi soit par le vrai moteur (`src/lib/tauri.ts`), soit par le moteur de démonstration (`src/lib/demo.ts`), qui a les mêmes écrans et des données fictives, sans réseau.
- **Comme Element.** Quand Tchap a déjà une convention (règles de notification, sections de la barre latérale, accusés de lecture des fils, liens épinglés), Alpaga reprend celle d’Element web ou d’Element X, pour que Tchap web montre la même chose.

## Moteur (`src-tauri/src/`)

| Module | Rôle |
| --- | --- |
| `lib.rs` | Démarrage : journaux, greffons Tauri (lien de retour, ouverture des liens, notifications, instance unique sur le bureau), protocole `alpaga-media`, liste des commandes. La fenêtre est créée là, d’après `tauri.conf.json` : sur le bureau, elle reprend le titre de la page. Fermer la fenêtre la cache sans quitter Alpaga. |
| `matrix.rs` | `MatrixService`, le cœur : connexion, session, synchronisation, liste des salons groupés par espace, timelines, envoi, réactions, épinglés, membres, invitations, annuaire, compte, vérification de la session. |
| `matrix/sending.rs` | Après une coupure : la synchronisation repart, sans boucler si le serveur la refuse, et les files d’envoi en pause sont relancées. |
| `matrix/http.rs` | Client HTTP du SDK, plus des pings HTTP/2 : une connexion morte après une veille est fermée en moins de 30 s, au lieu de bloquer les requêtes plusieurs minutes (#253). Une connexion inactive depuis 4 s n'est plus reprise : les serveurs de Tchap la ferment vers 5 s (#1312). |
| `matrix/threads.rs` | « Mes fils » : les fils où l’on a participé, salon par salon, gardés en mémoire seulement. |
| `matrix/receipts.rs` | Accusés de lecture et mentions non lues, rangés comme Synapse range les événements (#505) : une modification ou une réaction suit le message visé, dans la conversation principale ou dans un fil. Le module choisit l’événement de chaque accusé, et compte les mentions non lues avec la même règle. |
| `matrix/uploads.rs` | Fichiers joints envoyés (#146) : taille comparée à la limite du serveur (`m.upload.size`), envoi par la timeline en événement à part, dans le fil s’il y a lieu, chiffré dans un salon chiffré par le SDK. Envoi direct, hors de la file d’envoi : un fichier refusé ne bloque pas les messages suivants. L’avancée part vers la page (`upload-progress`). |
| `matrix/antivirus.rs` | Pièces jointes reçues : l’antivirus de Tchap (proxy `/_matrix/media_proxy/unstable/`) rend son verdict avant tout téléchargement. Les clés d’un fichier chiffré lui parviennent chiffrées pour lui seul. Seul un fichier déclaré sain est téléchargé et déchiffré par le SDK, qui le garde dans son cache chiffré. Les clés et les verdicts restent en mémoire, oubliés à la déconnexion. Un fichier sain s’enregistre dans Téléchargements, sans écraser un fichier existant (#144). Au téléphone, le moteur en écrit une copie déchiffrée dans le cache de l’app, une seule à la fois, que le système partage ou enregistre (#336). |
| `matrix/edits.rs` | Modifier et supprimer des messages, selon les droits du salon (niveaux de pouvoir). Le changement s’affiche aussitôt, puis part par la file d’envoi du salon ; le moteur attend la réponse du serveur. S’il refuse, la requête est annulée : le message redevient tel qu’il était, et l’interface affiche l’erreur. |
| `matrix/saved.rs` | Messages enregistrés : la liste dans les données du compte (`fr.gouv.social.alpaga.saved_messages`, seulement les références), retrouvée sur tous les appareils ; le texte, l’auteur et la date chiffrés dans la base locale (`StoreCipher`, clé protégée par la phrase de passe de la session). |
| `matrix/drafts.rs` | Brouillons des zones de saisie, un par canal et par fil : rangés par le SDK dans la base chiffrée du compte (`Room::save_composer_draft`), pour survivre à un redémarrage de la page ou de l’app. |
| `matrix/digest.rs` | Synthèse (#1018), côté stockage (#1020) : le service choisi et sa clé, les canaux à lire, la consigne et le rythme, puis les synthèses, le repère « vu jusqu’à » et la dernière exécution. Chaque valeur est chiffrée dans la base locale, avec la clé des messages enregistrés. Les réglages sont vérifiés avant d’être rangés. La clé du service se saisit dans la fenêtre de confirmation (`digest_confirm.rs`), jamais dans la page, et ne lui revient jamais ; elle est rangée avec l’adresse pour laquelle elle a été saisie, et ne vaut que pour elle. Une adresse jamais confirmée attend, sans servir, cette fenêtre. Les messages directs (`m.direct` ou règle `direct`), les salons ouverts aux externes, les espaces et les salons dont la règle d’accès est inconnue ne sont jamais lus (`exclusion` ; au moment de lire, `digest_read_exclusion` relit la règle sur le serveur). L’état dit l’admissibilité de chaque salon rejoint (`joinedRooms`). « Tous les canaux » retient les canaux admis au moment du choix ; un canal rejoint ensuite est à confirmer, un canal quitté sort des réglages. Le repère ne dépasse pas la synthèse la plus récente. Chaque changement part vers la page (événement `digest`), y compris quand la liste des salons change les canaux à confirmer ou exclus. L’état dit le compte dont il est (`userId`) : la page laisse un événement d’un autre compte que celui de sa session. Bureau seulement. Les commandes d’une exécution (#1021) y sont aussi ; leur travail est dans `matrix/digest/`. |
| `matrix/digest/run.rs` | Synthèse, une exécution (#1021), sur le bureau. Elle prend la place (une seule exécution à la fois, aperçu compris), lit les messages des canaux des réglages (`collect.rs`), chacun juste après avoir relu sa règle d’accès sur le serveur, en écartant ceux que la synthèse ne lit pas, lance iterion (`iterion/desktop/workflow.rs`), revalide sa sortie (`output.rs`), puis range la synthèse et avance les repères des canaux lus. Trois entrées : à la demande ; en aperçu, qui ne range rien ; et par la tâche du rythme, qui n’existe que si la synthèse est activée et regarde une fois par minute si une exécution est due (`schedule.rs`). L’aperçu et la liste des modèles emploient la clé rangée pour l’adresse des réglages, jamais une clé venue de la page. L’événement `digest` annonce le début (`running` vrai) et la fin, celle-ci avant la réponse de `digest_run_now` : dès qu’elle a reçu un événement depuis « Actualiser », la page s’en tient aux événements. Une exécution porte l’identité de sa session : après une déconnexion, « Désactiver et effacer », de nouveaux réglages, une nouvelle clé confirmée, un canal ajouté ou écarté, ou la sortie de l’app, iterion est arrêté, et elle ne range ni n’annonce plus rien. Un échec s’affiche par une phrase fixe du moteur, jamais par le texte du service ou d’iterion. |
| `matrix/digest/collect.rs` | Les messages récents des canaux des réglages, chacun lu juste après le verdict de sa règle d’accès (rendu par `run.rs`), lus sur le serveur (`Room::messages`) sans toucher au cache des conversations ouvertes. Chaque canal est remonté jusqu’à son repère, un identifiant d’événement ; à la première lecture, 24 heures environ ; jamais un message daté de plus de 7 jours. 200 messages par canal, 6 000 caractères par message, 60 000 caractères de texte et 240 000 pour le lot entier, au plus. Un canal en échec ou plus lent que 20 secondes est sauté. Les noms d’auteur et de canal ne viennent jamais d’un identifiant Matrix, et n’en portent pas. |
| `matrix/digest/recipe.rs`, `matrix/digest/digest.bot` | Ce qu’iterion reçoit : le workflow (`digest.bot`, inclus dans le moteur à la compilation) et la recette d’un lot. Les messages, la consigne et les titres déjà envoyés sont des valeurs JSON natives, jamais des chaînes : dans une chaîne, iterion remplace `$NOM` par son environnement, clé du service comprise. Un message y a six champs, sans aucun identifiant Matrix. |
| `matrix/digest/output.rs` | La sortie du modèle, revalidée par le moteur : un point ne cite que des messages du lot, dix au plus, une adresse web ou un lien de messagerie que le lot ne contient pas est retiré, les caractères invisibles aussi, et les longueurs sont coupées à leurs bornes. |
| `matrix/digest/schedule.rs` | Le rythme : quand une exécution est due (à la main, jamais ; toutes les 2 ou 4 heures ; chaque jour à une heure, lue à l’heure locale du poste), et le décalage de l’heure locale, lu par un appel du système. L’échéance compte depuis le plus récent de la dernière exécution, réussie ou non, et des derniers réglages rangés, dont l’heure est gardée dans la base : activer la synthèse ne lance rien aussitôt, et fermer l’app ne fait pas repartir l’échéance. |
| `matrix/digest/secret.rs`, `matrix/digest/model.rs` | La clé du service, rangée avec son adresse et rendue à cette adresse seulement : seul `secret.rs` la lit dans la base ; les types que ces modules se passent (lot, repères, synthèse validée). |
| `model.rs` | Données envoyées à l’interface, en JSON, champs en camelCase. Leur pendant TypeScript est dans `src/lib/types.ts`. |
| `storage.rs` | Session dans le trousseau du système : Trousseau macOS et iOS, gestionnaire d’identifiants de Windows, Secret Service sous Linux (GNOME Keyring, KWallet) ; sur Android, un fichier du dossier privé de l’app, chiffré par une clé AES-256 du Keystore Android (`SessionCipher.kt`). |
| `notifications.rs` | Bannières selon les règles de notification du compte, pastille, icône de la barre des menus (Mac) ou près de l’horloge (Windows). La pastille compte les mentions et les messages non lus des conversations privées, où chaque message compte comme une mention (#491). Quand il ne reste que d’autres messages non lus, un point le dit, si le réglage compte tous les non-lus (par défaut) : « • » dans le Dock, alpaga à point dans la barre des menus, point sur le bouton de la barre des tâches (#358). Sur iPhone, le nombre seul, posé sur l’icône de l’app par iOS ; Android n’a que la pastille que son lanceur tire des notifications ([push.md](push.md)). |
| `texte.rs` | Caractères invisibles et de mise en forme, en un seul endroit (#448) : la règle des noms sans caractère visible, celle des noms de fichiers et celle des notifications s’en servent. La page compare les siennes à la même liste (`src/lib/caracteres-invisibles.json`). |
| `media.rs` | Protocole `alpaga-media://` : avatars servis depuis le cache du SDK ou le serveur ; images des messages (la vignette, ou l’image entière avec `?full`), après le feu vert de l’antivirus. La WebView n’en garde aucune (`no-store`). |
| `sections.rs` | Sections personnelles de la barre latérale, au format d’Element web. |
| `appearance.rs` | iPhone : la fenêtre suit le thème choisi dans Alpaga (`overrideUserInterfaceStyle` sur la fenêtre UIKit), barre d’état et clavier compris. Sans effet ailleurs ; Android règle sa barre d’état dans `MainActivity.kt`. |
| `share.rs` | iPhone : la feuille de partage d’iOS (`UIActivityViewController`) pour la copie d’une pièce jointe, effacée à sa fermeture (#336). L’interface ne la propose pas encore : elle attend le cycle de vie UIScene (#469). Sous Android, `MainActivity.kt` partage cette copie par le FileProvider, limité au dossier `partage` du cache, ou l’enregistre dans Téléchargements par MediaStore. |
| `icons.rs` | Petites icônes dessinées à la volée (pastille de la barre des tâches de Windows, icône de la barre des menus du Mac). Bureau seulement. |
| `logs.rs` | Journal du bureau dans un fichier : dossier des journaux de l’app, deux fichiers de 5 Mo au plus, effacés à la déconnexion (#345). Bureau seulement. |
| `iterion.rs` | Ordinateur : iterion, le programme qui exécute les workflows d’IA. Il n’est pas livré avec l’app : le moteur le télécharge depuis les versions publiées d’iterion sur GitHub, dans les données locales de l’app (`moteurs/`), et ne le garde que s’il a la taille et l’empreinte SHA-384 épinglées dans `iterion/pin.rs` (écrit par `outils/epingler-iterion.sh`, après vérification de la signature). Il le lance dans son dossier, où il pose d’abord un `.env` vide (iterion chargerait sinon ceux du poste), avec un environnement réduit à quelques variables du système, et l’arrête passé un délai. Rien ne confine iterion : il tourne avec les droits de l’agent. L’avancée du téléchargement part vers la page (`iterion-progress`). |
| `iterion/desktop/workflow.rs` | Ordinateur : lancer un workflow d’iterion (#1021), pour la synthèse. Chaque lancement a son dossier de travail, créé puis effacé quelle que soit l’issue : iterion y écrit en clair ce qu’il reçoit. L’adresse du service de modèles et sa clé ne lui parviennent que par son environnement. Son issue se lit dans le premier document JSON de sa sortie, jamais dans son code de retour, et le moteur n’en garde que deux mots, le statut et le code. Une poignée l’arrête depuis un autre fil ; un délai dur l’arrête à 180 secondes. Le binaire installé est relu et comparé à son épinglage avant chaque lancement. Le même fichier demande au service la liste de ses modèles (`GET …/v1/models`), sans suivre de redirection. |
| `open_files.rs` | Mac et Linux : relève au lancement la limite douce des fichiers ouverts (256 pour une app lancée depuis le Finder) vers la limite dure, 10 240 au plus (#858). Sans cela, la première connexion d’un compte chargé échoue en « Too many open files ». |

### Synchronisation

- Le client Matrix (`matrix_sdk::Client`) est créé avec une base SQLite chiffrée, dans le dossier de données de l’app (`stores/<identifiant>`). Les fils de discussion y sont activés (`ThreadingSupport::Enabled`).
- `SyncService` (matrix-sdk-ui) tient la synchronisation, en *sliding sync*. Sur téléphone, elle redémarre au retour au premier plan. Elle est en mode hors ligne : après une coupure, elle attend que le serveur réponde de nouveau, puis repart. Une file d’envoi mise en pause par une coupure repart avec elle (`matrix/sending.rs`).
- `RoomListService` donne la liste des salons rejoints ; `SpaceService`, les espaces, qui deviennent les équipes. Le moteur regroupe les changements rapprochés (250 ms), recalcule la liste complète et l’envoie à l’interface (événement `rooms`). Elle part aussi dans la pastille des messages en attente.
- Le salon ouvert reçoit un abonnement, comme dans Element X : sans lui, les messages épinglés n’arrivent pas.
- Chaque canal ou fil ouvert a sa `Timeline` (matrix-sdk-ui). Le moteur la traduit en messages pour l’interface (événement `timeline`) ; l’historique se charge par 40 messages.
- Les non-lus des fils viennent de leurs propres accusés de lecture, comme dans Element : le moteur relève les fils dans les événements de chaque salon et ajoute leurs non-lus et mentions à ceux du salon.
- Un accusé de lecture va au dernier événement de sa conversation, comme Synapse la délimite : la conversation principale ne contient ni les réponses des fils ni ce qui les vise (leur modification, une réaction), que Synapse refuserait (« is not related to thread ») ; un fil contient ses réponses et ce qui les vise. Quand la cible d’une modification n’est pas connue du SDK, le moteur la demande au serveur, une fois. Les mentions non lues suivent la même règle (`matrix/receipts.rs`) : celle que porte la modification d’une réponse compte dans son fil, qui redevient non lu, pas dans la conversation principale (#505).
- Chaque salon de la liste porte aussi son nombre de messages non lus, hors fils (`unreadCount`) : le compteur du SDK, qui ne compte que les messages qu’il a reçus. Celui du serveur compte aussi les réponses des fils : il sert seulement à dire si le salon est non lu (#366). Un canal en sourdine n’a ni non-lu ni nombre (#24), sauf s’il est marqué non lu à la main. Ses fils non lus ne comptent plus dans « Fils de discussion » ni dans « Mes fils », sauf ceux dont une réponse mentionne l’utilisateur. Ses mentions sont celles des messages non lus qui le nomment de façon explicite : la règle de sourdine passant avant celles des mentions, le SDK ne les compte pas, et le moteur lit `m.mentions` dans les messages et les réponses qu’il a reçus (#378).
- La dernière position lue du compte (`m.fully_read`) est partagée avec Tchap web. Avec les messages d’un canal, le moteur donne à l’interface le premier qui la suit (`readMarker`), pour le repère « Nouveaux messages ». Quand on quitte le canal, il l’avance jusqu’au dernier message, comme Element X : le repère ne bouge pas pendant la visite (#366). Il l’avance aussi pour les canaux ouverts (pas leurs fils) quand l’app passe en arrière-plan (`Suspended` d’Android et d’iOS), que la fenêtre du bureau se ferme, et à la sortie, deux secondes au plus (#390).
- Les bannières : le SDK évalue chaque événement reçu avec les règles de notification du compte Tchap (`register_notification_handler`) ; `notifications.rs` décide de l’afficher.

### Commandes et événements

L’interface appelle le moteur par `invoke` ; chaque commande est une fonction `#[tauri::command]` qui délègue à `MatrixService`, dans `lib.rs` ou, pour « Mes fils », les modifications, les messages enregistrés et les brouillons, dans `matrix/threads.rs`, `matrix/edits.rs`, `matrix/saved.rs` et `matrix/drafts.rs`. Il y en a 65 :

| Domaine | Commandes |
| --- | --- |
| Session | `session_state`, `rooms_snapshot`, `login`, `cancel_login`, `logout` |
| Vérification et récupération | `recover`, `skip_recovery`, `verification_start`, `verification_confirm`, `verification_mismatch`, `verification_cancel` |
| Conversation | `timeline_open`, `timeline_close`, `timeline_paginate`, `send_message`, `toggle_reaction`, `mark_read`, `set_active_room` |
| Pièces jointes | `media_scan`, `media_image`, `media_save`, `media_reveal`, `media_upload_limit`, `media_send` |
| Modifier et supprimer | `message_edit`, `message_redact`, `room_rights` |
| Messages enregistrés | `saved_list`, `saved_add`, `saved_remove`, `saved_import` |
| Brouillons | `draft_load`, `draft_save` |
| Synthèse | `digest_state`, `digest_configure`, `digest_request_key`, `digest_disable`, `digest_seen`, `digest_room_include`, `digest_room_dismiss`, puis, pour une exécution (#1021), `digest_run_now`, `digest_preview`, `digest_models` (`matrix/digest.rs`) ; aucune ne reçoit de clé. Les trois dernières n’agissent que sur le bureau : sur le téléphone, elles rendent un refus. Dans la seule fenêtre de confirmation de l’adresse, `plugin:digest-confirm\|pending` et `plugin:digest-confirm\|decide` (`digest_confirm.rs`) |
| Épinglés (visio, signets) | `pin_link`, `set_pinned` |
| Fils | `threads_participated`, `threads_refresh` |
| Salons | `browse`, `join`, `leave`, `create_channel`, `direct_room`, `start_direct`, `room_settings`, `update_room_settings` |
| Rangement | `create_section`, `rename_section`, `delete_section`, `set_section_order`, `set_channel_section` |
| Membres et annuaire | `members`, `search_people`, `known_people` et `known_ignored` (lus dans la base, sans requête : `matrix/known_people.rs`), `invite`, `open_to_externals`, `set_role`, `remove_member` |
| Compte | `account`, `set_avatar`, `remove_avatar`, `set_red_list` |
| Notifications | `notification_prefs`, `set_notification_prefs`, `test_notification`, `set_notify_mode` (réglage d’un canal), `set_room_mention_ignored` (ignorer @room dans un canal, par deux règles du compte : `matrix/room_mentions.rs`) |
| Apparence | `set_window_theme` (iPhone seulement) |
| Moteur d’IA | `iterion_state`, `iterion_install` (ordinateur seulement) |

Le moteur prévient l’interface par des événements, dont : `session` (état de la session), `rooms` (liste des salons et des équipes), `timeline` (messages d’un canal ou d’un fil), `pins` (épinglés du salon ouvert), `room-meta` (règle d’accès Tchap d’un salon), `verification` (comparaison d’emojis), `open-room` (clic sur une bannière), `participated-threads` (« Mes fils »), `saved-messages` (messages enregistrés changés sur un autre appareil) et `notice` (bandeau, pour un refus du serveur arrivé tard).

Les identifiants reçus de la page (salons, personnes, événements) sont relus par les types de `ruma` avant usage ; ce que la page envoie est traité comme non sûr (voir [`securite.md`](securite.md)).

### Rejoindre un appel de groupe (#1161)

**Éteint** : aucune commande n'y mène, et l'onglet n'est pas au registre de la coque. Prévu pour le Mac.

1. `appel::join` vérifie le réglage, puis que la page d'appel est dans l'app. `matrix/appel.rs` vérifie qu'un appel est en cours et que le salon est chiffré (un état pas encore reçu vaut refus), lit le service de jetons annoncé par le serveur, puis l'adresse du serveur vidéo.
2. La coque ouvre l'onglet avec ces adresses pour seul réseau. Avant les scripts de la page, elle pose `appel/pont.js`.
3. La page parle l'« API des widgets » de Matrix. Le pont passe ses messages au moteur, qui les donne au pilote du SDK (`WidgetDriver`, option `experimental-widgets`, sur le bureau seulement). `matrix/appel/droits.rs` dit ce qu'elle peut lire et envoyer. Avant le pilote, `appel.rs` arrête ce que ces droits ne savent pas dire : une présence qui lancerait un appel. Pour juger une entrée, il lit les présences sur le serveur, par une synchronisation glissante à part, limitée à elles ; les demandes de la page attendent leur tour, dans l'ordre.
4. Le moteur suit les présences du compte dans l'appel. À la fin, il retire celles dont le serveur n'a pas confirmé le retrait.

La page est la nôtre. Côté moteur, deux fichiers lui sont propres : `appel/page.rs` (ses fichiers, ce qu'elle dit à l'app) et `matrix/appel/page.rs` (son adresse, ses réglages). Le reste sert à tout écran d'appel qui parle l'API des widgets.

Sa source est dans `src/page-appel/`, construite à part (`vite.config.appel.ts`, que `npm run build` lance) vers `dist-appel/`, que `src-tauri/tauri.macos.conf.json` joint aux ressources de l'app. `matrix-js-sdk` y tient la présence et échange les clés, `livekit-client` porte le son et l'image et les chiffre. `call.ts` mène l'appel et le retour après une coupure : on revient s'il reste quelqu'un, sinon l'appel est dit fini, sans en lancer un autre. « Reconnexion… » dure trois minutes au plus : au-delà, l'appel est dit perdu, avec « Rejoindre à nouveau ».

Le banc `outils/banc-appel/banc.mjs` met trois de ces pages dans un appel chiffré, sans serveur Tchap : la page construite, sous la politique de contenu de l'onglet, le moteur de l'app et trois clients du SDK face à un faux serveur Matrix (`appel/banc.rs`). Il rejoue une entrée refusée, une clé en retard, des départs et des coupures, et vérifie que rien ne part en clair. Par défaut le serveur vidéo y est faux (`video.ts`, à la place de `media.ts`). Avec `--livekit`, la page garde son vrai `media.ts` et parle à un serveur LiveKit que le banc lance et arrête, à l'écoute de la machine seulement (`brew install livekit`, hors du dépôt). Il se lance à la main, pas en CI.

### Ajouter une commande

1. La méthode dans `MatrixService` : dans `matrix.rs`, ou dans un module de `matrix/` pour un domaine à part (comme `edits.rs`). Ses types vont dans `model.rs` s’il en faut.
2. La fonction `#[tauri::command]`, dans `lib.rs` ou à côté de la méthode dans son module, puis ajoutée à `generate_handler!` dans `lib.rs`.
3. Le type dans `src/lib/types.ts`, la méthode dans l’interface `Backend`, puis dans `src/lib/tauri.ts` et dans `src/lib/demo.ts` : la démo doit garder les mêmes écrans.
4. Pas de nouvelle permission Tauri : les commandes de l’app n’en demandent pas, et toute fenêtre de l’app peut les appeler. Une commande réservée à une fenêtre passe par un greffon, comme `digest_confirm.rs`. Une permission de greffon se discute dans la PR (voir `src-tauri/capabilities/`).

## Interface (`src/`)

- `main.tsx` choisit l’interface : mobile sur téléphone (ou avec `?mobile` dans l’adresse), bureau sinon. Sur Mac, il ajoute la bande qui remplace la barre de titre.
- `App.tsx` affiche l’écran qui correspond à l’état de la session : chargement, connexion, attente du navigateur, synchronisation, récupération, puis l’application.
- `lib/store.ts` est le seul magasin d’état, lu avec `useStore()` (`useSyncExternalStore` de React, sans bibliothèque). Il reçoit les événements du moteur et porte les actions.
- `lib/tauri.ts` est le pont vers le moteur ; `lib/demo.ts`, le moteur de démonstration. Dans un navigateur (`npm run dev`), seul ce dernier est disponible.
- `lib/markdown.tsx` met en forme les messages, Markdown et HTML de Tchap. Le HTML reçu est analysé (`DOMParser`), filtré par une liste blanche, puis rendu en éléments React : jamais de `innerHTML`. Le seul HTML injecté tel quel est l’aperçu de la signature mail, construit par l’app (`lib/signature.ts`), lien du profil échappé.
- `lib/suite.ts` reconnaît les liens de La Suite numérique ; `lib/permalinks.ts`, les liens Tchap (`tchap.gouv.fr`, `matrix.to`) ; `lib/links.ts` ouvre les autres dans le navigateur, seulement en `http`, `https` et `mailto`.
- `lib/digest.ts` : la Synthèse (#1022) côté écran, ce que la vue tire de l’état du moteur (`DigestState`) : non-lus, points par importance, ligne d’état. Titres, résumés et extraits viennent d’un modèle et de messages d’autres comptes : ils sont rendus en texte brut, jamais en HTML ni en liens. La ligne « Synthèse » de la barre latérale n’existe que si le moteur la dit activée ; la démo ne l’active qu’avec `?synthese`, `?synthese-vide`, `?synthese-erreur` ou `?synthese-hostile` dans l’adresse. Une source dont le canal a été quitté garde le nom noté par la synthèse et ne se clique plus. Une synthèse arrivée pendant qu’on en lit une ancienne est comptée lue, la vue étant ouverte, sans venir à l’écran : « ↓ N nouvelles synthèses » y mène, comme « ↓ N nouveaux messages » dans un canal.
- `components/` : colonne des équipes et barre latérale (`Navigation.tsx`), canal et vues « Fils de discussion » et « Synthèse » (`Main.tsx`), messages (`Messages.tsx`), zone de saisie (`Composer.tsx`), panneau de droite (`RightPanel.tsx` : fil, mentions, messages enregistrés, membres), fenêtres (`Dialogs.tsx`), écrans d’accueil et de vérification (`Welcome.tsx`).

Ce que l’interface garde sur l’appareil, dans le stockage local de la WebView (clés `alpaga.*`) : le thème, le dernier serveur choisi et le filtre des fils, réglages du poste ; les sections repliées du compte et, sur ordinateur, l’identifiant du dernier canal ouvert et de son équipe (#1483), effacés à la déconnexion. Rien de secret. À la déconnexion, l’état du compte quitte aussi la mémoire (`emptyAccount` dans `store.ts`). Les messages enregistrés sont dans la base chiffrée du compte : l’interface les lit au moteur à l’ouverture de la session et lui confie chaque changement (la démo les garde en mémoire). Les brouillons aussi : chaque zone de saisie reprend le sien au moteur à l’ouverture de son canal ou de son fil, puis le lui confie peu après chaque frappe, tout de suite quand le texte est vidé (envoi) et quand l’app quitte l’écran (la démo les garde dans l’onglet du navigateur, `sessionStorage`, et dans l’app en mémoire).

## Mobile

- **Partagé** : tout le moteur, `lib/store.ts` et le nombre de la pastille d’un salon (`lib/unread.ts`, #491). Les écrans sont dans `src/mobile/` : onglets, liste des canaux, conversation en pleine page, feuilles, retour en arrière (`nav.ts`).
- **Moteur** : la session est dans le trousseau d’iOS ; sur Android, dans un fichier du dossier privé de l’app, chiffré par une clé du Keystore et exclu des sauvegardes. Sur Android, les journaux vont dans logcat et les certificats des serveurs sont vérifiés par le système (`rustls-platform-verifier`). Pas d’instance unique, d’icône de barre des menus ni de pastille dessinée : sur iPhone, iOS pose le nombre sur l’icône de l’app (#491).
- **Notifications** : locales, calculées par le moteur pendant la synchronisation. En arrière-plan, iOS réveille l’app de temps en temps (`refresh.rs`), et sur Android un service de premier plan la garde connectée (`SyncService.kt`). Pas de push : il demanderait une passerelle propre à Alpaga. Détail : [push.md](push.md).
- **Projets natifs** : générés par Tauri dans `src-tauri/gen/apple` et `src-tauri/gen/android`, puis retouchés à la main. Le README liste ces retouches.

## Journaux

Le moteur écrit ses journaux avec `tracing`, au niveau `alpaga_lib=info,matrix_sdk=warn` (variable `RUST_LOG` pour changer). Ils ne contiennent ni jeton, ni clé, ni texte de message, mais des identifiants de salons et de personnes : sur Tchap, celui d’une personne reprend son adresse e-mail, et chaque message indéchiffrable fait écrire son salon et son expéditeur. Sur iOS, ils vont dans le journal du système ; sur Android, dans logcat (`adb logcat -s alpaga`).

Sur le bureau, ils vont sur la sortie standard, visible en développement, et dans un fichier (#345, `logs.rs`) : une version installée écrit sa sortie standard dans le vide.
- **Où** : `alpaga.log`, dans le dossier des journaux de l’app. Sur Mac, `~/Library/Logs/fr.gouv.social.alpaga/`, lisible dans l’app Console ; sous Windows et Linux, `fr.gouv.social.alpaga/logs/` dans le dossier des données locales.
- **Droits** : sur Mac et Linux, le dossier en 0700 et les fichiers en 0600 : seule la session de l’agent les lit. Sous Windows, le profil de l’agent les protège.
- **Taille** : au-delà de 5 Mo, au lancement comme en cours de route, le fichier devient `alpaga.1.log` et un nouveau commence. Il reste donc au plus deux fichiers, avec les 5 à 10 derniers Mo.
- **Effacement** : à la déconnexion, et quand le serveur ferme la session. Une seule ligne reste alors, qui note la fin de session.
- **Synchronisation** : chaque changement d’état y laisse une ligne d’information (« synchronisation : en marche », « hors ligne, en attente du serveur », « à l’arrêt »…). Un incident comme #253 s’y lit sans relancer l’app.
- **Requêtes en erreur** (#735) : chaque requête au serveur qui échoue, après les relances du SDK, y laisse une ligne courte. Elle donne la méthode, le chemin sans identifiants (`{salon}`, `{événement}`, `{personne}`), le statut, la cause (erreur Matrix, ou « réponse qui n’est pas du Matrix », comme une page de pare-feu) et le nombre d’essais. Un refus (4xx) s’écrit en information, le reste en avertissement. La ligne du SDK, sans chemin et avec le corps entier de la réponse, n’est plus écrite au niveau par défaut. Un état de salon absent (404 à la lecture d’un état, par exemple un salon sans règle d’accès Tchap) n’y laisse rien : c’est une réponse ordinaire.

Pour plus de détails sur une version installée, il faut la quitter, puis la relancer depuis un terminal avec `RUST_LOG` : par exemple, sur Mac, `RUST_LOG="alpaga_lib=debug,matrix_sdk_ui::sync_service=debug,matrix_sdk::sliding_sync=debug,matrix_sdk=warn" /Applications/Alpaga.app/Contents/MacOS/alpaga`. Le fichier reçoit alors les mêmes lignes : avec `debug` ou `trace`, il peut contenir des noms de salons et de personnes, des requêtes, voire des contenus d’événements. Se déconnecter ensuite l’efface.

## Essai de démarrage d’une version

Avant la publication d’une version, la CI vérifie que l’app s’ouvre (#816 sur Mac, #817 sous Windows), sans capture ni pilotage de fenêtre. Elle lance le binaire avec la variable d’environnement `ALPAGA_ESSAI_DEMARRAGE=<fichier>` :

- l’app s’ouvre, fenêtre comprise, sans relire de session : ni trousseau, ni réseau, ni recherche de mise à jour. Elle ne passe pas la main à une instance déjà ouverte, ne redéclare pas le lien de connexion et n’écrit pas de journal dans ses dossiers ;
- la page passe en mode démo, attend que la liste des canaux et la conversation soient affichées, puis le dit au moteur ;
- le moteur écrit une ligne JSON dans le fichier, par exemple `{"pret":true,"version":"0.4.13","fenetre":true,"canaux":12,"messages":2,"ms":1840}`, et sort avec le code 0 ;
- sans nouvelle de la page au bout de 60 s, ou si la fenêtre n’est pas à l’écran, il écrit `{"pret":false,"version":"…","raison":"…"}` et sort avec le code 1. Si le fichier ne peut pas s’écrire, le code est 2.

Un binaire qui ne se lance pas ne laisse pas de fichier. L’essai prouve que le binaire se lance, que la WebView charge l’interface embarquée et que la page et le moteur se parlent ; il ne prouve pas la connexion à Tchap. Le code est dans `src-tauri/src/essai_demarrage.rs` et `start()` de `src/lib/store.ts`.

## Pour aller plus loin

- [`carte-du-code.md`](carte-du-code.md) : pour la maintenance, où chercher un bug, les zones sensibles, les essais par zone et les pièges déjà rencontrés.
- [`securite.md`](securite.md) : modèle de menace, configuration Tauri, constats des revues de sécurité.
- Le README : installation, développement, version mobile, construction et publication.
