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
| `core:event:default` | Événements envoyés par le moteur (`listen`) |
| `core:window:allow-start-dragging`, `core:window:allow-internal-toggle-maximize` | Déplacement et agrandissement de la fenêtre par la barre de titre du Mac (`data-tauri-drag-region`) |
| `notification:allow-is-permission-granted` (iOS et Android) | Le greffon de notification vérifie l'autorisation au démarrage |

Deux permissions ont été retirées :
- `opener:allow-reveal-item-in-dir`, comprise dans `opener:default` et jamais utilisée ;
- `core:window:allow-set-badge-count` : le moteur pose la pastille lui-même, sans passer par la page.

Depuis #1033, la fenêtre principale n'a plus `core:default` : ses menus, son icône de la barre des menus, le zoom (`set_webview_zoom`) et le thème (`set_theme`) de Tauri visaient aussi une autre fenêtre par son étiquette, car la résolution d'accès ne juge que la fenêtre qui appelle. Le thème passe par la commande de l'app `set_window_theme` et la taille du texte par `window_zoom` (`zoom.rs`, raccourcis Ctrl de Windows et Linux injectés par `lib.rs`, menu Présentation du Mac) : chacune ne règle que la fenêtre qui l'appelle.

**Risque accepté.** `start_dragging` et `internal_toggle_maximize` visent aussi une fenêtre par son étiquette : la fenêtre principale peut déplacer la fenêtre de confirmation, et l'agrandir sous Linux, où tao ignore `maximizable(false)`. Sous X11, la fenêtre déplacée suit le pointeur sans bouton appuyé. Aucune décision n'en sort : confirmer exige la clé, saisie dans la fenêtre, et chaque changement de taille réarme le délai du bouton.

En version de développement, le raccourci des outils de développement de Tauri (`internal_toggle_devtools`) est refusé à la fenêtre principale : sa permission viserait aussi la fenêtre de confirmation.

### Fenêtre de confirmation de l'adresse de la synthèse (#1033)

Une nouvelle adresse du service de synthèse ne sert qu'une fois confirmée dans une fenêtre à part, `digest-confirm` (page `confirmer-adresse.html`, `digest_confirm.rs`). La clé du service se saisit dans cette fenêtre, jamais dans la page principale, qui ne la voit ni ne la transmet : première activation, nouvelle adresse, ou nouvelle clé pour l'adresse confirmée (`digest_request_key`). La page principale ne peut ni confirmer, ni ranger une clé :

