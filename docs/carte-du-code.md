# Carte du code, pour la maintenance

Ce document sert à corriger un bug sans connaître tout le code : où chercher, ce qui est sensible, quel essai lancer, et les pièges déjà rencontrés. Il complète [`architecture.md`](architecture.md), qui explique comment l’app est construite, et [`securite.md`](securite.md).

Quand un fichier ou un essai change de nom, corrigez cette carte dans la même PR. Les nouveaux fichiers et les nouveaux essais y sont rangés en une fois, après chaque version : pour un essai plus récent, cherchez le numéro du ticket dans `e2e/`, `src/` et `src-tauri/src/`.

## Trouver le bon fichier

Alpaga a deux moitiés : le **moteur**, en Rust (`src-tauri/src/`), qui parle à Tchap, et l’**interface**, en React (`src/`), qui affiche. L’interface n’appelle jamais Tchap : elle passe par les commandes du moteur.

Pour un bug, partez de ce que la personne voit :

| Ce qui ne va pas | Où regarder d’abord |
| --- | --- |
| Un texte, un bouton, une fenêtre, le focus au clavier | `src/components/` : `Navigation.tsx` (liste des canaux), `Main.tsx` (en-tête, canal, vues « Fils de discussion » et « Synthèse »), `Messages.tsx`, `Composer.tsx` (zone de saisie), `RightPanel.tsx` (fil, recherche, mentions), `Dialogs.tsx` (toutes les fenêtres, sauf l’assistant et les réglages de la Synthèse : `DigestSetup.tsx`), `usePeople.ts` (recherche de personnes ; ses règles : `src/lib/people.ts`), `useThreads.ts` (fils de l’équipe ouverte), `CallBanner.tsx` (bandeau de l’appel de groupe), `LinkedMessages.tsx` (carte d’un message sous son lien), `ErrorReports.tsx` (fenêtre des rapports d’erreur) |
| Le même défaut sur téléphone seulement | `src/mobile/` : `Home.tsx`, `ChannelScreen.tsx`, `Sheets.tsx` (feuilles du bas), `swipeReply.ts` (glisser pour répondre), `nav.ts` |
| Un état faux à l’écran (non-lu, brouillon, canal ouvert) alors que le serveur a raison | `src/lib/store.ts`, le seul magasin d’état de la page |
| Une donnée fausse dès qu’elle arrive du moteur | le module du moteur qui la produit (tableau plus bas), et `model.rs`, qui la décrit |
| Ça marche en démo (`npm run dev`) mais pas dans l’app, ou l’inverse | `src/lib/tauri.ts` (vrai moteur) contre `src/lib/demo.ts` (moteur de démonstration) : les deux servent le même contrat, `Backend`, dans `src/lib/types.ts` |
| Un message d’erreur du serveur | le journal de l’app, lignes « requête en erreur » et « requête refusée » (`journal_requetes.rs`), puis le module qui fait la requête |

### Le moteur (`src-tauri/src/`)

