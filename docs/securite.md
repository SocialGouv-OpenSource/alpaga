# Sécurité d'Alpaga : constats des revues

Ce document rassemble les constats des revues de sécurité du code et de la configuration. Le résumé pour les utilisateurs est dans le README, section « Sécurité ».

## Modèle de menace

Le modèle complet est dans [modele-de-menaces.md](modele-de-menaces.md). Il dit ce qu'Alpaga protège, contre qui, et où se vérifie chaque défense. En résumé :

L'interface ne charge que ses propres fichiers : aucune page distante, aucun script venu du réseau. Le risque principal est donc un message piégé (HTML, Markdown, lien) qui réussirait à exécuter du code dans la page. Ce code pourrait appeler toutes les commandes du moteur : envoyer des messages, inviter, changer des rôles, se déconnecter.

Deux défenses s'y opposent :
1. **Le rendu des messages.** Aucun HTML reçu n'est injecté dans la page : il est converti en éléments React d'une liste blanche (revue : #36).
2. **La CSP.** Elle n'autorise que les scripts de l'app, et la page ne peut rien envoyer sur le réseau.

## Configuration Tauri (revue du 2026-12-13, #39)

### Permissions de la page

| Permission | Usage |
| --- | --- |
| `core:default` | Événements envoyés par le moteur (`listen`), lecture de l'état de la fenêtre |
| `opener:allow-open-url`, limitée à `https:`, `http:` et `mailto:` | Liens des messages, ouverts dans le navigateur ou la messagerie du système (`openExternal`, qui accepte déjà ces trois schémas, et eux seuls) |
| `core:window:allow-start-dragging` | Déplacement de la fenêtre par la barre de titre du Mac (`data-tauri-drag-region`) |
| `core:window:allow-set-theme` | Thème clair, sombre ou du système (`theme.ts`) |
| `notification:allow-is-permission-granted` (iOS et Android) | Le greffon de notification vérifie l'autorisation au démarrage |

Deux permissions ont été retirées :
- `opener:allow-reveal-item-in-dir`, comprise dans `opener:default` et jamais utilisée ;
- `core:window:allow-set-badge-count` : le moteur pose la pastille lui-même, sans passer par la page.

**Risque accepté.** `core:default` donne aussi à la page les commandes des menus et de l'icône de la barre des menus, que l'interface n'utilise pas. Réduire cette liste demanderait un essai complet de l'app, pour un gain faible : un script injecté aurait de toute façon accès aux commandes d'Alpaga.

### CSP (`tauri.conf.json`)

- **Scripts** : seulement ceux de l'app (`script-src 'self'`), plus les empreintes que Tauri ajoute pour les siens.
- **Réseau** : seulement le pont vers le moteur (`connect-src ipc:`). La page n'a ni jeton d'accès ni moyen d'envoyer une requête.
- **Images** : celles de l'app, `data:`, `blob:`, les avatars servis par le moteur (`alpaga-media:`), et le logo de Tchap pour l'aperçu de la signature mail.
- **Styles en ligne** : autorisés (`'unsafe-inline'`). Un style injecté ne peut rien faire fuir, puisque les images, les polices et les connexions restent limitées.
- **Ajouts du 2026-12-13** : `object-src 'none'`, `base-uri 'none'` et `form-action 'none'`. Aucun formulaire de l'app n'est réellement envoyé : chacun appelle `preventDefault`.
- **En développement** (`devCsp: null`) : aucune CSP.
- `withGlobalTauri` reste désactivé, et les outils de développement du navigateur sont absents des versions publiées.
- **Navigation de la fenêtre** (#364) : la fenêtre principale ne charge que les pages de l'app (`on_navigation`, dans `navigation.rs`), au lancement comme quand Android la recrée. Un lien web ou une adresse e-mail s'ouvre dans le navigateur ou la messagerie du système, comme un lien d'un message. Toute autre adresse est refusée : fichier local, `data:`, `blob:`, adresse locale, autre schéma. Une page distante ne peut donc pas prendre la place d'Alpaga, par exemple après un lien lâché dans la fenêtre. Essai : `navigation::tests`.

### Protocole `alpaga-media:`

- **Rôle.** Le moteur sert les avatars depuis le cache du SDK ou depuis le serveur, et les images des messages. La page n'a jamais le jeton d'accès, ni les clés des fichiers chiffrés.
- **Adresse.** Elle est vérifiée caractère par caractère : nom du serveur, puis identifiant du média. Une adresse invalide reçoit une erreur 400. L'adresse d'une image de message est l'identifiant de l'événement (il commence par `$`, ce qu'un nom de serveur ne fait jamais) : le moteur ne sert que les images des messages qu'il a affichés (jamais un autre fichier), et seulement après le feu vert de l'antivirus : la vignette, ou l'image entière avec `?full`, seule requête acceptée.
- **Type.** Il est déduit des premiers octets : PNG, JPEG, GIF ou WebP, sinon `application/octet-stream`. Jamais de SVG, donc jamais de script dans une image.
- **Lecture.** La page peut afficher ces images, mais pas les lire par le protocole : `alpaga-media:` est absent de `connect-src`. Pour « Copier l'image » (#144), elle reçoit les octets de l'image entière par la commande `media_image`, après le même feu vert.
- **Cache.** Les réponses, avatars comme images des messages, portent `Cache-Control: no-store` : la WebView ne garde aucune image sur le disque, une image déchiffrée n'y est donc jamais écrite en clair. Le cache est celui du SDK, dans la base chiffrée du compte, effacée à la déconnexion (test : `images_stay_out_of_the_webview_cache`).

### Antivirus des pièces jointes (#143)

- **Avant tout téléchargement.** Le proxy antivirus de Tchap analyse le fichier et sa vignette (`scan`, ou `scan_encrypted` pour un fichier chiffré). Un fichier refusé (`MCS_MEDIA_NOT_CLEAN`, type interdit) n'est jamais téléchargé ; une analyse impossible non plus. Essai : `piece_jointe_analysee_avant_tout_telechargement`.
- **Clés des fichiers chiffrés.** Elles partent chiffrées pour le proxy seul (`PkEncryption` de vodozemac, clé publique donnée par le proxy), jamais en clair, comme dans les clients Tchap. Essai : `the_scanner_reads_the_encrypted_keys`.
- **Mémoire.** Les clés des fichiers et les verdicts restent dans le moteur, en mémoire, et sont oubliés à la déconnexion.
- **Enregistrer (#144).** Un fichier sain va dans le dossier Téléchargements, et nulle part ailleurs : pas de fenêtre d'enregistrement, donc pas de greffon d'accès aux fichiers. Son nom est nettoyé (sans chemin, caractère de contrôle, de mise en forme invisible ou séparateur de ligne, point au début ni nom réservé de Windows), et la page affiche le nom d'une pièce jointe avec le même remplacement des caractères invisibles (`attachmentName`). Il n'écrase jamais un fichier existant : création exclusive, puis « nom (1).ext ». Essais : `piece_jointe_enregistree_dans_telechargements`, `safe_file_names`, `format_characters`, `copies_are_numbered`.
- **Marqué comme venu d'Internet.** Comme dans les navigateurs, le fichier enregistré porte la marque des fichiers téléchargés, et le système le vérifie avant de l'ouvrir. Sur Mac, c'est l'attribut `com.apple.quarantine`, posé par Foundation comme pièce jointe d'une messagerie : Gatekeeper s'applique, et macOS note la date et l'application dans son historique des quarantaines, sans le nom du fichier ni d'adresse. Sous Windows, c'est le flux `Zone.Identifier` en zone 3 (Internet) : SmartScreen et le mode protégé d'Office s'appliquent. Linux n'a pas d'équivalent. Si la marque ne peut pas être posée (disque qui ne la garde pas), le fichier reste enregistré, comme dans les navigateurs, et le journal le signale. Essais : `saved_files_are_quarantined` (Mac), `internet_zone_stream` (partout), `saved_files_carry_the_internet_zone` (Windows seulement).
- **Afficher dans le dossier.** Le moteur garde le chemin des fichiers enregistrés pendant la session ; la page ne le connaît pas et ne peut montrer que ceux-là. Les fichiers enregistrés restent dans Téléchargements après la déconnexion : ils appartiennent à l'agent, comme dans un navigateur.

### Fichiers joints envoyés (#146)

- **Choix des fichiers.** Le trombone, le glisser-déposer ou une image collée : la page ne reçoit que les fichiers que la personne a choisis. Le glisser-déposer natif de Tauri est coupé (`dragDropEnabled: false`), qui donnait à la page le chemin des fichiers : seul celui du navigateur reste, sans chemin. Un fichier lâché hors de la conversation n'est pas ouvert à la place de l'app.
- **Transport.** La page donne les octets au moteur dans le corps de la commande `media_send`, sans passer par du JSON ; la description du fichier (nom, type, dimensions d'une image) arrive en JSON dans un en-tête, en ASCII. Le fichier reste en mémoire, jamais écrit sur le disque ; l'aperçu d'une image est une adresse `blob:`, rendue à la mémoire quand la carte part ou à la déconnexion.
- **Limite.** Le moteur compare chaque fichier à la limite du serveur (`m.upload.size`) avant tout envoi : un fichier trop gros n'est pas téléversé. Essai : `fichier_joint_envoye_dans_le_salon`. La page la compare aussi, avant de lire le fichier en mémoire : à l'ajout, puis de nouveau à l'envoi. Tant que le serveur ne l'a pas donnée, elle est relue, et un plafond de repli de 100 Mio s'applique : un fichier de plusieurs Go n'est jamais lu en entier pour rien. Essais : `store-uploads.test.ts`.
- **Images.** Seules celles dont la page montre un aperçu (PNG, JPEG, GIF, WebP) partent en image (`m.image`). Leur format se lit à leurs premiers octets, pas au type annoncé par le navigateur, qui vient du nom du fichier (#370) : un fichier renommé en `.png` sans être une image part en fichier quelconque. Les autres partent en fichier quelconque (`m.file`, `application/octet-stream`) : un SVG peut contenir du script, et d'autres clients l'ouvriraient comme un document. Essai : `fichier_joint_envoye_dans_le_salon`.
- **Métadonnées des photos (#365).** Avant l'envoi, le moteur retire d'un JPEG l'EXIF (position GPS, appareil, dates, vignette d'origine), le XMP, l'IPTC et les commentaires ; d'un PNG, ses textes et son EXIF ; d'un WebP, son EXIF et son XMP. Seule l'orientation reste, dans un EXIF réduit à elle (JPEG, PNG). Rien ne part après la fin d'un JPEG (`FF D9`) : ni la vidéo d'une « photo animée », ni les images secondaires et leurs métadonnées. L'image elle-même n'est pas décodée : les blocs de métadonnées sont retirés tels quels (`matrix/photos.rs`, sans dépendance). Un fichier qui ne se découpe pas comme prévu n'est pas nettoyé, et le journal le note (voir #450, plus bas) ; aucune entrée ne fait paniquer le moteur (essais de troncatures, d'octets altérés au hasard et de longueurs incohérentes, proposés par QUALITE). D'un GIF (#370), le moteur retire les commentaires et les blocs d'application, dont le XMP, sauf la boucle d'une animation et le profil de couleur. D'un HEIC, d'un HEIF ou d'un AVIF (#370), il efface sur place l'élément EXIF (réduit à l'orientation) et l'élément XMP de la boîte `meta` : la taille du fichier ne change pas, ni la place de l'image. Sa lecture de `iloc` est bornée : chaque morceau a une longueur, et toutes les métadonnées ensemble tiennent dans le fichier (relecture de QUALITE). Ces photos partent en fichier joint, sans aperçu. Une photo renommée est traitée selon son vrai format. D'une vidéo MOV ou MP4 (#400), il vide les atomes `©…`, `loci` et `XMP_` des données de l'utilisateur (`udta`) en les changeant en boîtes `free`, met à zéro les valeurs de position, d'appareil, de logiciel et de date des métadonnées de QuickTime (`meta`), et met en blancs le XMP d'Adobe : sans réencoder la vidéo, et sans rien déplacer. Les éléments `©…` d'un `meta` de style iTunes sont vidés de même. Le format se lit à la marque principale de `ftyp` ou à une marque compatible (caméras XAVC…). Une piste dans une piste n'est pas lue : la profondeur ne suit pas le fichier (relecture de QUALITE). Un son M4A passe par le même nettoyage : ses étiquettes `©…` (titre, artiste) sont vidées (relecture de QUALITE). Essais : `photos::tests`, `videos::tests`, et le téléversement exact dans `fichier_joint_envoye_dans_le_salon`.
- **Fichier que le moteur ne sait pas nettoyer (#450).** Une photo ou une vidéo abîmée, un format qu'il ne lit pas (TIFF et photos brutes qui en dérivent, dont le DNG ; photos brutes reconnues à leur signature même sans type, RAF, X3F, CRW et MRW, #459 ; CR3 de Canon ; AVI, Matroska, WebM ; fichier que le navigateur annonce comme photo ou vidéo), ou une vidéo avec une piste de télémétrie (`gpmd` de GoPro, `djmd` de DJI, `camm`) garde peut-être sa position. `media_send` rend alors `uncleaned`, sans rien téléverser. La page pose une seule question pour tous ces fichiers, après l'envoi des autres, dans une fenêtre `alertdialog` commune au bureau et au téléphone : « Ne pas l'envoyer » a le focus, et Échap ou un clic à côté valent ce choix. Le fichier ne part qu'avec l'accord de l'agent (`sendUncleaned`), tel quel ou nettoyé autant que possible. Le SVG, le BMP et les icônes ne portent pas de position : ils partent sans question. Essais : `uploads::tests`, `fichier_joint_envoye_dans_le_salon`, `store-uploads.test.ts` et `e2e/commun/fichiers-non-nettoyes.spec.ts`.
- **Nom du fichier (#371).** Venu du disque, il part sans caractère de contrôle, de mise en forme invisible ni séparateur de ligne : chacun devient « _ », comme dans le nom d'une pièce jointe reçue (`visible_name`). Sans cela, `facture` + U+202E + `fdp.exe` s'afficherait « factureexe.pdf » chez les destinataires. La carte du fichier, dans la zone de saisie, montre déjà ce nom (`attachmentName`). Essais : `visible_file_names`, et l'événement envoyé dans `fichier_joint_envoye_dans_le_salon`.
- **Chiffrement.** Dans un salon chiffré, le SDK chiffre le fichier avant de le téléverser, comme dans les autres clients Matrix : le serveur ne reçoit que le fichier chiffré.

### Lien de retour de connexion

À la fin de la connexion, le navigateur rouvre Alpaga par `fr.gouv.social.alpaga://sso?state=…`. Le moteur n'accepte que ce schéma, l'hôte `sso` et le code aléatoire de la connexion en cours. Ce code fait 128 bits, tirés de l'aléa du système, et ne sert qu'une fois. Tout autre lien est ignoré ; le journal note l'hôte, sans le reste de l'adresse. Ce contrôle est dans `src-tauri/src/matrix/sso.rs`, avec ses essais (#56).

### Commandes du moteur

L'interface dispose de 65 commandes, dont les deux de « Mes fils » (#59), les trois de « Modifier et supprimer » (#68) : `message_edit`, `message_redact` et `room_rights`, les quatre des messages enregistrés (#101, #26) : `saved_list`, `saved_add`, `saved_remove` et `saved_import`, les six des pièces jointes (#143, #144, #146) : `media_scan`, `media_image`, `media_save`, `media_reveal`, `media_upload_limit` et `media_send`, et les deux des brouillons (#317) : `draft_load` et `draft_save`.

- **Identifiants.** Ceux des salons, des messages et des personnes passent par les types de Matrix (`RoomId::parse`, `EventId::parse`, `UserId::parse`) avant tout usage. Le serveur vérifie ensuite les droits.
- **Fichiers.** Aucune commande ne lit ni n'écrit un fichier choisi par la page.
- **Messages enregistrés.** La page confie la liste au moteur. Il chiffre le texte, l'auteur et la date dans la base du compte : rien n'en reste dans le stockage de la WebView. Dans les données du compte, qui ne sont pas chiffrées sur le serveur, il ne range que les références : salon, message, fil (#26). `saved_add` refuse un message sans identifiant du serveur. `saved_import` ne reprend de l'ancienne liste en clair que les messages des salons dont le compte est membre.
- **Brouillons.** La page confie le texte en cours d'écriture au moteur, qui le range dans la base chiffrée du compte : rien n'en reste dans le stockage de la WebView. Un brouillon ne vaut que pour un salon connu de la session (test : `le_brouillon_est_chiffre_dans_la_base`).
- **Liens épinglés.** Seulement en `https:` ou `http:`. Le titre et l'adresse sont échappés dans le HTML envoyé (test : `pinned_link_title_cannot_inject_html`).
- **Serveur d'identité.** Son adresse est fixe : celui de Tchap. Une adresse e-mail n'y part que sous forme d'empreinte SHA-256, salée par le serveur.
- **Serveur de connexion.** Il est choisi dans la liste des serveurs Tchap de l'écran de connexion (`servers.ts`). Le moteur ne revérifie pas ce choix, ce qui est sans conséquence : la commande est refusée quand une session est déjà ouverte. Avec Tchap, le moteur ouvre la page de connexion du serveur dans le navigateur ; Alpaga ne voit jamais le mot de passe. Une option, absente par défaut et activée sur ordinateur par un fichier posé sur le poste (`autre-serveur.json`), permet de se connecter à un autre serveur Matrix : dans ce cas seulement, le mot de passe est tapé dans l'app et envoyé à ce serveur, en HTTPS (sauf sur cet ordinateur). Alpaga ne le garde pas et ne l'écrit pas au journal.

### Écran, micro, caméra et dictée dans un onglet

Une page posée dans un onglet à côté du chat ne reçoit que ce que sa déclaration nomme (`src-tauri/src/coque/declaration.rs`). Aucune ne peut déclarer l'écran ni la dictée. Le PARC est au registre, éteint : rien n'apparaît sans le fichier de configuration du poste.

**Sur Mac, les deux preuves exigées pour l'écran avant d'allumer une intégration sont faites, sur macOS 26.7.3** : dans une vraie app, sur une machine de GitHub, le 24 décembre 2026.

- **Le témoin de l'écran.** Avec les réglages décrits plus bas, ni la page ni ses cadres n'ont de quoi demander l'écran, même après un vrai clic. Sans eux, ils l'ont.
- **La fermeture de l'app.** Sans ces réglages, la page qui demande l'écran ferme tout Alpaga. Le rapport d'arrêt de macOS montre où : dans WebKit, qui s'arrête en préparant cette demande (`GPUProcessProxy::updateSandboxAccess`, appelé par `promptForGetDisplayMedia`).
- **Ce qu'on ne sait pas** : quelle vérification de WebKit échoue, et si d'autres versions de macOS se ferment aussi.

**Le plein écran d'un onglet, sur Mac**, est prouvé dans une vraie app sur puce Apple, macOS 26.7.3, le 24 décembre 2026 : le Dock ne vient plus sur la page avec la souris, et revient à la sortie (#1250). Il n'est pas prouvé sur Intel.

**Une page qui doit demander l'écran, comme une page d'appel, exige une réponse de l'app à cette demande, éprouvée dans une vraie app.** D'ici là, aucune ne peut le déclarer.

**Une page qui a le micro ne doit pas pouvoir le faire sortir par un service du système.** La dictée du navigateur en est un : elle peut envoyer le son à un serveur, sans passer par la politique de la page. Sur Mac, elle est coupée dans WebKit. Sous Windows, elle est coupée par une option de WebView2, dont l'effet a été mesuré dans l'app le 24 décembre 2026, et par un second verrou : un script posé avant la page, qui retire les deux noms de la dictée à la page et à ses cadres (#1260). Ce script a été vu agir seul, sans l'option, dans une vraie app Windows, le 24 décembre 2026 ([lancement 51558597699](https://github.com/SocialGouv-OpenSource/alpaga/actions/runs/51558597699)).

- **Mac.** Le filtre de la vue ne suffit pas : le système pose sa question sur le micro avant de le consulter, et WebKit ouvre son propre sélecteur d'écran sans jamais le consulter. Avant de charger la page, l'app coupe donc dans WebKit l'écran et la dictée (`webkitSpeechRecognition`), toujours, et tout `navigator.mediaDevices` si la page n'a droit ni au micro ni à la caméra (`coque/vue/webkit.rs`). Cela vaut aussi pour les cadres. Ces réglages sont privés : l'app vérifie qu'ils existent, puis relit leur valeur ; sinon l'onglet ne s'ouvre pas. Seul celui de la dictée peut manquer, avant macOS 12 : l'onglet s'ouvre, avec une ligne au journal, parce que WebKit la refuse tant que l'app ne déclare pas `NSSpeechRecognitionUsageDescription`. Si l'app le déclare un jour, cette exception est à retirer. Preuve, dans une vraie vue et sans rien demander au système : `cargo run --manifest-path src-tauri/Cargo.toml --example captures_onglet`, à lancer à la main, sur un Mac.
- **Windows.** La politique servie avec la page (`Permissions-Policy`) ferme l'écran, toujours, et le micro ou la caméra non déclarés. Pour l'écran, un essai vérifie qu'elle vaut aussi dans les cadres que la page se fabrique (`e2e/coque/ecran.spec.ts`, dans Chromium). WebView2 dit aussi chaque demande à l'app, qui la refuse. Pour l'écran, un WebView2 trop ancien ne le dit pas : la politique reste alors la seule barrière, et le journal le signale. L'option qui coupe la dictée est propre aux onglets : le chat a son propre dossier de WebView2, donc ses propres options. Un script posé avant la page les retire aussi (`coque/dictee.js`). Un essai montre que chacun des deux, seul, retire les deux noms de la dictée dans Chromium, cadres compris (`e2e/coque/dictee.spec.ts`).
- **Limites.** Sous Windows, une version à venir de WebView2 pourrait ignorer l'option qui coupe la dictée (Microsoft prévient que ces options peuvent changer), d'où le second verrou. Sur Mac, une page qui a le micro sans la caméra garde un détour vers la question de la caméra. L'app Mac ne déclare pas la caméra : WebKit la refuse sans poser de question.

**Quand une page écoute.** Seule la voix du PARC s'en sert, derrière la fonction Cargo `voix`, éteinte.

- **Fermer l'écoute ne suffit pas, il faut couper.** Sans coupure, WebKit rend le micro à la page sans reposer la question, même si l'app refuserait désormais. Après une coupure, il la repose, et l'app refuse. Vu dans une vue WebKit seule, avec un micro factice, pas dans l'app ([lancement 51572818049](https://github.com/SocialGouv-OpenSource/alpaga/actions/runs/51572818049)).
- **La coupure se prouve.** Sur Mac, la coque relit l'état du micro toutes les 100 ms pendant 5 s, et recoupe tant qu'il se dit ouvert : une coupure tombée à l'instant de l'accord est perdue. Après 5 s ouvert, la page se ferme. Pas avant : WebKit dit le micro ouvert au moins 3 s depuis le début de la capture, même coupée entre-temps. Sous Windows, couper recharge la page ; si elle n'est pas revenue au bout de 10 s, elle se ferme.
- **Personne devant le poste.** L'app regarde chaque seconde si la session est à l'écran et ouverte (`coque/presence.rs`). Session verrouillée, changement d'utilisateur, veille, fenêtre réduite ou masquée : le micro se coupe, avec une seconde de retard au plus. Dans le doute, il se coupe aussi.
- **Limites.** Sur Mac, la clé qui dit l'écran verrouillé (`CGSSessionScreenIsLocked`) n'est pas documentée par Apple. Absente, elle veut dire « ouvert » : si Apple la renommait, le verrouillage ne couperait plus, et rien ne le dirait. Resteraient les trois minutes sans ordre compris, et les trente minutes au plus. Sous Windows, si les services Bureau à distance ne tournent pas, l'état de la session ne se lit pas et le micro se coupe en une seconde. La coque ne vérifie pas le geste : elle ouvre l'écoute sur le seul message de la page. C'est accepté pour une page écrite par nous et livrée dans l'app.

### Réseau d'une page d'onglet

La politique servie avec la page (`Content-Security-Policy`) ne lui laisse joindre que les serveurs donnés à l'ouverture, et aucun si sa déclaration n'en demande pas. WebRTC n'y est pas soumis : une page sans réseau gardait donc une sortie. Elle n'a plus de quoi ouvrir une telle connexion (`RTCPeerConnection`, #1263).

- **Mac.** Un réglage de WebKit, relu une fois posé, comme pour l'écran : s'il manque ou ne prend pas, l'onglet ne s'ouvre pas (`coque/vue/webkit.rs`). Il vaut aussi pour les cadres. Preuve : `examples/captures_onglet.rs`.
- **Windows.** Un script posé avant la page, qui retire les deux noms à la page et à ses cadres (`coque/webrtc.js`). WebView2 n'a pas de réglage pour cela : c'est la seule barrière. Son effet a été vu dans Chromium (`e2e/coque/webrtc.spec.ts`), pas encore dans WebView2.
- **Limites.** Une page à qui l'on donne un serveur garde WebRTC, qui peut joindre n'importe quelle adresse. Les demandes de noms (DNS) qu'une page peut provoquer n'ont pas été étudiées.

### Clé d'un service lu par un onglet

Un onglet peut montrer les données d'un service. C'est le moteur qui les lit : la page ne reçoit ni la clé, ni l'adresse (`src-tauri/src/coque/source.rs`). La clé est au trousseau du poste, liée au serveur affiché à la saisie, et n'est envoyée qu'à lui.

**Par défaut, la clé est au compte du chat qui l'a saisie.** Se déconnecter l'efface, avec les données gardées. Un autre compte ne la retrouve pas.

**À qui est la clé** se lit à deux endroits : un fichier du dossier d'Alpaga, `trace-….json`, et l'entrée du trousseau, à côté de la clé. Elle ne sert que si les deux la disent à la session du moment. Changer le fichier à la main peut donc l'empêcher de servir, pas la donner à quelqu'un d'autre. Une clé est à la session où elle a été saisie : si celle-ci change avant que la clé soit signée, rien n'est gardé.

Cela ne ferme pas tout :

- **Les dernières données lues sont en clair** dans le même dossier (`source-….json`), et seul le fichier de trace dit à qui les montrer. Qui peut écrire dans ce dossier peut déjà les y lire.
- **Un programme lancé dans la même session de l'ordinateur** n'est pas arrêté : sous Windows, il peut lire l'entrée du trousseau lui-même.

**Un poste peut demander à garder la clé lui-même, sans compte** : `"sans_compte": true` dans la configuration de la source, par exemple `grist.json`. C'est fait pour un écran partagé, où aucun compte n'est ouvert. Avant la saisie, les réglages le disent.

- **Quand elle sert** : seulement s'il est sûr qu'aucun compte n'est ouvert. Au lancement, pendant une connexion par le navigateur, ou après une session perdue, on ne sait pas : rien ne se lit, rien ne s'efface, et une page qui s'ouvre ne montre rien. Une page déjà ouverte garde ce qu'elle montrait jusqu'à sa prochaine lecture. Une connexion par mot de passe, à un autre serveur, ne se voit qu'une fois le compte ouvert : jusque-là, la clé sert encore.
- **Quand elle s'efface** : dès qu'un compte s'ouvre, avec les données gardées. Une page déjà ouverte cesse de les montrer, et une lecture en cours s'arrête. Si l'app est quittée avant la fin, l'effacement reprend au lancement suivant. Si le fichier qui dit à qui est la clé ne se lit pas à ce moment-là, un antivirus le tient par exemple, Alpaga ne montre rien, le relit pendant une minute environ, et le note au journal.
- **Ce qu'on perd** : plus aucune déconnexion ne l'efface. Toute personne qui ouvre cette session de l'ordinateur voit les données, sans se connecter à Alpaga : « Ouvrir … », dans le menu, les montre même sur l'écran de connexion.
- **Ce qui protège encore** : la session de l'ordinateur, le bouton « Supprimer la clé et les données lues », et la clé elle-même. Elle doit être celle d'un compte du service réservé à ce poste, en lecture seule, sur ce seul document.
- **Si le réglage est retiré**, la clé ne sert plus, mais elle reste au trousseau : le bouton l'efface.
- **Limites** : une connexion par le navigateur, annulée ou refusée, laisse un doute sur le compte. La clé ne sert plus jusqu'au lancement suivant d'Alpaga. Et si ce fichier reste illisible plus d'une minute, puis que la session se perd avant un autre lancement, la clé du poste sert de nouveau.
- **Un effacement raté des deux côtés** : si, quand un compte s'ouvre, Alpaga ne peut ni écrire dans son dossier ni joindre le trousseau, rien ne s'efface, et rien ne reprend avant un lancement ou un changement de session. Seul le journal le dit, et la fin de session efface le journal. La clé du poste peut donc servir de nouveau, une fois ce compte parti.

## Secrets (revue du 2026-12-13, #38)

Aucun secret dans l'historique : 33 commits, sur toutes les branches. Le `.gitignore` écarte les clés, les certificats, les profils Apple, les fichiers `.env` et `.dev.vars`, et le dossier `.wrangler/`.

## Chemins sensibles (#820)

Certains fichiers décident de la connexion, de la session, du chiffrement, des données gardées sur l'appareil ou de la mise à jour automatique. Leur liste est dans `outils/chemins-sensibles.txt`, par famille.

- `outils/chemins-sensibles.sh` dit lesquels ont changé depuis la dernière version (le plus grand tag par numéro), ou entre deux versions : `outils/chemins-sensibles.sh v0.4.11 v0.4.12`.
- Sur une PR de version, le workflow « Chemins sensibles » l'écrit en commentaire. C'est un signalement : il n'empêche pas la fusion.
- Pour `matrix.rs` et `lib.rs`, que presque chaque version touche, seules comptent les fonctions sensibles changées (connexion, reprise de session, vérification, bases locales), pas le fichier entier.
- Mesuré sur les versions 0.4.0 à 0.4.12 : 9 versions sur 13 sont signalées.
- Un fichier sensible nouveau s'ajoute à la liste dans la PR qui le crée. Un fichier renommé fait échouer la vérification de la liste, jusqu'à sa mise à jour.

## Revues

- **Faites :**
  - configuration Tauri (#39) ;
  - secrets (#38) ;
  - rendu des messages (#36) ;
  - journaux (#40) ;
  - dépendances (#37) ;
  - CI (#51) ;
  - passerelle push (#41) ;
  - essais du lien de retour de la connexion (#56) ;
  - pièces jointes : réception, visionneuse, enregistrement et envoi (#306) ;
  - actions de la CI à leurs dernières versions (#243).
- **À venir :**
  - la façon de tenir les actions à jour (#186).