- Tauri ne contrôle les commandes de l'app par les capacités que si l'app déclare un manifeste d'ACL, ce qu'Alpaga ne fait pas : toute fenêtre de l'app peut appeler toutes ses commandes. Les commandes d'un greffon, elles, passent toujours par les capacités. La confirmation est donc confiée à un greffon intégré à l'app, `digest-confirm`, déclaré dans `build.rs`, avec deux commandes : `pending` (l'adresse en attente, l'adresse confirmée jusqu'ici et le jeton de cet enregistrement, jamais de clé) et `decide` (le jeton montré, la décision, et la clé saisie si elle confirme). Aucune commande de l'app ne reçoit de clé.
- `capabilities/digest-confirm.json` accorde à la seule fenêtre `digest-confirm`, sur le bureau, `digest-confirm:allow-pending`, `digest-confirm:allow-decide` et `core:window:allow-close`. `default.json` ne les accorde pas à `main`.
- L'essai `seule_la_fenetre_de_confirmation_atteint_les_commandes_du_greffon` construit l'app avec ses vraies capacités (`generate_context!`) et envoie les requêtes comme une page de l'app : depuis `main` ou une autre fenêtre, `pending` et `decide` sont refusées par la résolution d'accès de Tauri ; depuis `digest-confirm`, elles passent. Sans préfixe de greffon, aucune commande de l'app ne décide. La fenêtre principale ne peut pas non plus créer une fenêtre à l'étiquette `digest-confirm`.
- La fenêtre principale ne pilote pas la fenêtre de confirmation : zoom, thème, menus, icône, taille, focus et fermeture visés par l'étiquette lui sont refusés (essai : `la_fenetre_principale_ne_pilote_pas_la_confirmation`). Elle peut encore rouvrir la fenêtre au moment choisi, en redonnant les réglages : les boutons de décision ne répondent qu'une seconde après l'affichage, et ce délai repart quand la fenêtre revient au premier plan, change de taille ou de zoom (essais : `src/confirmer-adresse.test.ts`, `e2e/bureau/confirmer-adresse.spec.ts`).
- Seconde garde : chaque commande du greffon vérifie l'étiquette de la fenêtre qui l'appelle (essai : `une_autre_fenetre_n_obtient_pas_le_moteur`).
- La fenêtre de confirmation ne charge que sa page, à son adresse exacte, sans requête ni fragment : jamais une autre page de l'app, que Tauri servirait sinon pour un chemin inconnu (essai : `la_fenetre_ne_charge_que_sa_page`, sur l'adresse que construit `open`). L'app livrée ne se construit pas sans cette page (`build.rs`), et la page est une entrée du build de Vite (essai : `la_page_est_une_entree_du_build`).
- Sa page lit ce qui attend auprès du moteur et l'affiche comme du texte, jamais comme du HTML ; elle n'écoute aucun événement, et sa capacité ne le lui permet pas. Le serveur qui recevra les messages est en avant, entier, et dans le nom du bouton qui confirme ; l'adresse complète suit, bornée à 256 caractères ; l'adresse confirmée jusqu'ici est en retrait ; quand le serveur est le même, la fenêtre dit quel chemin change. Le focus va au titre, sans faire défiler la page (essai de navigateur, serveur de 145 caractères, fenêtre réduite ou zoomée à 300 %).
- `decide` porte le jeton de l'enregistrement montré : un nouvel enregistrement, même pour la même adresse, change de jeton, et une décision prise sur un affichage périmé est refusée ; la fenêtre montre alors le nouveau (essais : `une_adresse_jamais_confirmee_attend_la_fenetre_et_ne_sert_pas`, `une_nouvelle_cle_se_saisit_dans_la_fenetre`).
- **Risque accepté.** La fenêtre de confirmation peut appeler les commandes de l'app, comme toute fenêtre de l'app. Elle ne charge que son propre script.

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
- **Synthèse (#1018, #1020, #1033).** `digest_state`, `digest_configure`, `digest_request_key`, `digest_disable`, `digest_seen`, `digest_room_include` et `digest_room_dismiss` rangent les réglages et les synthèses dans la base du compte, et la fenêtre de confirmation y range la clé du service, chacun chiffré avec la clé des messages enregistrés : aucun fichier de la base ne les porte en clair, ni l'adresse en attente (test : `la_cle_et_la_consigne_sont_chiffrees_dans_la_base`).
  - La clé du service n'entre que par la fenêtre de confirmation (`decide`), et ne revient jamais à la page, qui sait seulement s'il y en a une (`hasKey`) : ni dans un état rendu, ni dans un événement, quel que soit son nom, ni dans ce que la fenêtre lit (test : `la_cle_ne_revient_jamais_a_la_page`), ni dans un refus ou une erreur de lecture (tests : `une_cle_mal_formee_est_refusee_sans_rien_ranger`, `une_cle_illisible_n_est_pas_citee_dans_l_erreur`). Aucun journal ne la reçoit non plus, même au niveau le plus bavard (test : `la_cle_n_est_ecrite_dans_aucun_journal`).
  - La clé est rangée avec l'adresse pour laquelle elle a été saisie, et ne vaut que pour elle : une autre adresse, un autre port ou un autre chemin attendent la fenêtre, sans clé qui serve, et `hasKey` est faux quand la clé rangée n'est pas celle de l'adresse rangée (tests : `la_cle_ne_suit_pas_une_autre_adresse`, `la_page_ne_voit_une_cle_que_si_elle_sert_l_adresse_rangee`).
  - Une adresse jamais confirmée, première activation comprise, attend sans clé (`alpaga.digest.pending`) et ne sert jamais : `hasKey` reste faux, et la fenêtre de confirmation s'ouvre (voir « Fenêtre de confirmation de l'adresse de la synthèse »). Confirmée avec la clé saisie dans la fenêtre, elle remplace l'adresse confirmée et sa clé ; refusée, elle est oubliée. Revenir à l'adresse confirmée oublie l'adresse en attente. Une nouvelle clé pour l'adresse confirmée passe aussi par la fenêtre ; la clé rangée sert jusqu'à sa décision (tests : `une_adresse_jamais_confirmee_attend_la_fenetre_et_ne_sert_pas`, `une_nouvelle_cle_se_saisit_dans_la_fenetre`).
  - Les réglages sont vérifiés avant d'être rangés : adresse du service en `https`, sans identifiant ni mot de passe, sans requête ni fragment, de 256 caractères au plus une fois encodée, jamais répétée dans un refus ; canaux admis ; longueurs bornées ; ni caractère invisible ni contrôle du sens d'écriture dans le modèle, ni dans la clé que la fenêtre envoie (tests : `chaque_refus_dit_quoi_corriger`, `une_cle_mal_formee_est_refusee_sans_rien_ranger`).
  - Canaux admis (`exclusion` dans `digest.rs`) : la synthèse refuse un salon que le compte n'a pas rejoint, un espace, un message direct (listé dans `m.direct`, ou sous la règle d'accès Tchap `direct`, posée par le serveur, que `m.direct` le liste ou non), un salon ouvert aux externes (`unrestricted`), et un salon dont la règle n'est pas connue, ou dont l'événement de règle ne dit rien que le moteur connaisse (valeur inconnue, règle expurgée, contenu qui n'est pas un objet). Un salon sans événement de règle, comme sur un serveur Matrix sans Tchap, est admis. Les règles lues sur le serveur, `direct` comprise, sont gardées sous `alpaga.access_rules.3` et survivent à une relance (tests : `chaque_refus_dit_quoi_corriger`, `un_message_direct_tchap_absent_de_m_direct_n_est_jamais_lu`, `la_regle_direct_lue_sur_le_serveur_survit_a_une_relance`, `une_regle_inconnue_est_refusee`, `une_regle_d_acces_inconnue_est_refusee`, `la_regle_gardee_decide_sans_copie_locale`, `la_copie_locale_l_emporte_sur_la_regle_gardee`, `un_espace_n_entre_pas_dans_tous`).
  - À l'enregistrement et dans l'état, la règle vient de la copie locale de l'état, sinon des règles gardées : c'est un aperçu, qui peut dater. Au moment de lire un canal, `digest_read_exclusion` relit la règle sur le serveur, et une lecture qui échoue refuse le canal (test : `la_lecture_relit_la_regle_sur_le_serveur`). Les lectures des canaux arrivent avec #1021 : cette garantie ne vaut que si chaque lecture passe par elle.
  - L'état dit, pour chaque salon rejoint hors espaces, si la synthèse peut le lire (`joinedRooms`), et quels canaux des réglages elle ne lit pas, et pourquoi (`excludedRooms`). Un canal rangé qui devient externe ou direct reste dans les réglages, signalé. En « canaux choisis », il est refusé si la page redonne les réglages (test : `un_canal_range_devenu_externe_ou_direct_n_est_plus_lu`) ; en « Tous », les réglages redonnés le gardent, et seule la relecture de la règle au moment de lire l'écarte. Un canal quitté sort des réglages ; rejoint de nouveau, il attend un geste (test : `un_canal_quitte_puis_rejoint_attend_un_geste`). Quand ces listes changent, l'état est annoncé de nouveau (`digest`), y compris quand une règle relue sur le serveur change (tests : `la_page_est_prevenue_quand_les_canaux_changent`, `une_regle_relue_sur_le_serveur_est_annoncee_sans_synchro`).
  - « Tous les canaux » : au passage à ce mode, le moteur range les canaux que la page a montrés, chacun admis, sinon ceux admis à cet instant ; ensuite, les listes sont celles du moteur, et la page peut renvoyer les réglages reçus. Un canal rejoint ensuite n'est pas lu : il est « à confirmer » (`pendingRooms`) jusqu'à `digest_room_include`, qui exige qu'il soit admis, ou `digest_room_dismiss` (tests : `tous_retient_les_canaux_du_moment_et_propose_ceux_rejoints_ensuite`, `tous_retient_les_canaux_montres_par_la_page`, `tous_redonne_garde_les_ecartes`).
  - `digest_disable` retire toutes ces valeurs de la base, même illisibles (tests : `desactiver_efface_tout`, `une_valeur_illisible_arrete_tout_sauf_l_effacement`). Leurs copies chiffrées peuvent rester dans les fichiers de la base, lisibles seulement avec la clé de la session ; elles partent avec la base à la déconnexion.
  - Limite : la page choisit les canaux, et propose l'adresse du service, que l'agent confirme. Voir A5 dans [modele-de-menaces.md](modele-de-menaces.md).
- **Liens épinglés.** Seulement en `https:` ou `http:`. Le titre et l'adresse sont échappés dans le HTML envoyé (test : `pinned_link_title_cannot_inject_html`).
- **Serveur d'identité.** Son adresse est fixe : celui de Tchap. Une adresse e-mail n'y part que sous forme d'empreinte SHA-256, salée par le serveur.
- **Serveur de connexion.** Il est choisi dans la liste des serveurs Tchap de l'écran de connexion (`servers.ts`). Le moteur ne revérifie pas ce choix, ce qui est sans conséquence : la commande est refusée quand une session est déjà ouverte. Le moteur ouvre la page de connexion du serveur dans le navigateur ; l'app ne voit jamais le mot de passe.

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