| Module | Rôle |
| --- | --- |
| `lib.rs` | Démarrage de l’app, greffons Tauri, fenêtre, et presque toutes les commandes (`#[tauri::command]`), qui délèguent à `MatrixService` |
| `matrix.rs` | `MatrixService`, le cœur : connexion, session, synchronisation, liste des salons, conversations, envoi, membres, compte, vérification. Le plus gros fichier : cherchez-y par nom de fonction |
| `model.rs` | Les données envoyées à la page (leur pendant TypeScript : `src/lib/types.ts`) |
| `storage.rs` | La session dans le trousseau du système |
| `identite.rs` | L’identifiant de cette compilation, donné par `build.rs` : l’entrée du trousseau et le lien de retour en dépendent. Une version d’essai (`tauri.essai.conf.json`) a le sien, et vit à côté de l’app publiée |
| `notifications.rs`, `toast.rs`, `icons.rs` | Bannières, pastille de l’icône, icône de la barre des menus |
| `heures.rs`, `heure_locale.rs` | Les heures où l’agent veut être prévenu (#1813) ; le décalage de l’heure locale de l’appareil |
| `sound.rs` | Linux : le son choisi pour les bannières, gardé dans les réglages ; la page joue le son (`lib/notifySound.ts`), sauf si le bureau supprime la bannière. Mac et Windows gardent le son du système |
| `updates.rs` | Mise à jour automatique de l’app de bureau |
| `launches.rs` | Écran de secours : la note de chaque lancement, et le moteur qui attend le choix de l’agent |
| `rapports.rs`, `rapports/envoi.rs` | Rapports d’erreur, éteints sans adresse de serveur à la construction (#1690) : ce qui est relevé d’un plantage ou d’une erreur, sans aucun texte libre ; le crochet de panique ; le choix de l’agent ; l’envoi au serveur, champ par champ |
| `media.rs` | Protocole `alpaga-media://` : avatars et images servis à la page |
| `iterion.rs`, `iterion/pin.rs` | Ordinateur : iterion, le programme des workflows d’IA, téléchargé à la demande, vérifié par son empreinte épinglée, puis lancé |
| `iterion/desktop/workflow.rs` | Ordinateur : lancer un workflow d’iterion pour la synthèse, dans un dossier de travail effacé ensuite ; l’arrêter ; lire son issue ; demander au service la liste de ses modèles (#1021) |
| `logs.rs`, `journal_requetes.rs` | Journal du bureau dans un fichier ; une ligne par requête en erreur |
| `open_files.rs` | Mac et Linux : la limite des fichiers ouverts, relevée au lancement |
| `navigation.rs`, `browser.rs` | La fenêtre ne quitte jamais l’app ; les liens s’ouvrent dans le navigateur du système |
| `digest_confirm.rs` | Synthèse : la fenêtre à part où l’agent confirme l’adresse du service et saisit sa clé (page `confirmer-adresse.html`, script `src/confirmer-adresse.ts`), son garde de navigation (sa seule page), et son greffon intégré, que seule sa capacité (`capabilities/digest-confirm.json`) permet |
| `zoom.rs` | Taille du texte de la fenêtre principale : menu Présentation du Mac, raccourcis Ctrl de Windows et Linux (`window_zoom`, qui ne règle que la fenêtre qui l’appelle) |
| `autofill.rs` | Windows : efface une fois les mots que la saisie automatique de WebView2 avait gardés (#1129) |
| `capture.rs` | Micro, caméra et partage d’écran refusés à toute page de la fenêtre (#875) ; le micro accordé sur Mac pour un message vocal, et repris à sa fin (#964) |
| `coque.rs`, `coque/` | Les onglets à côté du chat : ce qu’une page intégrée déclare et ce qui lui est refusé (`declaration.rs`, `regles.rs`), la liste des onglets (`coque.rs`), les données d’un service que le moteur lit pour une page, sans lui en donner l’adresse ni la clé (`source.rs`), la vue native sur Mac et sous Windows (`vue.rs`), la page ouverte en plein écran au lancement si le poste le demande (`lancement.rs`). La barre est dans `src/coque/`. Les intégrations sont dans `registre.rs` ; toutes sont réservées : sans leur clé dans le fichier du poste, ni case ni onglet (#1163, #1164, #1165, #1246) |
| `parc.rs`, `parc/` | « Le PARC », un mur de produits dans un onglet : lit `parc.json` sur le poste, ou les produits d’une table Grist si le poste a un `grist.json` (`parc/grist.rs`), sinon montre un jeu inventé et le dit. Sa page (`parc/`) est embarquée telle quelle, sans passer par Vite. `relecture.js` dit quand elle se relit seule. La voix (`parc/voix.rs`) est derrière la fonction Cargo `voix`, éteinte ; seul `parc/voix/moteur.rs` touche sa bibliothèque C++ |
| `appel.rs`, `appel/` | L’appel de groupe dans un onglet, éteint par défaut (#1161) : ce que la coque lui accorde, son réseau, sa fermeture. `page.rs` : ce qui est propre à la page d’Alpaga. `pont.js` : le script posé dans la page |
| `sections.rs` | Sections personnelles de la barre latérale, au format d’Element |
| `texte.rs` | Caractères invisibles, une seule liste pour le moteur et la page |
| `app_menu.rs` | Mac : la barre des menus |
| `app_group.rs`, `appearance.rs`, `backup.rs`, `refresh.rs`, `share.rs` | iPhone seulement |
| `moteur.rs` | Le moteur sans Tauri, pour la version terminal (`tui/`) |

Dans `matrix/`, un module par domaine :

| Module | Rôle |
| --- | --- |
| `sso.rs`, `host.rs`, `http.rs` | Retour du navigateur à la connexion ; ce que le moteur demande à l’app ; client HTTP |
| `other_server.rs` | Connexion par mot de passe à un serveur hors Tchap, si le fichier du poste ou une version d’essai le permet (`autre_serveur.rs`, à côté de `matrix/`) |
| `sending.rs`, `wake.rs` | Reprise après une coupure, une veille ou un changement de réseau |
| `session_tasks.rs` | Tâches lancées au fil de la session (ouverture d’un canal, nom inconnu, mention reçue) : elles s’arrêtent avec elle. Les lancer par `spawn_in_session`, pas par `tauri::async_runtime::spawn` |
| `sync_loops.rs` | Service de synchronisation, et le départ de ses deux boucles. L’arrêter par `sending::stop_sync`, jamais par `sync.stop()` : l’ordre peut s’y perdre |
| `receipts.rs` | Accusés de lecture et mentions non lues |
| `room_rows.rs`, `access_rules.rs` | Liste des salons sans tout recalculer ; règles d’accès Tchap (étiquette EXT) |
| `leaving.rs` | Quitter un canal ou une équipe, refuser une invitation : ce seul salon, jamais ses anciennes versions. `clippy.toml` refuse `Room::leave` du SDK |
| `left_rooms.rs` | Canaux quittés ailleurs : à chaque reprise de la synchronisation, les salons rejoints d’après la base sont comparés à ceux du serveur. Au lancement, les invitations que la base gardait lui sont redemandées |
| `known_people.rs` | Personnes connues, pour les recherches de personnes : les membres des canaux, lus dans la base sans requête au serveur |
| `replaced.rs` | Canaux remplacés par une nouvelle version : sortis de la liste quand la suite est rejointe et dans les mêmes équipes, et donnés à part (`replaced`) |
| `appel.rs`, `appel/` | Rejoindre un appel de groupe (#1161), sur le bureau : service de jetons, serveur vidéo, présence du compte. `droits.rs` : ce que la page d’appel peut lire et envoyer. `appareils.rs` : de quel appareil vient une clé, et à quels appareils elle part. `page.rs` : son adresse et ses réglages |
| `compose.rs`, `edits.rs`, `uploads.rs` | Contenu des messages envoyés ; modifier et supprimer ; fichiers joints |
| `history.rs` | Historique des modifications d’un message, lu sur le serveur |
| `linked.rs` | Le message visé par un lien, pour la carte montrée sous le lien (#1814) |
| `photos.rs`, `videos.rs` | Photos et vidéos envoyées sans leur position ni leurs métadonnées |
| `antivirus.rs` | Pièces jointes reçues : jamais téléchargées avant le feu vert de l’antivirus de Tchap ; hors de Tchap, sans antivirus, jamais avant un clic |
| `unmarked.rs` | Texte d’un message sans ses marques de mise en forme, pour les citations et les notifications. La page a sa version (`quotePreview`) ; les deux lisent les exemples de `src/lib/sans-marques.json`, et ceux de `src/lib/citation-de-repli.json` pour la citation de repli d’une réponse (`strip_reply_fallback`, `stripReplyFallback`) |
| `turns.rs` | L’ordre des envois : dans un canal, un message n’en double pas un autre avant la file d’envoi du SDK |
| `opengraph.rs`, `previews.rs` | Aperçus de liens : lecture de la page par l’expéditeur ; aperçus joints aux messages |
| `threads.rs`, `mentions.rs`, `reminders.rs`, `saved.rs`, `drafts.rs` | « Mes fils », mentions récentes, rappels, messages enregistrés, brouillons |
| `search.rs` | Recherche : index local chiffré |
| `trust.rs` | L’appareil qui a chiffré un message : signalé si son propriétaire ne l’a pas vérifié (#1730) |
| `digest.rs` | Synthèse : réglages, clé du service et synthèses, chiffrés dans la base du compte ; adresse en attente de confirmation et jeton de l’enregistrement montré ; canaux jamais lus (`exclusion`, `digest_read_exclusion` à chaque lecture), admissibilité de chaque salon, canaux à confirmer du mode « Tous » ; annonce quand la liste des salons les change ; les commandes `digest_*` |
| `digest/run.rs` | Synthèse, une exécution (#1021) : la place (une seule à la fois), les canaux écartés au moment de lire, la collecte, le lancement d’iterion, le rangement, l’aperçu, la liste des modèles, la tâche du rythme, les arrêts, et les phrases d’un échec |
| `digest/choice.rs` | Le choix du modèle (#1670) : ceux que la page propose, et le DeepSeek le plus récent, retenu à la confirmation de la clé |
| `digest/collect.rs` | Les messages récents des canaux admis, lus sur le serveur ; les noms envoyés au modèle |
| `digest/recipe.rs`, `digest/digest.bot` | Ce qu’iterion reçoit : la recette d’un lot, et le workflow avec son prompt |
| `digest/output.rs` | La sortie du modèle, revalidée avant d’être rangée |
| `digest/schedule.rs` | Quand une exécution est due, à l’heure locale du poste (`heure_locale.rs`) |
| `digest/secret.rs`, `digest/model.rs` | La clé du service et son adresse, seul lecteur de la clé rangée ; les types du lot, des repères et de la synthèse validée |
| `room_mentions.rs`, `pushers.rs` | Ignorer @room dans un canal ; diagnostic du push |
| `startup.rs`, `memory.rs` | Mesures du démarrage et de la mémoire (moteur et page), dans le journal |

### L’interface (`src/`)

- `App.tsx` choisit l’écran d’après l’état de la session ; `main.tsx` choisit bureau ou téléphone.
- `components/Protection.tsx` : une erreur d’affichage n’emporte que sa zone (canaux, conversation, panneau, fenêtre, onglet du téléphone), avec « Réessayer » (#1694). Une nouvelle grande zone s’entoure de `Protection`.
- `page-appel/` : la page d’un appel de groupe, à part de l’interface (#1161) : elle ne l’importe pas, et l’interface ne l’importe pas. `call.ts` (le déroulé), `devices.ts` (micro et caméra), `presence.ts`, `matrix.ts`, `keys.ts` et `media.ts` (clés et chiffrement), `encryption.ts` (rien ne part avant que le chiffrement soit confirmé), `screen.ts` (ce qu’elle montre).
- `lib/store.ts` : l’état et toutes les actions. Les composants le lisent avec `useStore()` et n’appellent jamais le moteur eux-mêmes.
- `lib/types.ts` : le contrat `Backend`. `lib/tauri.ts` l’appelle par `invoke` ; `lib/demo.ts` le simule.
- `lib/markdown.tsx` : mise en forme des messages, sans jamais injecter de HTML reçu.
- `lib/highlight.ts` : coloration des blocs de code (highlight.js, chargé à part). Sa sortie est relue en texte et en classes `hljs-…`, jamais injectée.
- Le reste de `lib/` : de petites fonctions pures, chacune avec son fichier d’essais à côté (`x.ts`, `x.test.ts`).

### Ajouter ou changer une commande

Une commande touche toujours six endroits : la méthode de `MatrixService`, la fonction `#[tauri::command]`, la liste `generate_handler!` de `lib.rs`, puis `types.ts`, `tauri.ts` et `demo.ts`. En oublier un donne une erreur de compilation, sauf `generate_handler!` : la commande n’existe alors pas, et l’erreur n’apparaît qu’à l’appel. Le détail est dans [`architecture.md`](architecture.md#ajouter-une-commande).

## Les flux principaux

| Flux | Chemin dans le code |
| --- | --- |
| **Connexion** | `Welcome.tsx` → `login` (`store.ts`) → `MatrixService::login` (`matrix.rs`) ouvre le navigateur sur le SSO de Tchap → le lien de retour `fr.gouv.social.alpaga://sso` arrive dans `lib.rs` (`on_open_url`) → `matrix/sso.rs` → la session est rangée par `storage.rs` |
| **Relance** | `lib.rs` appelle `MatrixService::restore` : la session est relue dans le trousseau, la base locale chiffrée rouverte, puis `MatrixService::start` lance les tâches de fond |
| **Synchronisation** | `SyncService` du SDK (sliding sync) → `rooms_task` recalcule la liste (`build_rooms_update`, `room_rows.rs`) → événement `rooms` → `onRooms` dans `store.ts` |
| **Conversation** | `openChannel` (`store.ts`) → `timeline_open` → le moteur traduit la `Timeline` du SDK en messages → événement `timeline` |
| **Droits d’un canal ouvert** (#1681) | Le SDK range `m.room.power_levels`, puis le gestionnaire (`matrix.rs`, `SyncRoomPowerLevelsEvent`) le passe à `rights_changed` → événement `room-rights`, salon ouvert ou en train de s’ouvrir → `rightsChanged` dans `store.ts` relit `room_rights` et fait avancer `membersVersion` (panneau « Membres », mentions) |
| **Envoi** | `Composer.tsx` → `send` (`store.ts`) : commandes « / » (`lib/commands.ts`), fichiers joints, puis `send_message` → `compose.rs` → file d’envoi du SDK |
| **Lecture** | `markReadSoon` (`store.ts`) → `mark_read` → `receipts.rs` choisit l’événement de l’accusé |
| **Chiffrement et vérification** | Tout est dans le SDK. Le moteur ne fait que le piloter : `recover` (clé de récupération ; pourquoi elle n’a pas suffi : `matrix/key_refusal.rs`), `verification_*` (comparaison d’emojis, `lib/sas.ts`), `recovery_task`, `verification_task` |
| **Notifications** | Le SDK évalue chaque événement avec les règles du compte (`register_notification_handler`, `matrix.rs`) → `notifications.rs` décide d’afficher une bannière et calcule la pastille |
| **Mise à jour automatique** | `startUpdateChecks` (`store.ts`), par le contrat `Backend` → `update_check` (`updates.rs`) lit le `latest.json` de la dernière version, et écarte celle que ce macOS n’ouvrirait pas (`minimumMacOS`, écrit par `outils/assembler-latest-json.sh`) → `update_install` vérifie la signature, installe et relance |
| **Synthèse** (ordinateur, #1021) | `digest_run_now`, `digest_preview` ou la tâche du rythme (`digest_rhythm`), dans `matrix/digest/run.rs` → `digest_begin` prend la place et l’annonce → `collect` (`digest/collect.rs`) lit les messages → `recipe` (`digest/recipe.rs`) fait la recette → `workflow::launch` (`iterion/desktop/workflow.rs`) lance iterion, qui parle au service de modèles → `validated` (`digest/output.rs`) revalide la sortie → `digest_settle` range, libère la place et annonce (événement `digest`). Dans la page, « Actualiser » et « Essayer » appellent les deux premières (`store.ts`) |

## Les zones sensibles

Une erreur à ces endroits déconnecte les agents, perd des données ou expose des secrets. Le ticket #820 en fait une liste lue par la CI, pour que la PR de version signale d’elle-même ce qui y a changé.

| Zone | Fichiers | Pourquoi c’est sensible |
| --- | --- | --- |
| Connexion et SSO | `matrix/sso.rs`, `matrix/other_server.rs`, `autre_serveur.rs`, `matrix/host.rs`, `matrix/http.rs`, `navigation.rs`, `login` et `logout` dans `matrix.rs`, `Welcome.tsx`, `lib/servers.ts` | Un lien de retour mal vérifié donnerait une session à un tiers ; une erreur empêche tout le monde de se connecter |
| Session et trousseau | `storage.rs`, `identite.rs`, `build.rs`, `tauri.essai.conf.json`, `tauri.essai-voix.conf.json`, `restore` et `session_watch_task` dans `matrix.rs`, `SessionCipher.kt` (Android) | Le jeton d’accès ne doit jamais sortir du trousseau, ni aller dans un journal ou vers la page ; un autre identifiant dans l’app publiée déconnecterait tout le monde |
| Chiffrement et clés | `recover`, `verification_*` dans `matrix.rs`, `lib/sas.ts`, les versions de `matrix-sdk`, `vodozemac`, `ruma` dans `Cargo.lock` | Une régression rend les messages illisibles, parfois sans retour possible |
| Stockage local | la base du SDK et sa phrase de passe (`matrix.rs`), `matrix/saved.rs`, `matrix/search.rs`, `matrix/drafts.rs`, `matrix/digest.rs` et `matrix/digest/secret.rs` (clé d’un service tiers), `matrix/digest/model.rs` (la dernière exécution et les repères, dans une seule valeur), `backup.rs` | Tout ce qui est écrit sur le disque est chiffré ; un changement de format doit relire l’ancien, ou l’abandonner proprement. Une exception, le temps d’un lancement : le dossier de travail d’iterion, en clair |
| Mise à jour automatique | `updates.rs`, `tauri.conf.json` (clé publique, adresses), `outils/preparer-mise-a-jour.sh`, `build.yml`, `version.yml`, `outils/commit-de-version.sh` (le commit qui reçoit l’étiquette, #1833) | Une mise à jour cassée ne se répare pas par une mise à jour : il faut que chaque agent réinstalle. Jamais `AppHandle::restart` : il endort un fil du moteur et peut figer l’app (#1899) |
| Moteur d’IA téléchargé | `iterion.rs`, `iterion/pin.rs`, `iterion/desktop/workflow.rs`, `outils/epingler-iterion.sh` | Alpaga lance ce programme sur le poste de l’agent : seul le binaire épinglé, à l’octet près, doit pouvoir tourner. Pour une synthèse, il reçoit la clé du service dans son environnement et les messages dans son dossier de travail, qui doit disparaître après chaque lancement |
| Synthèse : ce qui sort de l’appareil (#1021) | `matrix/digest/run.rs`, `collect.rs`, `recipe.rs`, `digest.bot` et `secret.rs`, dans `matrix/digest/` | Des messages, ceux des salons chiffrés compris, partent vers un service tiers choisi par l’agent. Ni la clé du service ni un identifiant Matrix ne doivent s’y glisser, la clé ne doit partir que vers son adresse, et aucun canal exclu (message direct, salon ouvert aux externes, règle inconnue) ne doit être lu |
| Droits de la page | `tauri.conf.json` (CSP), `src-tauri/capabilities/`, `digest_confirm.rs` et `build.rs` (greffon de la fenêtre de confirmation), `zoom.rs` | La page n’a le droit d’appeler que le moteur ; l’élargir ouvre l’app à ce qu’un message peut contenir. Donner à `main` les permissions `digest-confirm:*` laisserait un script injecté confirmer sa propre adresse de synthèse ; lui rendre `core:default`, `set_webview_zoom` ou `set_theme` lui laisserait déformer la fenêtre de confirmation. Une commande de l’app qui recevrait une clé du service la laisserait choisir le compte qui reçoit les messages |
| Contenu reçu | `src-tauri/ruma-html` (copie de la bibliothèque qui lit la mise en forme, avec des limites : voir son `COPIE.md`), `src-tauri/ruma-events` (copie de celle qui décrit les événements, pour la durée des appels : voir son `COPIE.md`), `src-tauri/ruma-common` (copie de celle qui applique les règles de notification : voir son `COPIE.md`), `outils/copies-ruma.sh` (ces trois copies sont prises par git, à un commit fixe), `lib/markdown.tsx`, `matrix/antivirus.rs`, `matrix/previews.rs`, `matrix/unmarked.rs`, `media.rs`, `matrix/digest/output.rs` (la sortie du modèle de la synthèse) | Ce contenu vient d’autres comptes, peut-être malveillants ; la sortie du modèle vient d’un service tiers qui a lu leurs messages |
| Partage reçu d’une autre app | `IncomingShares.kt` (Android), `mobile/incoming.ts` | N’importe quelle app peut y envoyer une adresse, un nom, une taille ou un type mensongers ; seul le système de contenus lit l’adresse, et jamais chez Alpaga |

Une PR qui touche une de ces zones le dit dans sa description, et se fait relire avant fusion.

## Essayer

Tout se lance depuis la racine du dépôt. `npm run verifier` joue l’ensemble, comme la CI ; `outils/verifier.sh moteur`, `interface`, `chromium` ou `webkit` n’en jouent qu’une partie. `tui` et `outils` s’y ajoutent quand on les nomme : la TUI, et les essais des scripts. `task` (go-task, fourni par devbox) liste toutes les commandes.

| Quoi | Commande |
| --- | --- |
| Un essai du moteur | `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib nom_de_l_essai` |
| Tous les essais du moteur | la même, sans nom (environ 30 s une fois compilé ; la première compilation prend une dizaine de minutes) |
| Le moteur tel qu’il est livré | `cargo check --manifest-path src-tauri/Cargo.toml --locked --lib` : du code n’est pas compilé dans les essais (`cfg(not(test))`) |
| La TUI | `outils/verifier.sh tui` ; les essais d’un module sont dans son fichier, comme `tui/app/src/endroit.rs` (canal rouvert au lancement) ou `brouillons.rs` |
| Les essais des scripts de `outils/` | `outils/verifier.sh outils`, ou un seul : `outils/nom.essai.sh` |
| Un essai de l’interface | `npx vitest run src/lib/fichier.test.ts` |
| Tous les essais de l’interface | `npm test` |
| Un essai de navigateur | `npm run build`, puis `npx playwright test e2e/bureau/fichier.spec.ts --project=bureau-chromium` |
| Contre un vrai serveur Matrix | `outils/synapse-essai.sh demarrer`, puis les essais `reel_*` (voir `matrix/reel_tests.rs`) |
| Toute la synthèse | `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib matrix::digest`, puis la même avec `iterion::desktop::workflow` |
| Sur le vrai iterion, à la main | `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib -- --ignored vrai_iterion` : télécharge iterion (environ 160 Mo), sur Mac ou Linux. Ce qu’iterion fait d’une sortie hors schéma : `vrai_iterion_laisse_passer_un_points_qui_n_est_pas_un_tableau`, `vrai_iterion_fait_corriger_un_champ_type_hors_schema_deux_fois_au_plus` |

Les essais de navigateur portent sur le build (`dist/`) : après un changement de l’interface, relancez `npm run build`. Les projets sont `bureau-chromium`, `bureau-webkit`, `android-chromium` et `iphone-webkit` ; `e2e/commun/` tourne dans les quatre.

Les essais du moteur parlent à un faux serveur (`MatrixMockServer`, banc d’essai dans `matrix/session_tests.rs`), sans réseau. Ceux de l’interface et des navigateurs tournent sur le moteur de démonstration.

### Les essais, zone par zone

| Zone | Moteur (`src-tauri/src/matrix/`) | Interface (`src/lib/`) | Navigateurs (`e2e/`) |
| --- | --- | --- | --- |
| Connexion, session, relance | `session_tests.rs`, `key_recovery_tests.rs`, `panne_tests.rs` (serveur en panne au lancement) | `store-session.test.ts`, `components/Attente.test.tsx` | `commun/connexion.spec.ts` |
| Vérification de la session | `verification_tests.rs`, `reel_tests.rs` (contre un vrai serveur) | `store.verification.test.ts` | `commun/verification.spec.ts` (démo ouverte avec `?session-a-verifier`) |
| Liste des salons, non-lus | `rooms_tests.rs`, `unread_tests.rs`, `notify_tests.rs`, `left_rooms.rs`, `leaving.rs`, `replaced.rs` | `sections.test.ts`, `unread.test.ts`, `store.unread.test.ts`, `store.dernier-canal.test.ts` (canal rouvert au lancement), `store.gone.test.ts`, `store.replaced.test.ts` | `bureau/liste-non-lus.spec.ts`, `bureau/canal-remplace.spec.ts`, `bureau/pastille.spec.ts`, `bureau/marquer-lu.spec.ts`, `bureau/sections.spec.ts`, `bureau/canal-suivant.spec.ts`, `bureau/invitations.spec.ts`, `bureau/tiroir.spec.ts`, `telephone/options-equipe.spec.ts` |
| Messages, fils, lecture | `messages_tests.rs`, `ouverture_tests.rs` (canal qui attend le serveur), `threads_tests.rs`, `receipts_tests.rs`, `state_messages_tests.rs`, et les essais de `history.rs` | `rows.test.ts`, `readmarker.test.ts`, `store.threads.test.ts`, `components/useThreads.test.tsx`, `store.message-du-fil.test.ts` (du fil au message qui l’a lancé), `store.fil-ouvert.test.ts` (fil gardé d’un canal à l’autre) | `bureau/parcours.spec.ts`, `bureau/fil-ouvert.spec.ts`, `bureau/repere-nouveaux.spec.ts`, `bureau/date-collee.spec.ts`, `bureau/actions-message.spec.ts`, `bureau/transferer.spec.ts`, `bureau/sondages.spec.ts`, `bureau/enregistres.spec.ts`, `bureau/fils-affiches.spec.ts`, `telephone/actions-message.spec.ts`, `telephone/glisser-repondre.spec.ts`, `telephone/onglets.spec.ts`, `commun/historique.spec.ts` |
| Envoi, zone de saisie | `messages_tests.rs`, `drafts_tests.rs` | `commands.test.ts`, `store.commands.test.ts`, `mentions.test.ts`, `store.mentionable.test.ts`, `drafts.test.ts` | `bureau/commandes.spec.ts`, `bureau/commandes-effets.spec.ts`, `bureau/mise-en-forme.spec.ts`, `bureau/mentionner.spec.ts`, `bureau/qui-ecrit.spec.ts`, `bureau/apercu-lien.spec.ts`, `commun/brouillons.spec.ts`, `commun/envoi-en-cours.spec.ts`, `commun/emoji.spec.ts`, `commun/emoji-chargement.spec.ts` |
| Pièces jointes | `files_tests.rs`, et les essais de `antivirus.rs`, `photos.rs`, `videos.rs` | `attachments.test.ts`, `store-uploads.test.ts` | `commun/pieces-jointes.spec.ts`, `bureau/replier-images.spec.ts`, `bureau/visionneuse.spec.ts`, `telephone/visionneuse.spec.ts` (image en grand), `bureau/textes-entiers.spec.ts`, `telephone/textes-entiers.spec.ts` (noms longs), `commun/fichiers-refuses.spec.ts`, `telephone/envoyer.spec.ts` |
| Largeur de la liste des canaux (`lib/sidewidth.ts`, #1677) | | | `bureau/largeur-liste.spec.ts` |
| Pastilles « Lu par » qui tombent | | `components/readerFall.test.ts` | `commun/lu-par.spec.ts` (démo ouverte avec `?lectures`) |
| Partage reçu d’une autre app (Android) | | `incoming.test.ts` | `telephone/partage-recu.spec.ts` ; la copie d’Android (`IncomingShares.kt`) se vérifie à la recette |
| Message vocal | essais de `capture.rs` et `uploads.rs` | `VoiceRecorder.test.ts` | `bureau/message-vocal.spec.ts` |
| Lecteur des sons et des vidéos (`MediaPlayer.tsx`) | | `format.test.ts` | `bureau/lecture-media.spec.ts`, `telephone/lecteur.spec.ts`, `telephone/media-illisible.spec.ts` |
| Aller à une date | les essais de `dates.rs` | `commands.test.ts` | `bureau/aller-a-une-date.spec.ts` |
| Carte du message visé par un lien (#1814) | les essais de `linked.rs` | `components/LinkedMessages.test.tsx` | `commun/lien-vers-un-message.spec.ts` |
| Sondages | `polls_tests.rs` | | `telephone/sondage.spec.ts` |
| Rappels | `reminders_tests.rs` | | `bureau/parcours.spec.ts`, `telephone/rappels.spec.ts` |
| Aller au message depuis une couche du téléphone : enregistrés, rappels, épinglés (#1538) | | `store.layers.test.ts` (l’interface d’un téléphone, les épinglés compris) ; le panneau qui reste au bureau, dans `store.timelines.test.ts` | `telephone/actions-message.spec.ts`, `telephone/rappels.spec.ts` |
| Synthèse (réglages, clé, synthèses gardées, canaux admis, adresse à confirmer) | `digest_tests.rs`, et les essais de `digest_confirm.rs`, dans `src-tauri/src/` | `src/confirmer-adresse.test.ts` | `e2e/bureau/confirmer-adresse.spec.ts` |
| Synthèse, une exécution : la place, le rangement, les repères, le lot refusé qui ne repart qu’une fois, l’aperçu, la liste des modèles, les arrêts, le rythme, les canaux exclus au moment de lire, les phrases d’un échec (#1021) | `digest/run_tests.rs`, sur le banc d’essai et de faux iterion (Mac et Linux seulement) | | |
| Synthèse, le modèle (#1670) : le DeepSeek le plus récent, les modèles écartés ou signalés ; son rangement avec la clé, les décisions refusées, l’absence de modèle | `digest/choice_tests.rs` (les noms), `digest/run_tests.rs` (la confirmation, sur un faux service) | `ModelField.test.tsx` (le champ), `digest-setup.test.ts`, `store.digest-setup.test.ts` | `bureau/synthese-assistant.spec.ts` |
| Synthèse, ce qui est lu : périmètre, genres de messages, modifications, plafonds, repères, noms sans identifiant | `digest/collect_tests.rs`, avec `/messages` simulé | | |
| Synthèse, ce qu’iterion reçoit et ce qu’il rend : recette, variables du workflow ; validation de la sortie du modèle | `digest/recipe_tests.rs`, `digest/output_tests.rs` | | |
| Synthèse, le rythme : échéances, heure locale | `digest/schedule_tests.rs` ; `heure_locale_tests.rs`, dans `src-tauri/src/` | | |
| Notifications | `alerts_tests.rs` (de la synchronisation à la bannière demandée au système), `notify_tests.rs`, `room_mention_tests.rs`, `reel_tests.rs` (message chiffré), les essais de `notifications.rs` (la pastille : #372, #1550) et de `heures.rs` (#1813) | `notifyhours.test.ts` | `bureau/notifications-canal.spec.ts`, `bureau/reglages-notifications.spec.ts`, `bureau/heures-notifications.spec.ts` |
| Son des notifications (#993) | les essais de `sound.rs` et de `notifications.rs`, dans `src-tauri/src/` | `notifySound.test.ts`, `store.notificationSound.test.ts` | `bureau/son-notifications.spec.ts` |
| Canaux : rejoindre, créer, quitter, gérer | `rooms_tests.rs` | `store.rights.test.ts` et `components/RightPanel.droits.test.tsx` (les droits du canal ouvert suivent un rôle changé ailleurs : « Supprimer », le panneau « Membres » et son focus, « @room », #1681 ; un refus tardif du serveur se lit en bandeau quand sa ligne a disparu, #1688) | `bureau/rejoindre-creer.spec.ts`, `bureau/invitation-equipe.spec.ts`, `telephone/invitation-equipe.spec.ts`, `telephone/noms-canal-entiers.spec.ts`, `telephone/tiroir-equipes.spec.ts`, `bureau/quitter.spec.ts`, `bureau/membres.spec.ts`, `bureau/parametres-canal.spec.ts`, `bureau/fichiers-canal.spec.ts`, `bureau/signets.spec.ts`, `telephone/options-canal.spec.ts` |
| Messages épinglés : épingler, retirer, leur liste (#780, #957) | | `mobile/Sheets.epingles.test.tsx` (au téléphone : les actions des feuilles) | `bureau/epingles.spec.ts`, `telephone/actions-message.spec.ts`, `telephone/options-canal.spec.ts` |
| Recherche de personnes (inviter, nouveau message, « Aller à… ») | `known_people_tests.rs`, `group_tests.rs` (à plusieurs, #1777) | `people.test.ts`, `components/usePeople.test.tsx` | `bureau/membres.spec.ts`, `bureau/nouveau-message.spec.ts` |
| Compte et messages directs | | | `bureau/mon-compte.spec.ts`, `bureau/deconnexion.spec.ts`, `bureau/raccourcis-clavier.spec.ts`, `bureau/nouveau-message.spec.ts`, `bureau/fiche-personne.spec.ts`, `bureau/a-propos.spec.ts`, `telephone/compte.spec.ts` |
| Appel de groupe en cours (#1160) | `calls_tests.rs` | `a11y.test.ts` | `bureau/appel-en-cours.spec.ts` (démo ouverte avec `?appel-qui-passe`) |
| Appel de groupe dans un onglet (#1161) | `appel/essais.rs`, `matrix/appel/essais.rs`, `matrix/appel/appareils/essais.rs`, essais de `matrix/appel/droits.rs` | `src/appel/scripts.test.ts`, `components/CallBanner.test.tsx` (bandeau, `lib/appel.ts`) | |
| Page d’appel (#1161) | | `src/page-appel/*.test.ts` (dont `construction.test.ts`, qui construit la page et l’interface) ; à la main, `node outils/banc-appel/banc.mjs [webkit] [--livekit]` : trois pages dans un appel chiffré, face au moteur (`appel/banc.rs`, qui juge les clés comme l’app et en reçoit d’appareils sans page) et à un faux serveur vidéo, ou à un vrai `livekit-server` lancé par le banc | |
| Réunion Visio du canal (#840, #961), et ses épinglés en retard (#1382) | `pins_tests.rs` (la lecture est-elle finie ; le premier envoi n’attend pas le serveur ; la question au serveur meurt avec le canal, et repart à la réouverture ; le droit d’épingler suit les droits du salon, et l’interface en est prévenue) ; `components/VisioDialog.test.tsx` (le focus à l’ouverture, avant les épinglés, et quand la salle arrive) ; `mobile/Sheets.visio.test.tsx` (au téléphone : rejoindre, lancer, attendre les épinglés, depuis la liste) | | `bureau/visio.spec.ts` (démo ouverte avec `?epingles-retardes` pour #1382), `telephone/options-canal.spec.ts` |
| Règles d’accès (EXT) | `rooms_tests.rs` (essais `regle_d_acces`) | | |
| Onglets à côté du chat | `src-tauri/src/coque/essais.rs`, et les essais de chaque fichier de `coque/` | `src/coque/*.test.ts(x)` | `coque/*.spec.ts`, avec leur propre configuration : `npx playwright test -c e2e/coque/playwright.config.ts --project=coque-chromium` |
| Le PARC | les essais de `src-tauri/src/parc.rs` et de `src-tauri/src/parc/grist.rs` ; ceux de `parc/voix.rs` tournent aussi sans la fonction `voix`, avec un modèle factice, et `voix.yml` compile la vraie bibliothèque | `src/parc/*.test.ts` | `coque/parc.spec.ts`, `coque/acces.spec.ts` (clavier, ordre, taille des cibles), `coque/source.spec.ts`, `coque/doigt.spec.ts` (même configuration). Chromium y joue la politique de Windows, WebKit celle du Mac : `coque/politiques.json`, tenu par un essai de `parc.rs` |
| Appareil non vérifié d’un auteur (#1730) | `trust_tests.rs` (un vrai message chiffré, par le faux serveur), `reel_autre_serveur_salon_chiffre_avec_la_cle_de_recuperation` | `components/Messages.test.tsx` | |
| Recherche | `search_tests.rs` | `search.test.ts` | `bureau/parcours.spec.ts` |
| Synthèse (#1022), côté écran | | `digest.test.ts`, `store.digest.test.ts` (moteur simulé), `tauri.test.ts` (noms des commandes), `demo.digest.test.ts` | `bureau/synthese.spec.ts` (démo ouverte avec `?synthese`, `?synthese-vide`, `?synthese-erreur` ou `?synthese-hostile`) |
| Synthèse (#1023), assistant et réglages | | `digest-brief.test.ts` (la consigne), `digest-setup.test.ts` (brouillon, ce qui attend la clé confirmée, étapes, canaux lisibles, ce que le moteur refuserait), `store.digest-setup.test.ts` (moteur simulé), `tauri.test.ts`, `demo.digest-setup.test.ts` (les règles du moteur, en table, et la fenêtre de confirmation simulée), `components/DigestSetup.test.tsx` (la fenêtre dessinée : aucun champ de clé, la clé demandée, les canaux), `components/DigestSetup.demo.test.tsx` (« Tous » au passage, sur la vraie démo : les canaux montrés, pas ceux du clic) | `bureau/synthese-assistant.spec.ts` (démo ouverte avec `?synthese-assistant` ou `?synthese` ; refus : `?refus-synthese-service`, `?refus-synthese-moteur`, `?refus-synthese-reglages`, `?refus-synthese-cle`, `?refus-synthese-canal`, `?synthese-sans-moteur` ; canaux à confirmer : `?synthese-a-confirmer` ; sans modèle à retenir : `?synthese-sans-deepseek` ; aussi `?synthese-moteur-absent` et `?synthese-illisible`), `bureau/accessibilite.spec.ts` (« Synthèse… », depuis un menu) |
| Mise à jour automatique | les essais de `updates.rs` ; par-dessus la version précédente, `outils/essai-mise-a-jour-*` (`essai-mise-a-jour.yml`) | `store.update.test.ts` (moteur simulé), `releaseNotes.test.ts` (les notes à montrer) | `bureau/mise-a-jour.spec.ts` (démo ouverte avec `?mise-a-jour`, `?mise-a-jour=macos` ou `?paquet-deb`) |
| Moteur d’IA téléchargé | les essais de `iterion.rs` (hors de `matrix/`) ; `vrai_iterion_telecharge_verifie_et_repond_sans_lire_de_env` télécharge le vrai binaire (160 Mo) : à lancer à la main, avec `-- --ignored`, après chaque épinglage ; la CI ne le lance pas | | |
| Lancement d’un workflow d’iterion : commande et environnement, dossier de travail, arrêt, lecture de l’issue, liste des modèles (#1021) | `src-tauri/src/iterion/desktop/workflow_tests.rs` (hors de `matrix/`), sur de faux iterion, des scripts `sh`. Sur le vrai binaire et un faux service : les essais `vrai_iterion_*` de `digest/vrai_iterion_tests.rs`, à lancer à la main après chaque épinglage ; la CI ne les lance pas | | |
| Zone qui ne s’affiche pas (`Protection.tsx`) | – | `Protection.test.tsx` (l’app du bureau, une zone en panne à la fois) | – |
| Écran de secours (`Rescue.tsx`) | les essais de `launches.rs` ; sur l’app construite, `outils/essai-ouvertures*` (`build.yml`) | `store.update.test.ts` (« écran de secours »), `Rescue.test.tsx` | `commun/secours.spec.ts` (démo ouverte avec `?secours`) |
| Rapports d’erreur | `rapports_tests.rs` (une vraie panique, dans un processus à part) ; `rapports/envoi_tests.rs` (deux lancements et un faux serveur) ; `rapports/preuve_tests.rs` (chaque erreur provoquée avec des données reconnaissables : aucune ne part, et chaque valeur reçue est d’un ensemble fermé ; un type ou un champ de plus y passe d’abord, #1699) | `store.reports.test.ts` (quand l’agent est informé), `pageErrors.test.tsx` (les erreurs de la page : type et place, jamais le message, #1694) | `commun/rapports.spec.ts` (démo ouverte avec `?rapports` ou `?rapports=actifs`) |
| Mise en forme du contenu reçu | `previews.rs`, `opengraph.rs`, `unmarked.rs` | `markdown.test.ts`, `temps-borne.test.ts`, `format.test.ts`, `highlight.test.ts`, `links.test.ts`, `permalinks.test.ts` | `commun/non-regression.spec.ts`, `commun/sens-ecriture.spec.ts`, `commun/position.spec.ts`, `bureau/coloration-code.spec.ts` |
| Accessibilité | | `a11y.test.ts`, `erreurs-annoncees.test.ts` (toute ligne `row-error` ou `m-sheet-error` écrite dans le JSX est annoncée, #1027), `etiquettes-champs.test.ts` (tout champ nommé sans étiquette visible ni title est refusé, #1471), `components/ListeDuChamp.test.tsx` (« Aller à… » et « Transférer » ne désignent aucun résultat avant une touche, #1744), `components/VisioDialog.test.tsx` (le focus quand la salle Visio arrive après l’ouverture de la fenêtre) | `bureau/accessibilite.spec.ts`, `telephone/accessibilite.spec.ts`, `bureau/menus-focus.spec.ts`, `bureau/couleurs-forcees.spec.ts` (contraste élevé de Windows) |
| Aspect | | | `bureau/captures.spec.ts`, `telephone/captures.spec.ts` (captures de référence, comparées sous Linux) |
| Saisie automatique de la WebView | les essais de `autofill.rs` | `champs.test.ts` | |
| Typographie des textes | `typographie_tests.rs` | `typographie.test.ts` | |
| Journal capté par un essai | `journal_tests.rs` | | |
| Contraste renforcé, du système ou choisi | | | `bureau/contraste-renforce.spec.ts`, `commun/contraste-choisi.spec.ts` |

Le faux serveur ne chiffre pas. Le chiffrement de bout en bout et la vérification entre appareils sont essayés contre un vrai serveur (essais `reel_*`), et leurs écrans dans les navigateurs, où l’autre appareil est simulé par la démo (#890). Le même job joue la mise à jour d’une version à la suivante (#910) : le moteur de la version précédente écrit un profil (`profil_precedent_ecrit`), celui de la version candidate le rouvre (`profil_precedent_relu`). Le SSO de Tchap n’a aucun essai automatique. La recette ([`recette.md`](recette.md)) vérifie le tout à la main, avec deux comptes, avant chaque version.

## Les pièges déjà rencontrés

Chacun a coûté un bug. Le numéro renvoie au ticket ou à la PR.

**Dans le moteur**

- **Les tâches de fond démarrent avant que la session soit rangée.** `MatrixService::start` lance ses tâches, puis range la session dans `active`. Une tâche qui lit `self.active` tout de suite peut le trouver vide, surtout à la relance, où la liste des salons arrive de la base locale sans attendre le réseau. Elle doit attendre la session, et dire dans le journal si elle renonce : jamais de `return` muet (#733, #830).
- **Une donnée du compte se lit sur le serveur avant d’être réécrite.** Les listes du compte (`m.ignored_user_list`, règles de notification, messages enregistrés) partent en entier à chaque changement. La base locale n’est pas fiable pour cela : le SDK n’y range pas une liste qu’il ne sait pas lire en entier, et la base dit alors « vide ». Lire sur le serveur, renvoyer le JSON tel quel avec ses champs inconnus, et traiter « illisible » comme une erreur, jamais comme une liste vide (#814).
- **Lire, modifier, envoyer : un changement à la fois.** Deux changements qui se chevauchent repartent de la même liste, et le second efface le premier. Un verrou autour des trois étapes, comme `rule_changes` pour les règles de notification (#814).
- **Un 404 n’est pas toujours une absence.** Le pare-feu de Tchap répond aussi 404, ou 500, avec une page HTML. Seule une erreur Matrix `M_NOT_FOUND` veut dire « ça n’existe pas » ; le reste est un échec, à ne pas garder en mémoire comme un fait (#735, #830).
- **Le code sous `cfg(not(test))` n’est pas compilé par les essais.** La remontée de l’index, la sortie de veille et quelques greffons ne se vérifient que par `cargo check`, ou par clippy dans la file de fusion.
- **Le serveur refuse de reculer la position lue.** Un accusé de lecture ou `m.fully_read` ne revient pas en arrière. « Non lu à partir d’ici » passe donc par la marque du salon (`m.marked_unread`), et l’endroit où reprendre reste sur l’appareil (#741).
- **Un réglage se lit sous le verrou qui décide.** `set_badge` lisait le réglage de la pastille avant de prendre son verrou : « mentions seules » choisi entre les deux, les mêmes non-lus refaisaient le point. Aucun chemin ne tient les réglages en attendant la pastille, l'ordre des verrous est libre ; `badge_reads_the_setting_under_its_lock` retient les réglages et regarde qui tient l'autre verrou (#1550).
- **La première liste d’épinglés du SDK est vide, avant sa lecture.** `TimelineFocus::PinnedEvents` rend ce que contient son cache, qu’une tâche de fond remplit depuis le stockage puis le serveur. Un envoi `pins` ne dit donc la lecture finie (`complete`) que quand chaque épinglé connu du salon y est ; sans état d’épinglage, qui dit « pas encore arrivé » comme « jamais rien », le serveur tranche : la question lui part à côté (`ask_pins`, deux essais au plus, la réponse retenue pour la session), et le premier envoi ne l’attend pas — un 5xx le ferait durer d’un quart d’heure (#1544). Envoyée « finie » d’emblée, la fenêtre « Réunion Visio » proposait une seconde salle (#1382). Un seul endroit envoie : la tâche qui suit le flux des épinglés (`pins_task`) tient la question dans sa boucle. Une tâche à côté, lancée à chaque envoi, survivait au canal refermé et y laissait sa note « posée » : le canal rouvert ne redemandait plus jamais. Un droit apporté au banc par une synchronisation d’après `session_with_room` peut manquer au premier envoi `pins`, ou y être : le banc y ouvre déjà le canal, et la tâche des épinglés lit le droit avant ou après la validation de cette synchronisation (avant, `room_levels` dit « Local cache doesn’t contain all necessary data », à juste titre). Un essai attend donc les envois de l’ouverture, puis synchronise, puis asserte un envoi d’après l’arrivée du droit. Le moteur renvoie les épinglés quand les droits du salon changent (#1662) : avant, le droit d’épingler restait celui de l’ouverture, et une promotion ou un retrait passait inaperçu.
- **Le journal ne dit jamais pourquoi iterion a échoué.** D’un échec d’iterion, le moteur ne garde que deux mots, le statut et le code : le reste de sa sortie recopie le texte d’erreur du service, que rien ne borne. La ligne du journal est la phrase affichée, « La synthèse a échoué (statut …, code …). ». Ne pas y ajouter la sortie d’iterion pour déboguer : les essais `une_execution_ne_redit_ni_la_cle_ni_le_texte_du_service` et `ni_le_journal_ni_l_issue_ne_citent_les_sorties_d_iterion` le refusent. Pour voir ce qu’iterion a dit, rejouer le cas dans un essai : `launch_keeping`, dans `iterion/desktop/workflow_tests.rs`, garde sa sortie d’erreur et son dossier de travail (#1021).
- **Un décalage lu à un seul instant ne date pas une autre journée.** L’heure locale d’une échéance se lit avec le décalage de son propre instant. Lu une seule fois, celui de maintenant, et appliqué à la veille, il déclare due une échéance servie la nuit du retour à l’heure d’hiver, et manque celle qui tombe avant le passage à l’heure d’été. `local_instant`, dans `digest/schedule.rs`, cherche le premier instant où l’heure locale atteint l’heure dite, heure par heure puis à la milliseconde (#1601).

**Dans l’interface**

- **Un accusé de lecture programmé peut annuler un « non lu ».** `markReadSoon` attend 800 ms avant d’envoyer. Ce qui protège un canal marqué non lu doit être revérifié quand l’accusé part, pas seulement quand il est programmé (#768).
- **Au téléphone, le texte grossit.** `src/mobile/textsize.ts` fait suivre à tout le texte la taille choisie dans les réglages du téléphone, jusqu’à 200 % : Dynamic Type sur iPhone (#953), l’échelle de police donnée par `MainActivity` sur Android (#1003). Une case de taille fixe qui contient du texte doit grandir avec lui, ou le garder à sa taille dans `mobile.css`. Essai : `telephone/texte-grossi.spec.ts`.
- **Une réponse tardive ne doit pas fermer la mauvaise fenêtre.** Après un `await`, vérifier que la fenêtre ouverte est encore celle de l’action, avant de la fermer (#822).
- **Ce qui peut être remplacé par une donnée tardive ne prend pas le focus à l’ouverture.** Le bouton qui avait le focus disparaît, et la fenêtre le rend à son premier élément focalisable, « Fermer » le plus souvent (`useDialogFocus`). La fenêtre Visio donnait le sien à « Lancer », que la salle épinglée arrivant en retard faisait disparaître : le focus va au champ tant qu’on ne sait pas, et « Rejoindre » le prend si « Lancer » l’avait (#1382).
- **Les textes suivent la typographie française.** Une espace insécable devant « : ; ? ! » et dans les guillemets. `typographie.test.ts` et `typographie_tests.rs` refusent le reste : lancez-les après tout changement de texte.
- **Le jour collé en haut de la conversation peut cacher le focus.** Chromium s’arrête sous lui grâce à `scroll-padding-top`, WebKit l’ignore quand le focus fait défiler : `uncover` dans `messagelist.ts` rattrape (#954).
- **Démo et moteur doivent rester d’accord.** Une méthode ajoutée à `Backend` sans son pendant dans `demo.ts` casse la démo, donc tous les essais de navigateur.
- **Une clé ne passe jamais par la page.** La clé du service de la Synthèse (#1023, #1033) se saisit dans la fenêtre de confirmation, que le moteur ouvre ; aucune commande de l’app ne la reçoit (`tauri.test.ts` vérifie les arguments). La page ne lance « Vérifier » ni « Essayer » sans clé confirmée pour l’adresse des réglages (`keyBlocker` dans `digest-setup.ts`), et ne dit « Synthèse activée. » qu’à l’état qui apporte `hasKey`.
- **Un résultat ne vaut que pour la saisie qui l’a produit.** Les modèles proposés par « Vérifier » et la synthèse d’« Essayer » s’effacent dès que change une saisie dont ils dépendent, et une réponse arrivée après est laissée (`digestCheck`, `digestTry` dans `store.ts`) (#1023).
- **Un choix du moteur ne se recopie pas dans le brouillon.** Le modèle que la Synthèse retient à la confirmation de la clé (#1670) arrive par l’état. Le brouillon des réglages garde `null` tant que l’agent n’y a pas touché, et `draftModel` lit alors les réglages rangés : recopié à l’ouverture, le modèle vide aurait effacé celui du moteur au premier « Enregistrer ».
- **La fenêtre de la Synthèse est une fenêtre ordinaire.** La retenir à l’écran quand autre chose la remplaçait a coûté une question de fichiers avalée et une annonce effacée. Ce qui remplace une fenêtre la remplace. Sa question de fermeture ne se pose qu’aux sorties demandées par l’agent : dans le composant, et par `digestAsksBeforeLeaving` dans `useShortcuts` (`App.tsx`) et `onMenu`. Remplacée autrement, ou rebâtie par une réponse du moteur, elle dit ce qui se perd (`digestWindowGone`) (#1023).
- **`canvas.toBlob` peut attendre des secondes.** Chromium, donc l’app Windows, encode un `toBlob` pendant les temps morts de la page : sur un poste chargé, rien ne se passe pendant plusieurs secondes. Pour une petite image, `toDataURL` encode tout de suite (#1034).
- **`lazy` et `Suspense` retardent l’affichage de 300 ms.** Après un contenu d’attente, même vide, React retient le suivant 300 ms, y compris si le module est déjà chargé. Pour ce qui s’ouvre d’un clic, charger le module dans un effet, comme `EmojiPickerLazy.tsx` (#1106).
- **Pas de nouveau `.css` sans raison.** Une PR qui touche un `.css` fait aussi tourner WebKit, et change souvent les captures de référence, à refaire depuis les artefacts `captures-linux-*` de la CI.

- **Au téléphone, le volet droit est une couche : aller à un message la referme.** « Enregistrés », « Rappels », « Épinglés » ou un fil ouvert couvrent le canal ; `goToMessage` les ferme quand il ne va pas vers un fil (la recherche est un onglet, elle reste). Un envoi depuis l’une d’elles laissait le canal ouvert dessous, le toucher semblait sans effet et les onglets étaient inertes (#1538). Au bureau, le panneau reste.

**Dans les essais**

- **Un journal d’essai se bâtit par `journal_tests::scoped`.** Sans l’abonné global qu’il pose, une ligne de journal qu’un fil sans abonné écrit le premier n’est plus captée par le journal d’un autre fil : l’assertion rougit au hasard, ou passe à vide (#1021).
- **Attendre un fait, pas une durée.** Un essai qui attend « 2 secondes » échoue sur une machine chargée. Attendre l’événement (`until_emitted`, `rooms_when`), avec la patience commune (`PATIENCE`).
- **Un état provisoire peut passer pour le bon.** La démo, comme le moteur, envoie certaines listes après coup : « Mes fils » arrive 700 ms après le lancement, et la pastille des fils change alors ; la liste des mentions propose d’abord ceux qui ont écrit dans le canal, puis ses membres, lus 250 ms après la première « @ ». Un essai rapide lit la valeur d’avant et passe en local, puis échoue sur une machine plus lente. Attendre d’abord l’état chargé, puis agir (#943, #988).
- **La démo tourne aussi sans navigateur.** Vitest charge `demo.ts` sans page : un paramètre d’adresse (`?refus-signalement`) ne lit `location` que derrière `typeof location !== "undefined"`. Après un changement de la démo, lancer `npm test`, pas seulement Playwright (#939).
- **Entrée n’envoie que ce qui est déjà joint.** Un fichier n’entre dans la zone de saisie qu’après sa lecture (`attachFiles`). Un essai qui presse Entrée aussitôt n’envoie rien sur une machine lente : attendre d’abord son bouton « Retirer … » (#1034).
- **Les animations faussent les gestes.** Au téléphone, un appui long ou un clic lancé pendant qu’un écran glisse tombe à côté. Attendre que l’écran soit en place avant le geste (#727, #796).
- **Sur une machine saturée, un tap devient un appui long.** Le navigateur lève le doigt en retard : à partir de 450 ms, l’app ouvre la feuille de l’appui long, à raison. L’essai s’arrête alors sur « Le tap a duré … ms » (`tapBref`, `e2e/outils.ts`). L’app n’est pas en cause : relancer avec moins de processus (`--workers`), sans délai de plus (#889).
- **Un état bref se note, il ne se guette pas.** « Copié », une annonce vidée puis redite, un message surligné durent une à trois secondes : si la machine se fige, `expect` arrive trop tard (#1135). `guetter` (`e2e/outils.ts`), posé avant le geste, le fait noter par la page.
- **Le SDK relance de lui-même les erreurs 5xx.** Un faux serveur qui répond 500 fait durer l’essai, et sa seconde réponse peut masquer ce qu’on voulait essayer. Pour simuler un échec sans relance, répondre 4xx hors 429. Pour tenir la relance à distance, répondre 429 `M_LIMIT_EXCEEDED` avec `retry_after_ms` : c’est le seul délai que le SDK honore. L’en-tête `Retry-After` d’un 503 n’est pas lu, et la relance arrive une demi-seconde après : sous charge, avant la fin de l’essai (#1382).
- **Un essai qui passe seul peut échouer dans la suite entière.** La machine est plus chargée, et les ordres changent. Avant de pousser un changement du moteur, lancer toute la suite, deux fois.
- **Une minuterie de la page survit à l’essai qui l’a lancée.** `announce` et `notify` (`store.ts`) réécrivent un message répété 100 ms plus tard, et effacent le message 6 s plus tard. Sous Vitest, celle qui attend encore à la fin du fichier part après le démontage de jsdom : « window is not defined », erreur non traitée du fichier, job en échec alors que tous les essais sont passés, et au hasard (#1736, #1743). `DigestSetup.test.tsx` note chaque `setTimeout` lancé pendant un essai et l’arrête dans un `afterEach` du fichier ; son essai « une annonce répétée… » garde ce ménage. Un autre fichier d’essais où le temps compte fait de même.
- **L’horloge de Playwright s’installe avant que la page s’ouvre.** `page.clock.pauseAt` sans `page.clock.install` d’abord arrive trop tard : les minuteries parties avant l’arrêt continuent en temps réel, pendant que l’essai croit le temps figé. Un effacement d’annonce effaçait « Synthèse activée. » en plein essai arrêté : vu sous WebKit sur Mac, et sous Chromium comme sous WebKit avec sept secondes d’attente (#1743). `synthese-assistant.spec.ts` installe l’horloge dans un `beforeEach` du fichier ; `synthese.spec.ts` le fait au début de chaque essai. Une aide d’ouverture (`ouvrirCanal` dans `nouveaux-messages.spec.ts`) en est le bon endroit quand tous les essais d’un fichier passent par elle.
- **Une image laissée au navigateur vient au milieu de l’essai.** L’app reporte un geste à l’image suivante (`requestAnimationFrame`) : sur une machine chargée, elle arrive avant que l’essai ait fini ses propres pas, qui croyait tenir entre deux. `Composer.collage.test.tsx` remplace `requestAnimationFrame` et ne laisse passer une image qu’à son `frame()` (#1988). Un essai qui compte sur « rien ne se passe entre ces deux lignes » tient ainsi ce qui le ferait changer.
- **Un essai qui lance un faux iterion vit sous `cfg(unix)`.** Un faux iterion est un script `sh` : il n’existe que sur Mac et Linux. Or la file de fusion compile tous les essais pour Windows (clippy `--all-targets`, avertissements refusés). L’essai, et toute aide ou tout import qui ne sert qu’à lui, vont sous `#[cfg(unix)]`. Un essai sans processus reste sans condition (#1021).
- **Deux copies du dépôt ne partagent pas un dossier `target` pendant des essais.** Vu pendant #1021, avec deux worktrees qui compilaient dans le même `CARGO_TARGET_DIR` : il n’y avait qu’un exécutable d’essais, que chaque copie réécrivait. Chaque lancement recompilait, et l’exécutable a été remplacé pendant que les essais tournaient : `open_files::tests::au_dela_de_256_fichiers_apres_le_relevement`, qui relance son propre exécutable, échouait alors par « No such file or directory ». Un `cargo test` peut aussi lancer l’exécutable que l’autre copie vient d’écrire : un code de retour 0 ne vaut que si le nombre d’essais passés est celui qu’on attend.

**Dans les versions**

- **Une machine Mac de GitHub peut manquer, ou se perdre en pleine compilation.** Le travail `macos-binaire` est alors abandonné (« The job was not acquired by Runner of type hosted ») ou s’arrête sur « The hosted runner lost communication with the server », sans journal (#1568). D’autres projets le voient sur les mêmes machines (actions/runner-images#15596). Un secours reconstruit aussitôt cette architecture, et elle seule : « macos-binaire, secours » (#1647). Il n’y a rien à faire : ne rien annuler, ne pas reposer le tag, ne pas changer le numéro de version. Si le secours s’arrête aussi, attendre la fin du lancement, puis « Re-run failed jobs », le jour même : les binaires réussis servent encore, ils sont gardés un jour. Le premier travail reste marqué annulé ou en échec, même quand la version se publie. Un vrai échec, de compilation par exemple, ne lance pas de secours. Le résumé du travail `macos` dit quelle machine a construit chaque binaire.
- **Relancer la signature du Mac sans refaire les binaires.** Si `macos` échoue après un secours, relancer ce seul travail, avec le bouton à côté de son nom ou `gh run rerun --job <numéro du travail>` ; ceux qui en dépendent suivent. « Re-run failed jobs » relancerait aussi la construction abandonnée, une heure de plus. Les binaires sont gardés un jour.

## Avant d’ouvrir la PR

1. Les essais de la zone touchée, puis `npm run verifier`.
2. Pour le moteur : `cargo fmt`, et `cargo check` si du code hors essais a changé.
3. La description dit ce qui a été vérifié, et ce qui ne l’a pas été.
4. Zone sensible touchée : le dire, et demander une relecture.
