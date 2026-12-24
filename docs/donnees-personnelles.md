# Données personnelles

Ce qu’Alpaga traite, où, et qui peut le voir. Page interne, pour l’équipe et pour un avis éventuel du délégué à la protection des données.

Elle décrit le code du 2026-12-13 : la version 0.2.0, plus les notifications push sur iPhone de #54, pas encore fusionnées, les messages enregistrés de #101 et #26, la dernière position lue de #366 et le journal du bureau dans un fichier de #345 (2026-12-14). Elle est à revoir à chaque changement de ce qui sort de l’appareil. Le détail de la connexion, de la session et de la base locale est dans [`connexion-et-donnees.md`](connexion-et-donnees.md).

## En bref

- Alpaga est un client de Tchap. Les comptes, les salons et les messages sont sur les serveurs de Tchap, comme avec les applis officielles. Alpaga n’a aucun serveur qui les reçoive.
- Sur l’appareil, la session est confiée au système et la base locale est chiffrée. Restent lisibles : les avatars en cache, quelques réglages, les notifications affichées et, sur ordinateur, le journal jusqu’à la déconnexion.
- Pour le push sur iPhone, une passerelle d’Alpaga hébergée chez Cloudflare, puis Apple, voient des identifiants techniques et l’heure de chaque notification. Ils ne voient jamais le texte, l’auteur ni le nom du salon.
- Il n’y a aucune statistique d’usage, aucun rapport d’erreur, aucun service tiers.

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

## Sur l’appareil

