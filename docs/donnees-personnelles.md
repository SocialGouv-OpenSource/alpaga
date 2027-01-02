# Données personnelles

Ce qu’Alpaga traite, où, et qui peut le voir. Page interne, pour l’équipe et pour un avis éventuel du délégué à la protection des données.

Elle décrit le code du 2026-12-13 : la version 0.2.0, plus les notifications push sur iPhone de #54, pas encore fusionnées, les messages enregistrés de #101 et #26, la dernière position lue de #366 et le journal du bureau dans un fichier de #345 (2026-12-14). La synthèse (#1018, #1021, #1023, #1670) y est décrite d’après le code du 2026-12-29. Elle est à revoir à chaque changement de ce qui sort de l’appareil. Le détail de la connexion, de la session et de la base locale est dans [`connexion-et-donnees.md`](connexion-et-donnees.md).

## En bref

- Alpaga est un client de Tchap. Les comptes, les salons et les messages sont sur les serveurs de Tchap, comme avec les applis officielles. Alpaga n’a aucun serveur qui les reçoive.
- Sur l’appareil, la session est confiée au système et la base locale est chiffrée. Restent lisibles : les avatars en cache, quelques réglages, les notifications affichées et, sur ordinateur, le journal jusqu’à la déconnexion.
- Pour le push sur iPhone, une passerelle d’Alpaga hébergée chez Cloudflare, puis Apple, voient des identifiants techniques et l’heure de chaque notification. Ils ne voient jamais le texte, l’auteur ni le nom du salon.
- Il n’y a aucune statistique d’usage ni aucun rapport d’erreur. Des rapports d’erreur sont préparés mais éteints : voir « Rapports d’erreur, éteints ».
- Un seul service tiers peut recevoir des messages : le service de modèles que l’agent choisit lui-même pour la synthèse, sur ordinateur (#1021). Rien ne lui part sans une synthèse, un aperçu ou une demande de la liste des modèles, faite aussi quand l’agent confirme la clé (#1670). Le détail est dans « Synthèse : vers un service de modèles ».

## Qui voit quoi

| Où | Quoi | Durée |
| --- | --- | --- |
| Appareil de l’agent | Session ; base locale chiffrée (salons, messages reçus, clés, messages enregistrés) ; réglages de l’interface ; notifications ; journaux | Jusqu’à la déconnexion. Les avatars en cache, les réglages et les notifications restent après |
| Serveurs de Tchap | Ce que traite tout client Tchap : compte, salons, messages (chiffrés de bout en bout dans les salons chiffrés), accusés de lecture, appareils. Sur iPhone, l’abonnement push. La liste des messages enregistrés, sans leur texte (#26) | Selon Tchap. La liste des messages enregistrés reste après la déconnexion |
| Passerelle push, chez Cloudflare (iPhone) | Jeton de l’iPhone, identifiants du salon et du message, nombre de non-lus | La passerelle ne garde rien. Les journaux de Cloudflare, sans le contenu des requêtes, sont gardés 7 jours au plus |
| Apple (APNs, iPhone) | Jeton de l’iPhone, identifiants du salon et du message, nombre de non-lus, texte fixe « Nouveau message » | Selon Apple |
| Google (FCM) | Rien : Alpaga n’a pas de push sur Android | — |
| Site d’un lien que l’agent écrit (aperçus de liens, #16) | Adresse IP du poste, heure, adresse de la page et, à l’envoi, de son image. Ni cookie, ni page d’origine, ni compte Tchap | Selon le site |
| GitHub (ordinateur, #10) | Adresse IP du poste et heure, à chaque recherche de mise à jour (au lancement, puis toutes les 6 heures). Au téléchargement d’une mise à jour, le système, que dit l’archive demandée | Selon GitHub |
| GitHub (ordinateur, moteur d’IA, #1019) | Au téléchargement d’iterion : adresse IP du poste, heure, un en-tête qui nomme Alpaga et sa version, et le fichier demandé, dont le nom dit le système et le processeur. Rien du compte Tchap | Selon GitHub |
| Service de modèles choisi par l’agent (ordinateur, synthèse, #1021) | Pour une synthèse ou un aperçu : le texte des messages récents des canaux choisis, ceux des salons chiffrés compris, avec pour chacun le nom affiché de son auteur, le nom du canal, l’heure, et une marque qui dit s’il est de l’agent ; la consigne ; les titres des dix dernières synthèses écrites pour ce service et ces canaux ; le nom du modèle. Aucun identifiant Matrix n’est joint : ni compte, ni salon, ni message. La clé du service, dans l’en-tête de chaque demande. Pour la liste des modèles : la clé, sans aucun message. Comme tout serveur joint, l’adresse d’où part la demande et l’heure | Selon ce service : Alpaga ne peut ni le savoir ni rien y effacer |

## Sur l’appareil

| Donnée | Où | Protection | Effacée |
| --- | --- | --- | --- |
| Session : adresse du serveur, identifiants du compte et de l’appareil, jetons d’accès, phrase de passe de la base locale | Trousseau (Mac, iPhone), gestionnaire d’identification (Windows), trousseau du bureau par Secret Service (Linux), fichier du dossier privé de l’app (Android) | Celle du système. Sur Android, le fichier est chiffré par une clé du Keystore | À la déconnexion |
| Base locale du SDK : salons, membres, messages reçus, clés de chiffrement, avatars, pièces jointes reçues (cache des médias du SDK), brouillons | Dossier de données de l’app. Sur iPhone, dossier du groupe d’apps, que l’extension de notification lit aussi pour déchiffrer les messages (#124) | Contenus chiffrés, mais pas la structure des fichiers | À la déconnexion |
| Messages enregistrés : texte, auteur, salon, date | Base locale du compte | Chiffrés, par une clé protégée par la phrase de passe de la session (#101) | À la déconnexion |
| Rappels : message (texte, auteur, salon, date) et heure du rappel (#661) | Base locale du compte | Chiffrés, avec la même clé que les messages enregistrés | Quand le rappel est annulé ou retiré, quand on ouvre un rappel échu, et à la déconnexion |
| Messages à envoyer plus tard : texte, mentions, canal, message cité et heure (#1776) | Base locale du compte | Chiffrés, avec la même clé que les messages enregistrés | Quand le message part, est repris ou est supprimé, et à la déconnexion |
| Ordinateur : synthèse (#1018, #1020, #1021, #1033). Ses réglages (adresse et modèle du service, canaux à lire, consigne, réponses de l’assistant, rythme), la clé du service avec l’adresse pour laquelle elle a été saisie dans la fenêtre de confirmation, une adresse en attente de confirmation (sans clé), les canaux écartés du mode « Tous », les 50 dernières synthèses, le repère « vu jusqu’à », la dernière exécution (son heure, la phrase de son échec s’il y en a un, si des messages lus sont restés hors du lot et, après un refus de la réponse du service, les repères d’où son lot était parti) et, pour chaque canal lu, l’identifiant et l’heure du dernier événement lu. L’heure des derniers réglages rangés, et celle du dernier changement de service ou de canaux. Une synthèse garde, pour chaque message qu’elle cite, dix au plus par point : les identifiants du salon, du message, de son fil et de son auteur, le nom du canal et celui de l’auteur, l’heure, et un extrait de 280 caractères au plus | Base locale du compte | Chiffrés, avec la même clé que les messages enregistrés. La clé du service ne passe jamais par la page principale, et ne lui revient jamais. Elle ne sort du moteur que vers l’adresse pour laquelle elle a été saisie, et dans l’environnement d’iterion le temps d’un lancement | Par « Désactiver et effacer », et à la déconnexion |
| Ordinateur : dossier de travail d’un lancement d’iterion, pour une synthèse ou un aperçu (#1021). Le workflow, la recette (les messages du lot, la consigne, les titres des dernières synthèses) et ce qu’iterion écrit pour travailler, où il recopie les messages. La clé du service n’y est pas | Dossier de la base locale du compte, `digest-run/<aléa>/` | En clair. Dossier réservé à la session de l’agent (0700) sur Mac et Linux ; sous Windows, aucun droit n’est posé : il est dans le profil de l’agent | Par le moteur à la fin de chaque lancement, quelle que soit son issue : iterion est arrêté s’il n’a pas fini en 180 s. Ce qu’un plantage ou un arrêt manqué laisse : à l’ouverture de session suivante, par « Désactiver et effacer », et à la déconnexion, avec la base |
| Ordinateur : iterion, le programme qui exécute la synthèse (#1019). Aucune donnée de l’agent | Données locales de l’app, `moteurs/iterion-<version>/` | Fichier que seul l’agent peut lancer (0700) sur Mac et Linux | Reste après la déconnexion, d’un compte à l’autre. Une version précédente part quand la suivante s’installe |
| Mentions récentes : les 200 derniers messages qui mentionnent l’agent (texte, 500 caractères au plus, auteur, salon, date), relevés à leur arrivée, déchiffrés, par les règles de notification du compte, et une fois par session dans les notifications que le serveur garde déjà (#629) | Base locale du compte | Chiffrées, avec la même clé que les messages enregistrés | À la déconnexion |
| Ordinateur : index de recherche de tout l'historique lu par l'appareil, et d'environ trois mois remontés en tâche de fond depuis les serveurs de Tchap : les mots des messages, leur salon, leur auteur et leur date (#672) | Dossier de la base locale, `recherche/` | Chiffré (AES-CTR et HMAC-SHA256), par une clé tirée de la phrase de passe de la session | À la déconnexion |
| Avatars affichés | Cache disque de la WebView | Aucune | Restent après la déconnexion (#148) |
| Réglages : thème, dernier serveur choisi, filtre des fils | Stockage local de la WebView | Aucune | Restent après la déconnexion (#148) |
| Sections repliées et, sur ordinateur, identifiants Matrix du dernier canal ouvert et de son équipe (#1483) | Stockage local de la WebView | Aucune | Effacés à la déconnexion |
| Windows, jusqu’à la 0.4.20 : sans doute, des mots tapés dans les champs d’une ligne, dont la recherche, gardés par la saisie automatique de WebView2 (#1129) | Profil WebView2 de l’app | Celle du dossier de l’utilisateur | Plus rien n’est ajouté depuis. Ce qui était déjà gardé est effacé une fois, au premier lancement de la version corrigée ; si l’effacement échoue, il est retenté à chaque lancement |
| Notifications : nom du salon ou de l’auteur et, par défaut, le début du message (200 caractères au plus) | Centre de notifications du système | Celle du système | Par l’agent ou par le système |
| Journaux du moteur : erreurs et étapes, dont chaque changement d’état de la synchronisation. Des identifiants de salons et de personnes : sur Tchap, celui d’une personne reprend son adresse e-mail, et chaque message indéchiffrable fait écrire son salon et son expéditeur. Ni jeton, ni clé, ni texte de message au niveau par défaut | Ordinateur (Mac, Windows, Linux) : fichier `alpaga.log`, et le précédent `alpaga.1.log`, dans le dossier des journaux de l’app (Mac : `~/Library/Logs/fr.gouv.social.alpaga/`), 10 Mo au plus (#345). Téléphone : journal du système (iPhone), logcat (Android) | Ordinateur : fichier réservé à la session de l’agent (droits 0600, dossier 0700, sur Mac et Linux ; profil de l’agent sous Windows). Téléphone : celle du système | Ordinateur : à la déconnexion, et quand le serveur ferme la session ; les plus anciennes lignes partent d’elles-mêmes au-delà de 10 Mo. Téléphone : selon le système |
| Pièces jointes enregistrées (#144) | Dossier Téléchargements, marquées comme venues d’Internet | Aucune | Restent après la déconnexion : c’est à l’agent de les supprimer |
| Téléphone : copie déchiffrée d’une pièce jointe, à partager ou à enregistrer (#336). Android seulement, pour l’instant (#469) | Cache de l’app, dossier `partage` : une seule copie à la fois, hors des sauvegardes | Celle du dossier privé de l’app ; le fichier lui-même est en clair | Dès que le système l’a prise. iPhone : à la fermeture de la feuille de partage. Android : après l’enregistrement dans Téléchargements, ou au retour dans Alpaga après la feuille de partage, partagée ou non. Si l’app s’arrête entre-temps : au lancement suivant, ou à la fin de la session (déconnexion, session fermée depuis Tchap web, jeton refusé) |
| Téléphone : pièces jointes partagées ou enregistrées par l’agent (#336) | Où l’agent les envoie : Photos, Fichiers, Téléchargements (Android), une autre app. Selon les réglages du téléphone, elles peuvent partir dans une sauvegarde ou un stockage en ligne (iCloud, Google Drive) | Celle de l’app qui les reçoit | Restent après la déconnexion : c’est à l’agent de les supprimer |
| Android : photo prise avec l’appareil photo, pour l’envoyer (#383), par « Prendre une photo » du trombone (#336) | Dossier externe de l’app, `Android/data/fr.gouv.social.alpaga/files/Pictures`, où il l’écrit ; seul dossier que l’app partage avec lui (FileProvider) | Celle du système : réservé à Alpaga depuis Android 11 ; ni sauvegardé, ni transféré vers un autre téléphone | Dès que la page l’a reçue : elle en garde une copie en mémoire jusqu’à l’envoi. Prise annulée : au retour dans Alpaga. Au plus tard au lancement suivant |
| Mac : historique des quarantaines de macOS, avec la date, l’application et le type de chaque pièce jointe enregistrée, sans nom de fichier ni adresse | Base `QuarantineEventsV2` du système | Celle du système | Par le système |

« Mes fils » contient le début de messages déchiffrés. Cette liste n’est jamais écrite sur le disque.

### Sauvegardes

- **Android** : rien de l’app n’entre dans les sauvegardes, ni dans les transferts vers un autre téléphone, son dossier externe compris (#383).
- **iPhone** : la base locale (dossier `stores`) est exclue des sauvegardes, iCloud ou sur ordinateur (#198). La session reste dans le trousseau, réservée à cet iPhone (#124) : elle ne passe sur aucun autre appareil, même par une sauvegarde restaurée. Sur un nouvel iPhone, il faut se reconnecter. Le stockage de la WebView (réglages) entre encore dans les sauvegardes.
- **Mac** : si Time Machine est actif, il sauvegarde le dossier de données (contenus chiffrés, messages enregistrés compris) et celui de la WebView. Le journal n’y entre pas : Time Machine exclut `~/Library/Logs`.
- **Windows** : Alpaga ne prévoit rien. Tout dépend des sauvegardes du poste. Un outil qui sauvegarde le dossier personnel emporte aussi le journal.
- **Linux** : de même, tout dépend des sauvegardes du poste, et le journal suit le dossier personnel.

## Vers les serveurs de Tchap

Alpaga parle au serveur Tchap du compte, choisi à la connexion. Pour retrouver une personne par son adresse e-mail, il parle aussi au serveur d’identité de Tchap. Il y envoie ce qu’envoie un client Tchap :

- **Connexion** : avec Tchap, elle se fait dans le navigateur, sur la page du serveur. Alpaga ne voit jamais le mot de passe. Une option, absente par défaut et activée sur ordinateur par un fichier posé sur le poste (`autre-serveur.json`), ou présente d’office dans la version d’essai « Alpaga Essai », permet de se connecter à un autre serveur Matrix, en HTTPS (sauf sur cet ordinateur), de deux façons : par la page de ce serveur, dans le navigateur, comme avec Tchap (#1856) ; ou par mot de passe. Dans ce dernier cas seulement, le mot de passe est tapé dans l’app et envoyé à ce serveur. Alpaga ne le garde pas et ne l’écrit pas au journal. Dans la liste des appareils du compte, l’appareil créé s’appelle « Alpaga (Mac) », « Alpaga (Windows) », « Alpaga (Linux) », « Alpaga (iOS) » ou « Alpaga (Android) ».
- **Messages** : ce que l’agent écrit ou fait dans un salon. Dans un salon chiffré, le serveur ne lit pas le contenu. Il voit qui écrit, où, quand, la taille, et à quel message se rattache une réaction, une modification ou une réponse dans un fil. Une photo envoyée part sans sa position GPS ni ses autres métadonnées, sauf l’orientation (JPEG, PNG, WebP, GIF ; #365, #370). Une photo HEIC part en fichier, sans sa position ni son XMP (#370). Une vidéo MOV ou MP4 part sans sa position, son appareil, son logiciel ni sa date de prise de vue (#400) ; un son M4A, sans ses étiquettes (titre, artiste). Une photo ou une vidéo qu’Alpaga n’a pas pu nettoyer de sa position ne part pas d’elle-même : fichier abîmé, photo brute (TIFF, DNG, CR3, RAF…), vidéo AVI ou WebM, piste de télémétrie d’une GoPro ou d’un drone. Alpaga demande d’abord à l’agent, et « Ne pas l’envoyer » est le choix par défaut (#450).
- **Lecture** : les accusés de lecture sont publics. Les membres d’un salon voient jusqu’où l’agent a lu, et à quelle heure, comme dans Tchap. En quittant un canal, et quand Alpaga passe en arrière-plan, ferme sa fenêtre ou quitte avec un canal ouvert, Alpaga avance aussi la dernière position lue (`m.fully_read`) de ce canal (#390). Les autres membres ne la voient pas ; le serveur la garde dans les données du compte, et Tchap web et les autres appareils de l’agent la lisent (#366).
- **Saisie** : pendant que l’agent écrit dans la zone de saisie d’un canal, Alpaga envoie l’indication « en train d’écrire » (`m.typing`), comme Tchap : les membres du salon voient qu’il écrit, pas ce qu’il écrit. Elle s’arrête à l’envoi, quand le texte est vidé, après 5 secondes sans frappe, ou en quittant le canal. Alpaga ne l’envoie pas depuis un fil, ni pendant la modification d’un message (#605). Elle est activée par défaut, comme dans Tchap ; l’agent la coupe avec « Signaler quand j’écris », dans « Apparence ». Coupée, Alpaga n’envoie plus rien, et montre toujours qui écrit chez les autres.
- **Profil** :
  - la photo choisie, recadrée et réduite sur l’appareil ;
  - la « liste rouge » de Tchap (`im.vector.hide_profile`), qui retire le compte de l’annuaire.
- **Sections de la barre latérale** : leurs noms et les salons rangés, dans les données du compte, au format de Tchap web (`im.vector.web.settings` et étiquettes des salons).
- **Conversations masquées de la liste** (#1825) : dans les données du compte de chaque conversation (`fr.gouv.social.alpaga.hidden`), la date de son dernier message au moment où l’agent l’a masquée. Cette donnée n’est pas chiffrée sur le serveur, qui voit donc quelles conversations l’agent a masquées. Les autres personnes ne la voient pas.
- **Messages enregistrés** (#26) : la liste, dans les données du compte (`fr.gouv.social.alpaga.saved_messages`), pour la retrouver sur tous les appareils. Pour chaque message, seulement les identifiants du salon, du message et de son fil : ni texte, ni auteur. Ces données ne sont pas chiffrées sur le serveur, qui voit donc quels messages l’agent a enregistrés. Elles restent après la déconnexion, jusqu’à leur retrait dans Alpaga. Un message enregistré sur un autre appareil est relu dans son salon, comme tout message chargé.
- **Fils suivis** (#1773) : les choix « Suivre ce fil » et « Ne plus suivre ce fil », dans les données du compte (`fr.gouv.social.alpaga.followed_threads`), pour les retrouver sur tous les appareils. Pour chaque fil, seulement les identifiants du salon et du message qui l’a lancé, et le choix. Ces données ne sont pas chiffrées sur le serveur, qui voit donc quels fils l’agent suit. Elles restent après la déconnexion. « Ne plus suivre ce fil » n’efface pas l’entrée : il y écrit ce refus, qui doit l’emporter sur les réponses déjà envoyées. Pour qu’elle parte, l’agent quitte le salon : ses entrées s’effacent au choix suivant, quand Alpaga enregistre de nouveau la liste.
- **Ordre des équipes** (#1816) : pour chaque équipe déplacée, une courte chaîne qui donne sa place, dans les données du compte, au format d’Element (`org.matrix.msc3230.space_order`).
- **Notifications d’un canal** : le réglage choisi (tous les messages, mentions et mots-clés, aucune), dans les règles de notification du compte, comme Tchap web les écrit : une règle par salon, qui porte son identifiant.
- **Recherche d’une personne** : le texte tapé part vers l’annuaire du serveur. Une adresse e-mail part :
  - hachée (SHA-256, avec le sel donné par le serveur) vers le serveur d’identité, pour trouver le compte ;
  - si ce serveur ne répond pas, vers l’annuaire, sous la forme d’un identifiant Tchap (« @ » devenu « - ») ;
  - en clair vers le serveur du compte (service `info` de Tchap) quand aucun compte n’est trouvé, pour savoir quel serveur Tchap dessert cette adresse.
- **Invitation par e-mail** : l’adresse part vers le serveur, qui la transmet au serveur d’identité. Celui-ci envoie le message.
- **Push (iPhone)** : l’abonnement de l’iPhone, c’est-à-dire le jeton donné par Apple, l’adresse de la passerelle, le nom de l’app et de l’appareil, et la langue. Le serveur l’oublie à la déconnexion.

## Notifications push sur iPhone (#54)

Quand Alpaga est en pause sur l’iPhone, c’est le serveur Tchap qui prévient, par une passerelle d’Alpaga et par Apple :

```
Serveur Tchap ──▶ passerelle d’Alpaga (Cloudflare) ──▶ Apple (APNs) ──▶ iPhone
```

L’abonnement demande au serveur le format `event_id_only`. Le serveur n’envoie donc que des identifiants :

| | Passerelle (Cloudflare) | Apple |
| --- | --- | --- |
| Jeton de l’iPhone, donné par Apple | Reçu | Reçu : il désigne l’iPhone |
| Identifiant du salon (`!…:serveur`, avec le nom du serveur Tchap qui l’a créé) | Reçu | Reçu |
| Identifiant du message (`$…`) | Reçu | Reçu |
| Nombre de non-lus | Reçu | Reçu (pastille de l’icône) |
| Identifiant de l’app, priorité, date de l’abonnement | Reçus | L’app et la priorité |
| Texte affiché | — | « Nouveau message », toujours le même |
| Texte, auteur, nom du salon | Jamais | Jamais |

- **La passerelle** est un Worker Cloudflare (dossier `push-gateway`). Elle transmet à Apple et ne garde rien : elle n’a ni base ni stockage. Elle refuse une requête qui contiendrait le texte ou l’auteur.
- **Cloudflare** héberge la passerelle et voit donc passer ces requêtes. Ses journaux (observabilité activée dans `wrangler.toml`) notent pour chaque appel :
  - l’adresse appelée, la méthode et le statut ;
  - les en-têtes, dont l’adresse IP de l’appelant, c’est-à-dire le serveur Tchap et pas l’iPhone ;
  - les lignes de la passerelle : refus, erreurs d’Apple avec l’identifiant de l’app.

  Le corps de la requête, qui contient le jeton et les identifiants, n’y est pas. Cloudflare garde ces journaux 7 jours au plus ([documentation](https://developers.cloudflare.com/workers/observability/logs/workers-logs/)).
- **Apple** voit, pour chaque notification, l’iPhone visé, l’heure et ce que montre le tableau.
- **Google (FCM)** ne voit rien. Alpaga n’a pas de push sur Android : il prévient seulement quand il tourne, au premier plan ou en arrière-plan, où un service le garde connecté tant qu’une session est ouverte (#205). Si un push Android arrive, cette page sera à revoir.

## Synthèse : vers un service de modèles (ordinateur, #1018, #1021)

La synthèse fait sortir des messages de Tchap. Le moteur lit les messages récents des canaux des réglages, puis lance iterion, un programme à part, qui les envoie au service de modèles dont l’agent a confirmé l’adresse et saisi la clé, dans la fenêtre de confirmation (#1033). Le service rend une synthèse. Le moteur la revalide et la range dans la base chiffrée du compte.

Les versions publiées ne la proposent pas encore : ni menu, ni téléchargement d’iterion, ni envoi. Il faut construire l’app avec la fonction Cargo `synthese`. Elle s’ouvrira quand iterion tournera isolé ([ADR 0003](adr/0003-iterion-dans-le-bac-du-systeme.md)), sur décision du responsable du projet.

La synthèse est désactivée par défaut. L’assistant (#1023) ne l’active qu’après avoir dit ce qui sort de l’appareil, et avec l’accord de l’agent.

- **À qui.** À l’adresse que l’agent a saisie. Elle doit être en `https`. Alpaga ne propose aucun service : le code ne contient aucune adresse par défaut.
- **Quand.**
  - à la demande (commande `digest_run_now`) ;
  - au rythme choisi, tant que la synthèse est activée et qu’une session est ouverte dans l’app. App fermée, rien ne part ;
  - pour un aperçu (commande `digest_preview`), avec les réglages qu’on lui donne, que la synthèse soit activée ou non. L’aperçu n’emploie que la clé rangée, et seulement si elle a été confirmée pour l’adresse demandée : la page ne donne jamais de clé, et sans clé confirmée pour cette adresse, rien ne part. Il en va de même de la liste des modèles (voir « La liste des modèles »).
- **Quels canaux.** Ceux des réglages que l’agent a encore rejoints : les canaux choisis, ou, en « Tous les canaux », ceux retenus au moment du choix et ceux ajoutés ensuite d’un geste. Jamais un canal à confirmer, rejoint après le choix, ni un canal écarté.
  - Jamais un message direct (salon marqué comme tel par le compte, `m.direct`, ou de règle d’accès Tchap `direct`), un salon ouvert aux externes, un espace, ni un salon dont la règle d’accès n’est pas connue. Avant chaque lecture, la règle d’accès du canal est relue sur le serveur : si cette lecture échoue, le canal n’est pas lu. Un canal exclu ne compte pas comme lu, et son repère n’avance pas.
  - Une conversation à deux sans marque de message direct est lue comme un canal.
  - Sans aucun canal à lire, l’exécution échoue et le dit : les canaux des réglages ont été quittés ou sont exclus.
- **Quels messages.**
  - Pour chaque canal, ceux arrivés depuis sa dernière lecture. La première fois, et pour un aperçu : ceux des dernières 24 heures environ.
  - Jamais un message daté de plus de 7 jours. Cinquante événements de suite plus anciens que la borne arrêtent la lecture du canal ; si ce canal n’avait pas encore été relu jusqu’à sa dernière lecture, la synthèse est dite tronquée, et la dernière exécution aussi, même sans synthèse.
  - 200 messages au plus par canal, les plus récents. 6 000 caractères au plus par message : la suite est coupée.
  - 60 000 caractères de texte en tout, et 240 000 caractères pour le lot entier, noms et heures compris, comptés comme le modèle les lit : au-delà, les messages les plus anciens ne partent pas, quel que soit leur canal.
  - Les messages texte, les notices et les actions (`m.emote`). D’une image ou d’un fichier, seul le texte de l’événement part (son champ `body`, en général le nom du fichier), jamais le contenu. Les vidéos, les sons, les messages supprimés et ceux que l’appareil ne sait pas déchiffrer ne partent pas.
- **Salons chiffrés.** Rien n’écarte un salon chiffré. Ses messages sont déchiffrés sur l’appareil, puis partent comme les autres : le service les lit. Le chiffrement de bout en bout de Tchap ne les couvre plus. Ce déchiffrement est celui du SDK ; les essais du moteur, qui ne chiffrent pas, ne l’exercent pas.
- **Ce qui part avec chaque message.** Six champs : son numéro dans le lot (`m1`, `m2`…), le nom du canal, le nom affiché de l’auteur, l’heure (UTC, à la seconde), le texte, et une marque qui dit si le message est de l’agent lui-même.
- **Aucun identifiant Matrix n’est joint** : ni celui de l’auteur, ni celui du salon, ni celui du message ou de son fil.
  - Un auteur sans nom affiché lisible s’appelle « Membre ». Un canal sans nom s’appelle « Canal sans nom ».
  - Un nom d’auteur ou de canal qui porte un identifiant Matrix (`@nom:serveur`, `#nom:serveur`, `!nom:serveur`, `$nom:serveur`) est remplacé de la même façon. Un nom part coupé à 200 caractères.
  - La citation qu’une réponse porte en tête, avec l’identifiant de l’auteur cité, est retirée : celle d’une réponse à un message comme celle d’une réponse à une action (`m.emote`), dans un fil aussi. Elle se reconnaît à sa première ligne, « > <@auteur:serveur> » ou « > * <@auteur:serveur> », quelle que soit la relation du message. Toute autre ligne citée a été tapée, et part, dans un message comme dans sa modification ; une première ligne tapée sous la forme d’une citation de repli est retirée comme elle.
  - Le texte, lui, part tel qu’il est écrit : un identifiant, une adresse ou un nom cités dans un message partent avec lui.
- **Ce qui part en plus.** La consigne de l’agent, les titres des dix dernières synthèses écrites depuis le dernier changement de service ou de canaux (aucun pour un aperçu), et le nom du modèle. Un salon quitté sans nouveaux réglages ne retire pas les titres déjà écrits : ils repartent vers le même service. Les réponses de l’assistant restent sur l’appareil : seule la consigne part.
- **La clé du service** part dans l’en-tête `Authorization` de chaque demande, vers l’adresse pour laquelle elle a été saisie. Le moteur ne l’écrit dans aucun fichier : iterion la reçoit par son environnement. Collée par quelqu’un dans un message du lot, dans le nom d’un auteur ou d’un canal, dans la consigne ou dans le titre d’une synthèse déjà écrite, elle est remplacée par « [clé retirée] » avant d’être donnée à iterion, et avant qu’un texte trop long soit coupé, coupée ou non par des blancs ou des caractères invisibles, quand elle fait au moins 16 caractères. Sur le vrai iterion, elle n’est ni dans le corps de la demande, ni dans un fichier du dossier de travail, même collée dans un message (essais `vrai_iterion_*`, lancés à la main ; sur le banc : `une_cle_collee_dans_un_message_ne_part_pas_au_modele`).
- **La liste des modèles.** Le moteur la demande lui-même, par `GET <adresse>/v1/models` et `GET <adresse>/v1/model/info`, avec la clé dans l’en-tête. Aucun message ne part, ni aucun nom de canal ou de personne. Il la demande dans trois cas. Quand l’agent clique « Vérifier » (commande `digest_models`). Quand l’agent confirme l’adresse et la clé dans la fenêtre de confirmation alors qu’aucun modèle n’est choisi, pour retenir le DeepSeek le plus récent (#1670) : la demande part avec la clé saisie, une fois la décision rangée. Et, sans clic, quand les réglages sont à l’écran, que la clé est confirmée et que le modèle manque : la page demande la liste où le choisir. Une adresse refusée, ou une fenêtre fermée sans confirmer, n’envoie rien ; une fois « Confirmer » cliqué, fermer la fenêtre n’arrête plus la demande. Le moteur ne suit aucune redirection, attend 10 secondes au plus, et lit 8 Mio au plus de chacune des deux réponses. « Désactiver et effacer » et la déconnexion arrêtent une liste en cours : une demande qui se connecte encore ne part pas.
- **Ce que le service voit en plus**, comme tout serveur joint : l’adresse d’où part la demande, et l’heure.
- **Ce que le service rend.** Un titre et des points. Le moteur ne garde que les points qui citent des messages du lot, avec dix messages cités au plus par point. Il retire les adresses web et les liens de messagerie (`mailto:`) que le lot ne contient pas, et les caractères invisibles, puis range la synthèse, chiffrée. Un point dont le titre, le résumé ou une source porte la clé du service, quand elle fait au moins 16 caractères, est écarté, et un titre de synthèse qui la porte devient « Synthèse » : la clé n’est ni rangée, ni montrée, ni journalisée.
- **Une demande refusée repart.** Si le service refuse la demande elle-même (code 400), iterion la renvoie une ou deux fois. Alpaga le relance ensuite une fois, sans raisonnement, si les réglages ne fixent pas d’effort et si iterion ne sait pas la raison du refus : pas pour un lot trop long, ni pour un budget épuisé (#1670). iterion redemande aussi une réponse mal formée. Les mêmes messages peuvent donc partir plusieurs fois, cinq au plus dans nos mesures, toujours au même service.
- **Ce qu’iterion joint.** Le service, et rien d’autre : mesuré sous Linux sur la version épinglée, avec le réglage que le moteur pose pour qu’iterion n’aille pas lire une liste de modèles sur un site public (`ITERION_MODEL_SPECS=off`).
- **Le journal du poste** reçoit, pour chaque exécution : le nombre de canaux lus et sautés, le nombre de canaux exclus au moment de lire, par raison et sans leur identifiant, le nombre de canaux des réglages qui ne sont plus rejoints, le nombre de messages, celui des messages que l’appareil n’a pas su déchiffrer, l’identifiant d’un canal sauté, l’issue, et la phrase de l’échec s’il y en a un. Jamais un texte de message, ni un texte du service ou d’iterion, ni la clé.
- **Ce qu’Alpaga ne maîtrise pas.** Ce que le service garde des messages, combien de temps, et à qui il les montre. Alpaga ne peut ni le savoir ni rien y effacer.

### Le moteur d’IA, téléchargé depuis GitHub (#1019)

iterion n’est pas livré avec l’app. Le moteur le télécharge depuis les versions publiées d’iterion sur GitHub, par la commande `iterion_install` : dans l’assistant, une fois l’accord de l’étape 1 donné ; et à l’ouverture des réglages, si la synthèse est activée et que le programme manque. Une synthèse ne télécharge rien : sans iterion installé, elle échoue.

GitHub voit alors l’adresse IP du poste, l’heure, un en-tête qui nomme Alpaga et sa version (`Alpaga/<version> (moteur de synthese; +https://github.com/SocialGouv-OpenSource/alpaga)`), et le fichier demandé, dont le nom dit le système et le processeur (par exemple `iterion-linux-amd64`). Rien du compte Tchap. Le téléchargement ne suit que des adresses de GitHub, en `https`.

## Rapports d’erreur, éteints (#1690)

Aucune version publiée n’en envoie : il faut l’adresse du serveur à la construction, et aucune ne la donne. Même avec elle, rien n’est relevé tant que l’agent n’a pas accepté.

| Question | Réponse |
| --- | --- |
| Ce qui part | Le type de l’erreur, sa place dans le code livré, la version d’Alpaga, le système et sa version, l’architecture, l’heure sans les minutes, et un identifiant tiré au hasard pour chaque rapport. Aucun texte libre. Le serveur voit l’adresse IP et est réglé pour ne pas la garder |
| Où | Au serveur Sentry de la Fabrique des ministères sociaux, en HTTPS, par le moteur seul |
| Pour quoi | Savoir qu’Alpaga plante ou échoue, et le corriger |
| Combien de temps | Sur le serveur : durée pas encore réglée, 30 jours voulus. Sur le poste : dans le dossier de données de l’app, `rapports/` (en attente, 30 jours au plus, et le dernier parti) et `rapports-choix.txt` (le choix). Ils restent après la déconnexion |
| Qui le lit | L’équipe `alpaga` de Sentry et les propriétaires de l’organisation |
| Comment le couper | « Rapports d’erreur », dans le menu du compte (onglet Compte au téléphone), visible seulement dans une version qui a l’adresse du serveur. Couper efface aussi les rapports, partis ou en attente ; seul un envoi déjà en route va au bout, 30 secondes au plus |

Sous Linux, où les agents sont peu nombreux, ces champs réunis peuvent désigner un petit groupe. La décision d’allumer se prend avec [rapports-d-erreur.md](rapports-d-erreur.md).

## Ce qu’Alpaga ne fait pas

- **Pas de statistiques d’usage ni de rapports d’erreur.** Les dépendances (`package.json`, `Cargo.lock`) ne contiennent aucune bibliothèque de mesure, de suivi ou de rapport d’erreur.
  - L’interface ne peut joindre aucun serveur, sauf pour le logo de Tchap (voir plus bas) : sa CSP ne lui permet de parler qu’au moteur.
  - Le moteur ne joint que le serveur Tchap du compte, le serveur d’identité de Tchap, le site d’un lien que l’agent écrit (aperçus de liens) et, sur ordinateur, GitHub pour les mises à jour (voir plus bas) et pour le moteur d’IA, et le service de modèles de la synthèse pour la liste de ses modèles. iterion, que le moteur lance pour une synthèse, joint ce même service (voir plus haut).
  - Selon ses réglages, le système (macOS, Windows, iOS, Android) peut envoyer ses propres rapports de plantage. Alpaga n’en envoie aucun.
- **Des aperçus de liens lus par l’app, jamais par le serveur Tchap (#16).**
  - Quand l’agent écrit un lien, le moteur d’Alpaga lit lui-même la page, dès la saisie, même si le message ne part pas. À l’envoi, il télécharge aussi son image. Le serveur Tchap ne va chercher aucune page.
  - Le site voit l’adresse IP du poste, l’heure, l’adresse de la page et un en-tête qui dit qui lit : `Alpaga/<version> (link preview; +https://github.com/SocialGouv-OpenSource/alpaga)` (#622). Il ne reçoit ni cookie, ni page d’origine, ni rien du compte Tchap. La connexion est directe, sans le proxy du système.
  - Seuls les sites publics sont lus, jamais une adresse du réseau local : 256 Kio de page au plus, 1 Mio d’image.
  - Le titre, la description et l’image partent avec le message, chiffrés dans un salon chiffré. Les destinataires voient l’aperçu sans contacter le site.
  - Le réglage « Aperçus de liens », dans la fenêtre Apparence, les coupe : Alpaga ne lit alors aucune page.
  - Un lien ne s’ouvre dans le navigateur que si l’agent clique. Les liens de La Suite numérique sont reconnus à leur adresse, sans appel au service.
- **Une recherche de mise à jour, sans donnée de compte (#10).** Sur ordinateur, Alpaga demande à GitHub, au lancement puis toutes les 6 heures, s’il existe une version plus récente. GitHub voit l’adresse IP du poste et l’heure, jamais le compte Tchap. Au téléchargement d’une mise à jour, l’archive demandée dit le système. La nouvelle version ne s’installe que sur un clic de l’agent. Le téléphone ne cherche rien : il se met à jour par sa boutique.
- **Pas de micro ni de caméra sans un clic (#875, #964).** Aucune page de la fenêtre n’obtient la caméra ni le partage d’écran. Le micro n’est accordé que sur Mac, pour un message vocal : une seule demande, dans les 5 secondes qui suivent l’appel de la page au clic de l’agent, et seulement jusqu’à la fin de cet enregistrement. Le moteur ne voit pas le clic : il croit la page, et seules les pages de l’app s’ouvrent dans la fenêtre. L’enregistrement fini, envoyé ou jeté, le moteur arrête toute capture du micro par la fenêtre, même si la WebView a gardé l’accord, et le vérifie deux fois par seconde. macOS demande en plus son propre accord la première fois, et montre un point orange pendant toute capture. L’enregistrement reste dans la page jusqu’à l’envoi, chiffré comme un fichier joint dans un salon chiffré ; jeté, il n’est gardé nulle part.
- **Une exception** : le logo de Tchap est chargé depuis `www.tchap.gouv.fr` quand l’agent ouvre l’aperçu de sa signature mail. Ce site voit alors l’adresse IP du poste et l’heure.

## Limites connues

- La liste des messages enregistrés (identifiants des salons et des messages) est dans les données du compte, que le serveur ne chiffre pas (#26).
- La dernière position lue de chaque canal, et l’heure à laquelle l’agent le quitte, sont dans les données du compte, que le serveur ne chiffre pas (#366).
- Après la déconnexion, la WebView garde aussi les avatars en cache et les réglages (#148).
- Sur iPhone, le stockage de la WebView (réglages) entre dans les sauvegardes.
- La base locale chiffre les contenus, pas le fichier entier.
- Après « Désactiver et effacer », la synthèse n’a plus rien que l’app puisse relire. La clé du service et les autres valeurs, toujours chiffrées, peuvent rester dans les fichiers de la base jusqu’à la déconnexion, qui les supprime (#1020).
- La synthèse fait sortir des messages de Tchap, ceux des salons chiffrés compris, vers un service qu’Alpaga ne connaît pas (#1021). Ce que ce service en garde ne dépend pas d’Alpaga.
- Le texte d’un message part tel qu’il est écrit, avec les noms, les adresses et les identifiants qu’il cite. Le nom affiché de son auteur et le nom de son canal partent avec lui.
- Le temps d’un lancement d’iterion, les messages du lot sont en clair sur le disque, dans le dossier de la base du compte (#1021). Si l’app plante, ou si iterion ne rend pas la main quand on l’arrête, ce dossier peut rester jusqu’à l’ouverture de session suivante, « Désactiver et effacer » ou la déconnexion.
- Pendant un lancement, la clé du service est dans l’environnement du processus iterion.
- Le mandataire et les certificats du poste passent à iterion (variables `HTTPS_PROXY`, `SSL_CERT_FILE` et leurs voisines). Leur effet sur l’envoi au service n’a pas été mesuré, ni la façon dont iterion vérifie le certificat du service : les essais n’emploient qu’un faux service, en `http` sur la boucle locale. Aucun ne joint un vrai service de modèles.
- Les essais qui lancent iterion, le vrai ou un faux, n’existent que pour Mac et Linux, et la CI ne lance les essais du moteur que sous Linux. À l’écriture de #1021, la synthèse n’a été lancée ni sur Mac ni sous Windows : ce qui précède n’y est pas mesuré.
- Par défaut, les notifications montrent le début du message, qui reste dans le centre de notifications du système. Le réglage « Montrer le texte des messages », dans la fenêtre Notifications, l’enlève.

## Vérifications

Relevé dans le code le 2026-12-13 :

- dépendances : `package.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` ;
- CSP : `src-tauri/tauri.conf.json` ;
- appels réseau du moteur : `src-tauri/src/matrix.rs` (SDK, serveur d’identité, service `info`) ;
- stockage de l’interface : clés `alpaga.*` de `src/lib/store.ts`, `src/lib/theme.ts` et `src/components/Welcome.tsx` ;
- notifications : `src-tauri/src/notifications.rs` ;
- sauvegardes :
  - Android : `res/xml` du projet Android ;
  - iOS : classe d’accès de l’élément du trousseau, réservé à l’appareil (`src-tauri/src/storage.rs`), et exclusion du dossier `stores` (`src-tauri/src/backup.rs`) ;
- passerelle : `push-gateway/` et `src-tauri/src/push.rs` de #54. Pour les journaux de Cloudflare, sa documentation.

Relevé dans le code le 2026-12-23, pour la synthèse et le moteur d’IA :

- les canaux exclus au moment de lire : `digest_judge` dans `src-tauri/src/matrix/digest/run.rs`, appelé par `collect` (`collect.rs`) juste avant la lecture de chaque canal, `digest_read_exclusion` et `exclusion` dans `src-tauri/src/matrix/digest.rs` ;
- ce qui est lu, et les noms qui partent : `src-tauri/src/matrix/digest/collect.rs` ;
- ce qui part avec chaque message : `sent` et `recipe` dans `src-tauri/src/matrix/digest/recipe.rs`, et le workflow `digest.bot` à côté ;
- la clé et l’adresse : `src-tauri/src/matrix/digest/secret.rs`, puis `Service`, `invocation` et `models` dans `src-tauri/src/iterion/desktop/workflow.rs` ;
- le dossier de travail et son effacement : `Workdir`, `sweep` et `blocking` dans le même fichier, `digest_opened` et `digest_halted` dans `src-tauri/src/matrix/digest/run.rs`, `teardown` dans `src-tauri/src/matrix.rs` ;
- ce qui est rangé : `write` dans `run.rs`, `source` dans `src-tauri/src/matrix/digest/output.rs` ;
- le téléchargement d’iterion : `github`, `fetch` et `USER_AGENT` dans `src-tauri/src/iterion.rs`.

Hors la synthèse, aucun essai automatique ne vérifie ces points. Pour elle, des essais du moteur gardent ce qui part (`un_corpus_hostile_ne_fait_partir_aucun_identifiant_matrix`, `aucun_identifiant_matrix_ne_part_vers_iterion`, `aucun_identifiant_matrix_du_lot_n_entre_dans_la_recette`, et les essais des noms et des plafonds dans `collect_tests.rs`) et ce qui reste (`le_dossier_de_travail_disparait_apres_un_succes`, `le_dossier_de_travail_disparait_apres_un_echec`, `desactiver_arrete_iterion_et_efface_tout`). Ce que le vrai iterion envoie n’est essayé qu’à la main (`vrai_iterion_*`). Il faut relire cette page à chaque changement de dépendance, de CSP ou d’appel réseau.
