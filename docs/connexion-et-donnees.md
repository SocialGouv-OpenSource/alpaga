# Connexion, session et données locales

Comment Alpaga se connecte à Tchap, où il garde la session, ce qu’il écrit sur l’appareil et comment il l’efface. Ce que voient Tchap, la passerelle push, Apple et Google est dans [`donnees-personnelles.md`](donnees-personnelles.md). Le code est surtout dans `src-tauri/src/matrix.rs` et `src-tauri/src/storage.rs`. Voir aussi [`architecture.md`](architecture.md) et [`securite.md`](securite.md).

## Connexion

Avec Tchap, Alpaga utilise la connexion SSO de Matrix (`m.login.sso`) : le mot de passe ne se tape que sur la page du serveur, dans le navigateur, et Alpaga ne le voit jamais. Une option, absente par défaut et activée sur ordinateur par un fichier posé sur le poste (`autre-serveur.json`), ou présente d’office dans la version d’essai « Alpaga Essai », permet de se connecter à un autre serveur Matrix, en HTTPS (sauf sur cet ordinateur), de deux façons : par la page de ce serveur, dans le navigateur, comme avec Tchap (#1856) ; ou par mot de passe. Dans ce dernier cas seulement, le mot de passe est tapé dans l’app et envoyé à ce serveur. Alpaga ne le garde pas et ne l’écrit pas au journal.

La connexion à Tchap :

1. L’agent choisit son serveur dans la liste de l’écran de connexion (`src/lib/servers.ts`, tirée de la configuration publique de tchap.gouv.fr). Le moteur refuse de se connecter si une session est déjà ouverte.
2. Le moteur prépare une base locale neuve : un dossier `stores/<identifiant aléatoire>` et une phrase de passe aléatoire de 256 bits.
3. Il demande au serveur l’adresse de sa page de connexion, avec l’adresse de retour `fr.gouv.social.alpaga://sso?state=<code>`. Le code compte 128 bits, tirés de l’aléa du système.
4. Le navigateur du système ouvre cette page. L’agent s’y connecte comme le serveur le propose ; Alpaga ne voit rien de cette étape.
5. À la fin, le serveur renvoie le navigateur vers `fr.gouv.social.alpaga://sso?state=…&loginToken=…`. Le système rouvre Alpaga par ce lien :
   - sur Mac, iOS et Android, grâce au schéma déclaré dans l’app (greffon `deep-link`) ;
   - sous Windows, grâce à la base de registre (déclaration faite par l’installateur, et refaite à chaque lancement) ; l’instance déjà ouverte reçoit le lien par le greffon d’instance unique ;
   - sous Linux, grâce au fichier `.desktop` qui déclare le schéma (`x-scheme-handler`) : celui du paquet `.deb`, et une déclaration refaite à chaque lancement, qui sert aussi à l’AppImage. L’instance déjà ouverte reçoit le lien par le greffon d’instance unique, par D-Bus.
6. Le moteur n’accepte que ce schéma, l’hôte `sso` et le code de la connexion en cours. Le code ne sert qu’une fois ; tout autre lien est ignoré. Le `loginToken` est alors échangé contre une session (`m.login.token`), sous le nom d’appareil « Alpaga (Mac) », « Alpaga (Windows) », etc., visible dans la liste des appareils de Tchap.
7. La session est rangée (voir plus bas), puis la synchronisation démarre.

Si l’agent annule pendant l’attente du navigateur, ou si la connexion échoue, la base neuve est supprimée.

**Pourquoi un schéma propre à l’app.** Le pare-feu de Tchap refuse les retours vers une adresse locale (`http://127.0.0.1:…`), la méthode habituelle des applications de bureau. L’appli Tchap de bureau revient elle aussi par son propre schéma.

**Limite connue.** Un autre programme du poste qui déclarerait le même schéma pourrait recevoir le lien de retour, donc le `loginToken`. Le code `state` écarte les liens forgés, pas cette interception. C’est la limite commune des schémas propres à une app, que la connexion SSO de Matrix ne protège pas par PKCE. Pendant le développement, une copie d’`Alpaga.app` construite ailleurs peut ainsi capter le lien : la désenregistrer (`lsregister -u`), puis la supprimer.

## Session

La session est un petit document JSON :

- l’adresse du serveur ;
- la session Matrix : identifiant du compte, identifiant de l’appareil, jeton d’accès, et jeton de rafraîchissement s’il y en a un ;
- la phrase de passe de la base locale ;
- le nom du dossier de la base.

| Plateforme | Où elle est rangée |
| --- | --- |
| Mac | Trousseau de session, élément `fr.gouv.social.alpaga` / `session`. Le moteur le lit d’abord sans fenêtre, ce qui suffit quand l’élément appartient à l’app. Sinon (élément créé par une autre version), macOS demande l’accès ; le moteur recrée alors l’élément au nom de l’app, reconnue à sa signature. La déconnexion le supprime sans le lire, donc sans fenêtre. |
| Windows | Gestionnaire d’identification de Windows. |
| Linux | Trousseau du bureau par Secret Service (GNOME Keyring, KWallet), élément `fr.gouv.social.alpaga` / `session`. L’échange avec le service est chiffré. Sans service Secret Service, la connexion échoue : la session n’est jamais écrite en clair. |
| iOS | Trousseau d’iOS. |
| Android | Fichier `session.enc` du dossier privé de l’app, chiffré (AES-256-GCM) par une clé du Keystore Android, qui ne sort pas du téléphone. Il est lisible par l’app seule (droits `0600`), et exclu des sauvegardes et des transferts entre téléphones. Une session enregistrée en clair (`session.json`) par une version précédente est chiffrée à la première ouverture. |

**Au lancement**, le moteur lit la session, rouvre la même base avec la même phrase de passe et reprend la session. Si la reprise échoue, il efface la session et demande une nouvelle connexion (« Votre session a expiré »). Si le trousseau ne peut pas être lu, il n’efface rien et affiche « Impossible de lire le trousseau » : la session reste rangée (`kept` dans l’état `loggedOut`) et reprendra au lancement suivant, une fois l’accès accordé. L’interface garde alors ce qu’elle a pour elle.

**Si le serveur refuse le jeton** (session fermée depuis un autre appareil, pour un appareil perdu par exemple, ou expirée), le moteur ferme la session locale comme une déconnexion, sans appeler le serveur : la base locale et la session du trousseau sont effacées, et l’écran de connexion affiche « Votre session a été fermée ». Le moteur suit ces refus dès la première requête de la session : un refus au lancement ferme aussi la session.

## Déconnexion

Dans l’ordre :

1. arrêt de la synchronisation et des tâches du moteur ;
2. fermeture de la session sur le serveur : l’appareil disparaît de la liste des appareils de Tchap ;
3. suppression du dossier de la base locale ;
4. effacement de la session du trousseau ;
5. remise à zéro de ce que le moteur et l’interface gardent en mémoire (brouillons, épinglés, canaux ouverts…) ;
6. effacement de ce que l’interface gardait du compte dans sa WebView : sections repliées, ancienne liste des messages enregistrés.

Au lancement suivant, les dossiers de bases qui ne correspondent à aucune session sont supprimés eux aussi.

Restent les réglages du poste : thème, dernier serveur choisi, filtre des fils.

## Données sur l’appareil

### Base locale du SDK

Quatre fichiers SQLite, dans `<données de l’app>/stores/<identifiant>/` :

| Fichier | Contenu |
| --- | --- |
| `matrix-sdk-state.sqlite3` | État des salons : noms, membres, réglages, données de compte ; messages enregistrés et brouillons |
| `matrix-sdk-crypto.sqlite3` | Clés de chiffrement de l’appareil et des salons |
| `matrix-sdk-event-cache.sqlite3` | Messages déjà reçus |
| `matrix-sdk-media.sqlite3` | Médias en cache, dont les vignettes d’avatars |

Le dossier de données de l’app est `~/Library/Application Support/fr.gouv.social.alpaga/` sur Mac, `%APPDATA%\fr.gouv.social.alpaga\` sous Windows et `~/.local/share/fr.gouv.social.alpaga/` sous Linux ; sur téléphone, le dossier privé de l’app.

**Chiffrement.** matrix-sdk chiffre ces bases avec la phrase de passe de la session (`StoreCipher`, de `matrix-sdk-store-encryption`) :

- une clé aléatoire chiffre chaque valeur enregistrée (XChaCha20-Poly1305) ; les clés de recherche sont hachées (BLAKE3 avec clé) ;
- cette clé est gardée dans la base, chiffrée par une clé tirée de la phrase de passe (PBKDF2, 200 000 tours) ;
- la phrase de passe, aléatoire, ne quitte pas le trousseau (sur Android, le fichier de session).

Ce n’est pas un chiffrement du fichier entier : la structure des tables, la taille des enregistrements et quelques champs techniques restent lisibles. Les contenus (messages, clés, noms) ne le sont pas sans la phrase de passe.

**Messages enregistrés.** Leur liste est rangée dans `matrix-sdk-state.sqlite3`, à côté des données du SDK (`set_custom_value`). Le SDK ne chiffre pas ces valeurs-là, seulement leur clé : Alpaga les chiffre avec le même outil (`StoreCipher`), une clé aléatoire gardée dans la base et protégée par la phrase de passe de la session (`matrix/saved.rs`). La liste suit donc le compte : un autre compte du poste ne la voit pas, et elle disparaît avec la base à la déconnexion. La démo garde la sienne en mémoire.

**Brouillons.** Le texte en cours d’écriture, un par canal et par fil, est rangé par le SDK dans `matrix-sdk-state.sqlite3` (`Room::save_composer_draft`, `matrix/drafts.rs`), chiffré comme ses propres données, peu après la dernière frappe (#317). Les mentions choisies y sont des liens matrix.to, comme dans un message envoyé. Il survit ainsi à un redémarrage de la page (mort du processus de rendu sous Android, rechargement par iOS) comme à l’arrêt de l’app. Il est effacé à l’envoi, et disparaît avec la base à la déconnexion. La démo garde les siens dans l’onglet du navigateur (`sessionStorage`), et dans l’app en mémoire.

**En mémoire seulement.** « Mes fils » contient le début de messages déchiffrés : la liste n’est jamais écrite sur le disque.

### Interface

L’interface garde quelques réglages dans le stockage local de sa WebView (clés `alpaga.*`). Rien qui vienne des messages :

- réglages du poste, gardés après la déconnexion : thème, dernier serveur choisi, filtre des fils ;
- sections repliées du compte, effacées à la déconnexion ; la démo garde les siennes en mémoire ;
- sur ordinateur, le dernier canal ouvert et son équipe (#1483) : leurs identifiants Matrix seulement, sans nom, pour s’y rouvrir au lancement. Effacés à la déconnexion, et jamais écrits dans le journal.

Les avatars passent par le moteur (`alpaga-media`) avec `Cache-Control: no-store` : la WebView n’en garde aucun sur le disque, leur cache est celui de la base chiffrée du compte.

Jusqu’à la version 0.2.0, elle y gardait aussi les messages enregistrés, en clair (`alpaga.saved`, #101). Au premier lancement suivant, avec une session ouverte, cette liste passe dans la base chiffrée du compte, pour les seuls salons dont il est membre (elle a pu être faite par un autre compte du poste), puis quitte la WebView. Sans session rangée, ou à la déconnexion, elle est effacée ; si le trousseau n’a pas pu être lu, elle attend la reprise de la session.

### Journaux

Les journaux du moteur ne contiennent ni jeton, ni clé, ni texte de message (voir [`architecture.md`](architecture.md#journaux)).

## Chiffrement de bout en bout

À la connexion, le SDK crée les clés de l’appareil, rangées dans la base chiffrée. Pour que les autres appareils de l’agent lui confient les clés des nouveaux messages, la session doit ensuite être **vérifiée**. Alpaga ne crée pas d’identité de signature croisée (`auto_enable_cross_signing: false`) : il s’appuie sur celle que le compte Tchap a déjà.

- **Par comparaison d’emojis**, avec un autre appareil connecté au compte (Tchap mobile ou web).
- **Avec la clé de récupération** : elle débloque les secrets que le serveur garde chiffrés (signature croisée, sauvegarde des clés). La clé tapée passe au moteur, qui ne la garde pas et n’en écrit rien au journal, même dans une erreur.

Tant que la session n’est pas vérifiée et que le compte a une récupération, Alpaga affiche l’écran de récupération ; « Plus tard » le ferme jusqu’au prochain lancement d’Alpaga.

**Sauvegarde des clés.** Alpaga n’active pas de sauvegarde (`auto_enable_backups: false`). Quand un message ne se déchiffre pas, il cherche sa clé dans la sauvegarde existante du compte (`AfterDecryptionFailure`).

## Limites connues

- Lien de retour par un schéma propre à l’app : une autre app du poste pourrait l’intercepter (voir « Connexion »).
- iPhone : session et base locale dans les sauvegardes de l’iPhone (#198).
- Base locale : contenus chiffrés, mais pas le fichier entier.
- Ancienne liste des messages enregistrés (jusqu’à la version 0.2.0) : la clé est effacée, mais le moteur de la WebView peut garder l’ancien texte dans les zones libérées de ses fichiers, jusqu’à ce qu’elles resservent.
- Bannières déjà affichées : elles restent dans le centre de notifications du système après la déconnexion.