| Donnée | Où | Protection | Effacée |
| --- | --- | --- | --- |
| Session : adresse du serveur, identifiants du compte et de l’appareil, jetons d’accès, phrase de passe de la base locale | Trousseau (Mac, iPhone), gestionnaire d’identification (Windows), trousseau du bureau par Secret Service (Linux), fichier du dossier privé de l’app (Android) | Celle du système. Sur Android, le fichier est chiffré par une clé du Keystore | À la déconnexion |
| Base locale du SDK : salons, membres, messages reçus, clés de chiffrement, avatars, pièces jointes reçues (cache des médias du SDK), brouillons | Dossier de données de l’app. Sur iPhone, dossier du groupe d’apps, que l’extension de notification lit aussi pour déchiffrer les messages (#124) | Contenus chiffrés, mais pas la structure des fichiers | À la déconnexion |
| Messages enregistrés : texte, auteur, salon, date | Base locale du compte | Chiffrés, par une clé protégée par la phrase de passe de la session (#101) | À la déconnexion |
| Rappels : message (texte, auteur, salon, date) et heure du rappel (#661) | Base locale du compte | Chiffrés, avec la même clé que les messages enregistrés | Quand le rappel échoit ou est annulé, et à la déconnexion |
| Ordinateur : synthèse (#1018, #1020, #1033). Ses réglages (adresse et modèle du service, canaux à lire, consigne, réponses de l’assistant, rythme), la clé du service avec l’adresse pour laquelle elle a été saisie dans la fenêtre de confirmation, une adresse en attente de confirmation (sans clé), les canaux écartés du mode « Tous », les synthèses écrites avec les extraits de messages qu’elles citent (texte, auteur, salon, date), le repère « vu jusqu’à », la dernière exécution et l’endroit où la lecture de chaque canal s’est arrêtée | Base locale du compte | Chiffrés, avec la même clé que les messages enregistrés. La clé du service ne quitte pas le moteur, et ne passe jamais par la page principale | Par « Désactiver et effacer », et à la déconnexion |
| Mentions récentes : les 200 derniers messages qui mentionnent l’agent (texte, 500 caractères au plus, auteur, salon, date), relevés à leur arrivée, déchiffrés, par les règles de notification du compte, et une fois par session dans les notifications que le serveur garde déjà (#629) | Base locale du compte | Chiffrées, avec la même clé que les messages enregistrés | À la déconnexion |
| Ordinateur : index de recherche de tout l'historique lu par l'appareil, et d'environ trois mois remontés en tâche de fond depuis les serveurs de Tchap : les mots des messages, leur salon, leur auteur et leur date (#672) | Dossier de la base locale, `recherche/` | Chiffré (AES-CTR et HMAC-SHA256), par une clé tirée de la phrase de passe de la session | À la déconnexion |
| Avatars affichés | Cache disque de la WebView | Aucune | Restent après la déconnexion (#148) |
| Réglages : thème, dernier serveur choisi, sections repliées, filtre des fils | Stockage local de la WebView | Aucune | Restent après la déconnexion (#148) |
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

- **Connexion** : avec Tchap, elle se fait dans le navigateur, sur la page du serveur. Alpaga ne voit jamais le mot de passe. Une option, absente par défaut et activée sur ordinateur par un fichier posé sur le poste (`autre-serveur.json`), permet de se connecter à un autre serveur Matrix : dans ce cas seulement, le mot de passe est tapé dans l’app et envoyé à ce serveur, en HTTPS (sauf sur cet ordinateur). Alpaga ne le garde pas et ne l’écrit pas au journal. Dans la liste des appareils du compte, l’appareil créé s’appelle « Alpaga (Mac) », « Alpaga (Windows) », « Alpaga (Linux) », « Alpaga (iOS) » ou « Alpaga (Android) ».
- **Messages** : ce que l’agent écrit ou fait dans un salon. Dans un salon chiffré, le serveur ne lit pas le contenu. Il voit qui écrit, où, quand, la taille, et à quel message se rattache une réaction, une modification ou une réponse dans un fil. Une photo envoyée part sans sa position GPS ni ses autres métadonnées, sauf l’orientation (JPEG, PNG, WebP, GIF ; #365, #370). Une photo HEIC part en fichier, sans sa position ni son XMP (#370). Une vidéo MOV ou MP4 part sans sa position, son appareil, son logiciel ni sa date de prise de vue (#400) ; un son M4A, sans ses étiquettes (titre, artiste). Une photo ou une vidéo qu’Alpaga n’a pas pu nettoyer de sa position ne part pas d’elle-même : fichier abîmé, photo brute (TIFF, DNG, CR3, RAF…), vidéo AVI ou WebM, piste de télémétrie d’une GoPro ou d’un drone. Alpaga demande d’abord à l’agent, et « Ne pas l’envoyer » est le choix par défaut (#450).
- **Lecture** : les accusés de lecture sont publics. Les membres d’un salon voient jusqu’où l’agent a lu, comme dans Tchap. En quittant un canal, et quand Alpaga passe en arrière-plan, ferme sa fenêtre ou quitte avec un canal ouvert, Alpaga avance aussi la dernière position lue (`m.fully_read`) de ce canal (#390). Les autres membres ne la voient pas ; le serveur la garde dans les données du compte, et Tchap web et les autres appareils de l’agent la lisent (#366).
- **Saisie** : pendant que l’agent écrit dans la zone de saisie d’un canal, Alpaga envoie l’indication « en train d’écrire » (`m.typing`), comme Tchap : les membres du salon voient qu’il écrit, pas ce qu’il écrit. Elle s’arrête à l’envoi, quand le texte est vidé, après 5 secondes sans frappe, ou en quittant le canal. Alpaga ne l’envoie pas depuis un fil, ni pendant la modification d’un message (#605). Elle est activée par défaut, comme dans Tchap ; l’agent la coupe avec « Signaler quand j’écris », dans « Apparence ». Coupée, Alpaga n’envoie plus rien, et montre toujours qui écrit chez les autres.
- **Profil** :
  - la photo choisie, recadrée et réduite sur l’appareil ;
  - la « liste rouge » de Tchap (`im.vector.hide_profile`), qui retire le compte de l’annuaire.
- **Sections de la barre latérale** : leurs noms et les salons rangés, dans les données du compte, au format de Tchap web (`im.vector.web.settings` et étiquettes des salons).
- **Messages enregistrés** (#26) : la liste, dans les données du compte (`fr.gouv.social.alpaga.saved_messages`), pour la retrouver sur tous les appareils. Pour chaque message, seulement les identifiants du salon, du message et de son fil : ni texte, ni auteur. Ces données ne sont pas chiffrées sur le serveur, qui voit donc quels messages l’agent a enregistrés. Elles restent après la déconnexion, jusqu’à leur retrait dans Alpaga. Un message enregistré sur un autre appareil est relu dans son salon, comme tout message chargé.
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

## Ce qu’Alpaga ne fait pas

- **Pas de statistiques d’usage ni de rapports d’erreur.** Les dépendances (`package.json`, `Cargo.lock`) ne contiennent aucune bibliothèque de mesure, de suivi ou de rapport d’erreur.
  - L’interface ne peut joindre aucun serveur, sauf pour le logo de Tchap (voir plus bas) : sa CSP ne lui permet de parler qu’au moteur.
  - Le moteur ne joint que le serveur Tchap du compte, le serveur d’identité de Tchap, le site d’un lien que l’agent écrit (aperçus de liens) et, sur ordinateur, GitHub pour les mises à jour (voir plus bas).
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

Aucun essai automatique ne vérifie ces points. Il faut relire cette page à chaque changement de dépendance, de CSP ou d’appel réseau.
