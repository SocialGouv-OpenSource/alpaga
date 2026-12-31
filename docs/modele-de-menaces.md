# Modèle de menaces

Cette page dit ce qu’Alpaga protège, contre qui, et ce qui l’assure. Chaque défense a été vérifiée dans le code de main, le 14 décembre 2026 (version 0.2.0). Chacune renvoie au fichier où la relire. Ce qui touche l’exécution de la synthèse (#1021) a été relu dans le code le 23 décembre 2026.

- Les constats détaillés des revues de sécurité sont dans [securite.md](securite.md).
- Les données traitées, et leurs limites, sont dans [donnees-personnelles.md](donnees-personnelles.md).

**Périmètre.** La page couvre l’app de bureau (Mac, Windows, Linux) et l’app mobile (iPhone, Android). La passerelle des notifications push (#54) n’est pas encore dans main. Sa revue de sécurité est dans #41.

## Ce qu’Alpaga protège

- **La session de l’agent.** Ses jetons donnent accès au serveur Tchap : qui les détient lit et écrit au nom de l’agent.
- **Les clés du chiffrement de bout en bout**, et les messages déchiffrés gardés dans la base locale du SDK.
- **Les actions faites au nom de l’agent** : envoyer un message, inviter, changer un rôle, quitter un salon. L’interface les demande au moteur par des commandes.
- **Le poste de l’agent.** Alpaga ne doit pas devenir une porte d’entrée vers le reste de l’appareil.
- **Ce que la synthèse fait sortir** (ordinateur, #1021) : les messages envoyés au service de modèles que l’agent a choisi, et la clé de ce service.

## Contre qui

| | Attaquant | Ce qu’il contrôle |
| --- | --- | --- |
| A | Un correspondant malveillant, ou un compte volé | Ses messages, ses fichiers, les noms de ses salons et son profil |
| B | Le réseau entre l’appareil et Tchap (Wi-Fi public, proxy) | Le trafic : il peut le lire et le modifier |
| C | Une page web, ou une autre app de l’appareil | L’ouverture de liens `fr.gouv.social.alpaga://` |
| D | Quelqu’un qui a l’appareil en main, ou ses sauvegardes | Un poste perdu, volé ou partagé |
| E | Un tiers dans la chaîne de fabrication | Les dépendances, la CI, les installateurs |

Deux cas sortent de ce modèle :
- **Un appareil déjà compromis**, par un logiciel malveillant qui a les droits de l’agent. Il peut lire tout ce que l’agent lit.
- **Le serveur Tchap.** Il voit les métadonnées : qui écrit à qui, et quand. Il ne voit pas le contenu des salons chiffrés. Alpaga n’y change rien.

## Frontières de confiance

1. **Entre l’interface et le moteur.** L’interface est une page React dans la WebView. Elle n’a accès ni au réseau ni aux fichiers. Elle passe par les commandes du moteur (Rust), avec des permissions Tauri limitées (#39).
2. **Entre le moteur et le serveur Tchap.** Le moteur ne parle qu’en HTTPS, par rustls. Les certificats sont vérifiés par le magasin du système (`rustls-platform-verifier`).
3. **Entre l’app et le système.** Ce sont le trousseau, le dossier de données, les notifications et le lien de retour de la connexion.
   Sur iPhone, l’extension de notification de l’app partage la session et la base locale (#124).
4. **Entre l’app et le navigateur du système.** La page de connexion et les liens s’ouvrent dans le navigateur, jamais dans l’app.
5. **Entre le moteur et iterion** (ordinateur). iterion est un programme à part, téléchargé puis lancé par le moteur. Un bac du système le confine, propre à chaque système (E5). Le moteur choisit seulement ce qu’il lui passe. Pour une synthèse (#1021), il lui passe l’adresse et la clé du service de modèles, dans son environnement, et les messages du lot, dans un dossier de travail.
6. **Entre l’appareil et le service de modèles de la synthèse** (ordinateur, #1021). L’agent choisit ce service et lui confie des messages. Ce que le service rend est du contenu reçu : le moteur le revalide avant de le ranger.

## Menaces et défenses

### A. Un correspondant malveillant

**A1. Un message piégé exécute du code dans l’interface.** Le message peut contenir du HTML, du Markdown ou un lien. Ce code pourrait appeler toutes les commandes du moteur.
- **Défense.**
  - Aucun HTML reçu n’entre dans la page : il est converti en éléments React d’une liste blanche.
  - Un seul HTML est injecté : l’aperçu de la signature mail. L’app le construit elle-même, avec l’adresse échappée.
  - La CSP n’autorise que les scripts de l’app.
- **À relire.** `src/lib/markdown.tsx` et ses tests (#36), `src/lib/signature.ts`, `src-tauri/tauri.conf.json`.
- **Limite.** Parmi ces commandes, celles de la synthèse (#1020, #1021) : voir A5.

**A2. Un message conçu pour figer l’app**, par un rendu très long.
- **Défense.** Le texte rendu est limité à 10 000 caractères et à 16 niveaux d’imbrication. Les essais mesurent comment le temps de rendu croît avec la longueur.
- **À relire.** `MAX_MARKDOWN` et `MAX_DEPTH` dans `src/lib/markdown.tsx`, les essais de temps de `src/lib/markdown.test.ts` (#212).

**A3. Un lien trompeur, ou un lien d’un autre type** (`file:`, `javascript:`…).
- **Défense.** Seuls les liens `https:`, `http:` et `mailto:` s’ouvrent, dans le navigateur ou la messagerie du système. L’adresse réelle se voit avant d’ouvrir un lien (#245) :
  - sur le bureau, au survol du lien, et dans une bulle en bas de la fenêtre quand il prend le focus au clavier ;
  - sur le téléphone, une feuille montre le site où mène le lien, puis son adresse complète, quand le texte du lien ne montre pas ce site. Un appui long sur un lien montre cette feuille sans l’ouvrir.
  - Un site écrit hors de l’alphabet latin s’affiche sous sa forme technique (`xn--…`), et une adresse qui cache le site derrière un identifiant (`https://impots.gouv.fr@…`) passe toujours par la feuille.
- **À relire.** `src/lib/links.ts` (`textShowsDestination`), l’attribut `title` des liens dans `src/lib/markdown.tsx`, `src/mobile/LinkSheet.tsx` et `src/components/LinkStatus.tsx`.

**A4. Une image piégée**, par exemple un SVG qui contient un script, ou un autre fichier qui se fait passer pour une image.
- **Défense.** Les images reçues, aujourd’hui les avatars, passent par le protocole `alpaga-media:` du moteur. Leur type est lu dans leurs premiers octets, pas dans ce que déclare l’expéditeur, et le SVG est refusé.
- **À relire.** La section « Protocole `alpaga-media:` » de [securite.md](securite.md) (#39).

**A5. Du code dans la page enverrait des données vers un site tiers.**
- **Défense.** La CSP limite les connexions de la page au moteur (`connect-src ipc:`). Elle interdit les formulaires et les objets. Les images ne peuvent venir que de l’app, du moteur et du logo de Tchap.
- **Limite : la synthèse (#1018, #1020, #1021, #1033).** La CSP ne couvre pas ce que le moteur envoie lui-même. Du code injecté dans la page peut ranger, par `digest_configure`, sa propre adresse de service, mais aucune clé : la clé se saisit dans une fenêtre à part, où l’agent confirme aussi l’adresse. Aucune commande de l’app ne reçoit de clé : ni les réglages, ni l’aperçu, ni la liste des modèles. Seule cette fenêtre a le droit d’appeler les commandes de confirmation, et la page ne peut ni la remplacer, ni la déformer par les commandes de Tauri qui visent une fenêtre (zoom, thème, menus, taille) ; une adresse ou une clé que la fenêtre n’a pas confirmée ne sert jamais (voir « Fenêtre de confirmation de l’adresse de la synthèse » dans [securite.md](securite.md)). Ce qui reste :
  - l’agent confirme une adresse qu’il n’a pas saisie, sans la lire, et y saisit sa clé : la fenêtre le met en garde, montre le serveur entier en avant et dans le bouton, dit ce qui change quand le serveur est le même, et ne répond qu’après un temps de lecture ;
  - la page choisit le moment où la fenêtre se rouvre : le temps de lecture repart à chaque retour au premier plan ;
  - le code injecté choisit les canaux envoyés à l’adresse confirmée, dans les limites du moteur : jamais un message direct (de `m.direct` ou sous la règle `direct`), jamais un salon ouvert aux externes, jamais un espace, jamais un salon dont la règle d’accès n’est pas connue. Avant chaque lecture, la règle d’accès se relit sur le serveur, et un échec de cette relecture écarte le canal ;
  - il peut demander un aperçu, par `digest_preview`, avec ses propres canaux : si iterion est installé, les messages des dernières 24 heures de ces canaux partent aussitôt vers l’adresse confirmée, avec la clé rangée, sans rien changer aux réglages rangés, que la synthèse soit activée ou non ;
  - il peut faire demander par le moteur, par `digest_models`, les pages `/v1/models` et `/v1/model/info` de l’adresse confirmée, et en lire le code HTTP ou mille identifiants au plus, de 200 caractères au plus, chacun avec un vrai ou un faux. Des réglages rangés sans modèle font partir la même demande quand l’agent confirme la clé (#1670), vers l’adresse qu’il vient de confirmer. Une adresse du réseau du poste n’est pas refusée par la fenêtre.

  Ce que le moteur garantit aussi : la clé saisie par l’agent ne part jamais vers une autre adresse que la sienne, ne passe jamais par la page, et n’y revient jamais ; l’adresse est en `https`, sans identifiant, requête ni fragment ; aucun identifiant Matrix ne part avec les messages.
- **À relire.** `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json` ; pour la synthèse, `digest_configure`, `digest_request_key`, `digest_decide`, `decided`, `key_serves`, `exclusion`, `digest_read_exclusion`, `checked` et `checked_url` dans `src-tauri/src/matrix/digest.rs`, `src-tauri/src/digest_confirm.rs`, `src-tauri/capabilities/digest-confirm.json`, `src/confirmer-adresse.ts`, `digest_preview`, `digest_models`, `digest_first_model`, `digest_judge` et `digest_service` dans `src-tauri/src/matrix/digest/run.rs`, `collect` dans `src-tauri/src/matrix/digest/collect.rs`, `service` dans `src-tauri/src/matrix/digest/secret.rs`, `Service::root`, `models` et `described` dans `src-tauri/src/iterion/desktop/workflow.rs`.

**A6. Un message piégé détourne la synthèse** (ordinateur, #1021). Dans un canal que la synthèse lit, un correspondant écrit un texte fait pour être pris par le modèle comme une consigne : annoncer une fausse urgence, glisser un lien, taire un sujet.
- **Défense.**
  - Le prompt donne les messages, la consigne et les titres comme des données, entre des marqueurs qui portent un nombre tiré par le moteur à chaque exécution : un message ne peut pas le connaître pour refermer un marqueur.
  - Le workflow ne donne aucun outil au modèle : il ne peut qu’écrire sa réponse.
  - Le moteur revalide cette réponse. Un point ne peut citer que des messages du lot, et ses sources sont refaites d’après ces messages, pas d’après le modèle. Une adresse web ou un lien de messagerie (`mailto:`) que le lot ne contient pas est retiré. Les caractères invisibles et les contrôles du sens d’écriture sont retirés. Les longueurs sont bornées, comme le nombre de sources d’un point.
  - Aucun texte d’erreur du service ni d’iterion n’est rendu à la page, annoncé ni journalisé : seulement des phrases fixes du moteur.
- **Limites.**
  - Le moteur ne juge pas le sens. Un point faux ou alarmant passe, s’il cite un vrai message du lot.
  - Une adresse écrite sans `http://`, `https://`, `www.` ni `mailto:` n’est pas retirée : un nom de domaine seul, une adresse e-mail seule.
  - iterion ajoute son propre texte autour du prompt, et aucun moyen de l’ôter n’a été trouvé (relevé sur la version épinglée pendant #1021).
  - Aucun essai ne mesure la tenue de ce prompt devant un vrai modèle : les essais parlent à un faux service, qui rend une réponse écrite d’avance.
- **À relire.** `src-tauri/src/matrix/digest/digest.bot`, `src-tauri/src/matrix/digest/recipe.rs`, `validated` dans `src-tauri/src/matrix/digest/output.rs` et ses essais (`output_tests.rs`). Le détail est dans « Synthèse, exécution » de [securite.md](securite.md).

### B. Le réseau

**B1. Le trafic est intercepté ou modifié.**
- **Défense.**
  - Le TLS est fait par rustls, et les certificats sont vérifiés par le système. Ni OpenSSL ni native-tls ne sont compilés.
  - L’adresse du serveur vient de la liste des serveurs Tchap.
- **À relire.** `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src/lib/servers.ts`.

### C. Une page web ou une autre app

**C1. Un faux lien de retour de connexion.** Le but serait de connecter Alpaga au compte d’un autre (connexion imposée), ou d’y faire passer un code de connexion.
- **Défense.**
  - Le lien n’est accepté que pour l’hôte `sso`.
  - Il doit porter le code aléatoire de la connexion en cours. Ce code fait 128 bits et ne sert qu’une fois.
  - Tout autre lien est ignoré.
- **À relire.** `check` dans `src-tauri/src/matrix/sso.rs`, avec ses essais (#56), puis `open_url` dans `src-tauri/src/matrix.rs`, qui l'applique.

### D. L’appareil

**D1. Vol des jetons ou de la base locale.**
- **Défense.**
  - La session (jetons et phrase de passe de la base) est gardée par le système :
    - dans le trousseau, sur Mac ;
    - dans le trousseau, sur iPhone. L’élément est partagé avec l’extension de notification de l’app. Il n’est lisible qu’après le premier déverrouillage du téléphone, et sur ce téléphone seulement (`AfterFirstUnlockThisDeviceOnly`) ;
    - dans le gestionnaire d’identification, sur Windows ;
    - dans le trousseau du bureau, par Secret Service, sous Linux ;
    - dans un fichier chiffré par une clé du Keystore, sur Android.
  - La base locale du SDK est chiffrée avec une phrase de passe aléatoire de 256 bits, qui n’est gardée nulle part ailleurs.
- **À relire.** `src-tauri/src/storage.rs`, et `build_client` dans `src-tauri/src/matrix.rs`.

**D2. Une session reste ouverte sur un appareil perdu.**
- **Défense.** Depuis un autre appareil, l’agent déconnecte celui qu’il a perdu. Le serveur refuse alors son jeton. Alpaga ferme la session, efface la base locale et la session gardée par le système.
- **À relire.** `session_watch_task` et `teardown` dans `src-tauri/src/matrix.rs`.

**D3. Ce qui reste après la déconnexion, et les sauvegardes.**
- **Défense.**
  - À la déconnexion, la base locale et la session gardée par le système sont effacées.
  - Sur iPhone, la base locale est exclue des sauvegardes, iCloud comme sur ordinateur (#217). La session reste réservée à cet iPhone (D1).
  - Sur Android, rien de l’app n’entre dans les sauvegardes, ni dans les transferts vers un autre téléphone.
- **Ce qui reste.** La section « Limites connues » de [donnees-personnelles.md](donnees-personnelles.md) le décrit (#101, #148).
- **À relire.**
  - iPhone : `src-tauri/src/backup.rs`.
  - Android : `allowBackup` dans `AndroidManifest.xml`, puis `res/xml/data_extraction_rules.xml` et `res/xml/backup_rules.xml`, sous `src-tauri/gen/android/app/src/main/`.

**D4. Des secrets dans les journaux.**
- **Défense.** Les journaux ne contiennent ni jeton, ni clé, ni texte de message (#40). La synthèse n’y écrit ni la clé du service, ni un texte du service ou d’iterion, ni la sortie du modèle (#1021).
- **À relire.** La ligne « Journaux » du tableau de [donnees-personnelles.md](donnees-personnelles.md) ; pour la synthèse, « Synthèse, exécution » de [securite.md](securite.md).

**D5. Un message lisible sur l’écran verrouillé.**
- **Défense.** Le réglage « Montrer le texte des messages », dans la fenêtre Notifications, retire le texte des notifications.

**D6. Des messages en clair sur le disque, pendant une synthèse** (ordinateur, #1021). iterion écrit en clair ce qu’il reçoit, et le moteur lui donne les messages du lot dans un fichier.
- **Défense.**
  - Chaque lancement a son dossier de travail, dans le dossier de la base du compte, réservé à la session de l’agent sur Mac et Linux (0700).
  - Le moteur l’efface après chaque lancement, quelle que soit son issue. Il efface aussi ce qu’un plantage a laissé, à l’ouverture de session suivante et par « Désactiver et effacer ».
  - La déconnexion arrête iterion avant d’effacer la base, qui contient ce dossier. Les nouveaux réglages, « Désactiver et effacer », la sortie de l’app et un délai de 180 secondes l’arrêtent aussi.
  - La clé du service n’est écrite dans aucun fichier : iterion ne la reçoit que par son environnement.
- **Limites.**
  - Le temps d’un lancement, les messages du lot sont lisibles par tout programme lancé par l’agent.
  - Si l’app plante, si iterion ne rend pas la main à l’arrêt (5 secondes de patience, 2 à la sortie de l’app), ou si l’effacement ne finit pas en 30 secondes, ce dossier, ou ce qu’il en reste, peut rester jusqu’à l’ouverture de session suivante, « Désactiver et effacer » ou la déconnexion.
  - Si l’app plante ou est tuée pendant un lancement, rien n’arrête iterion : il peut survivre jusqu’à son propre délai (`--timeout 150s`), la clé du service dans son environnement, et encore écrire dans son dossier de travail.
  - Sous Windows, ce dossier garde les droits de celui de la base, plus ceux du conteneur et de la session, et l’arrêt emporte tout ce qu’iterion a lancé.
  - Que le vrai iterion n’écrive la clé dans aucun fichier n’est gardé que par un essai lancé à la main (`vrai_iterion_n_ecrit_la_cle_dans_aucun_fichier`).
- **À relire.** `Workdir`, `sweep`, `execute` et `blocking` dans `src-tauri/src/iterion/desktop/workflow.rs` ; `src-tauri/src/iterion/desktop/leftovers.rs` ; `Slot::halt`, `digest_opened` et `digest_halted` dans `src-tauri/src/matrix/digest/run.rs` ; `teardown` dans `src-tauri/src/matrix.rs`.

### E. La chaîne de fabrication

**E1. Une dépendance vulnérable ou piégée.**
- **Défense.**
  - Les versions sont figées dans `package-lock.json` et `Cargo.lock`.
  - `npm audit` et `cargo audit` tournent chaque lundi.
  - La revue des dépendances est faite (#37).
- **À relire.** `.github/workflows/checks.yml`.

**E2. La CI est détournée pour modifier un installateur.**
- **Défense.**
  - Les actions sont épinglées par leur empreinte (SHA).
  - Le jeton des workflows ne peut que lire le dépôt.
  - La revue de la CI est faite (#51), et les actions sont à leurs dernières versions (#243). La façon de les tenir à jour reste à décider (#186).
- **À relire.** `.github/workflows/`.

**E3. Un installateur contrefait.**
- **Défense.** Les installateurs se téléchargent depuis les versions publiées du site d’Alpaga.
- **Limite.** Comme le disent les notes de version, les installateurs ne sont pas encore signés par un certificat reconnu :
  - sur Mac, la signature est ad hoc, sans notarisation ;
  - sur Windows, l’installateur n’est pas signé.

  Rien ne prouve donc l’origine d’un installateur trouvé ailleurs. La signature Developer ID et la notarisation viendront avec le compte Apple Developer de la DNUM.
- **À relire.** `.github/workflows/build.yml`.

**E4. Un secret du projet publié dans le dépôt.**
- **Défense.**
  - Aucun secret n’est présent dans l’historique (#38).
  - Le dépôt est public. L’analyse des secrets de GitHub est activée, ainsi que le blocage des envois qui en contiennent.

**E5. Le moteur d’IA téléchargé est remplacé ou piégé (#1019).** Alpaga ne livre pas iterion, le programme qui exécute ses workflows d’IA : il le télécharge depuis les versions publiées d’iterion sur GitHub, quand l’agent active une fonction qui s’en sert, puis le lance.
- **Défense.**
  - La version est épinglée dans le code : pour chaque système, la taille et l’empreinte SHA-384 du binaire. Un fichier qui n’a pas cette taille et cette empreinte n’est ni gardé ni lancé ; ni le réseau, ni un mandataire, ni GitHub n’y changent rien.
  - L’empreinte est relevée par `outils/epingler-iterion.sh`, après vérification de la signature du binaire : cosign, par le workflow de publication d’iterion, lancé sur le tag de la version.
  - Le téléchargement ne suit que des adresses de GitHub, en HTTPS.
  - Le moteur ne passe à iterion qu’un environnement réduit à quelques variables du système (ni `PATH`, ni rien de la session), et le lance dans un dossier où un `.env` vide l’empêche de charger ceux du poste : sans lui, iterion lit le `.env` le plus proche en remontant jusqu’au dossier personnel. Un délai l’arrête, avec ceux de ses descendants restés dans son groupe de processus sur Mac et Linux, avec tous sous Windows : 20 secondes quand il dit sa version, 180 pour une synthèse. Quand il finit de lui-même, ces descendants s’arrêtent aussi.
  - Pour une synthèse (#1021), le moteur ajoute à cet environnement l’adresse et la clé du service de modèles, et des dossiers à lui pour `HOME` et les fichiers temporaires. Il le lance dans un dossier de travail qu’il crée, puis efface. Ni l’adresse ni la clé ne passent par un argument ou par un fichier.
  - Avant chaque synthèse, le binaire installé est relu en entier : sa taille et son empreinte sont comparées à l’épinglage.
  - Sous Linux, iterion tourne dans un bac du système, posé avant son premier pas (#1316) : Landlock, et un filtre d’appels système. Il ne lit que lui-même, les certificats et la résolution des noms ; il n’écrit que dans son dossier de travail ; il ne lance aucun autre programme ; il ne joint en TCP que le port du service et celui des serveurs de noms. Le filtre est une liste de ce qu’il peut demander au noyau, et refuse le reste : ni le trousseau, qui garde la session, ni le bus de session ne lui répondent, et il n’atteint pas la mémoire des autres programmes de l’agent. Il ne peut leur envoyer qu’un signal, SIGURG, et seulement avant Linux 6.12 : un programme l’ignore d’ordinaire. Il ne change les droits d’aucun fichier : à l’appel dont il a besoin pour les siens, le bac répond « fait », sans rien faire. Ce qu’il lancerait aurait les mêmes bornes. Un système qui ne sait pas poser ce bac ne télécharge pas iterion et ne le lance pas.
  - Sur Mac, iterion tourne dans un bac du système, posé avant son premier pas (#1315) : Seatbelt, par `sandbox-exec`. Tout est refusé, sauf ce que le profil nomme : ses propres fichiers et ceux que macOS donne à tout programme, son dossier de travail, le port du service, la résolution des noms, et l’avis du système sur un certificat. Ni le trousseau, ni les réglages, ni les autres services du système ne lui répondent, et il ne lance aucun programme : rien ne lui survit. Des programmes de l’agent, il ne voit que les numéros : ni leurs noms, ni leurs arguments, ni leurs variables d’environnement. Les appels connus qui donneraient le nom d’un fichier ou d’un dossier à partir de son numéro lui sont refusés. Sans `sandbox-exec`, ou si macOS refuse le profil, iterion n’est pas lancé.
  - Sous Windows, iterion tourne dans un AppContainer (#1310), qu’un compte sans droit d’administrateur sait créer. Windows lui refuse les fichiers de l’agent, les données d’Alpaga, le gestionnaire d’identifiants et les programmes qui tournent sur le poste : ni les arrêter, ni les joindre, même par `127.0.0.1`. Le compte de l’agent ne lui ouvre rien non plus : ni son registre, où sont ses variables d’environnement, ni ses partages réseau. Tout appel graphique lui est refusé : ni écran, ni fenêtres, ni presse-papiers. Il n’écrit que dans son dossier de travail et dans celui de son conteneur, neuf à chaque lancement, puis effacé. Il peut lancer un programme de Windows, qui reste dans le même conteneur et s’arrête avec lui, même si Alpaga plante. iterion voit son dossier par une lettre de lecteur, le temps du lancement : il en résout le chemin depuis la racine du disque, que le conteneur lui ferme. Un conteneur impossible à créer ne lance rien.
- **Limites.**
  - Sous Windows, le conteneur ne borne ni l’adresse ni le port : un iterion piégé enverrait à n’importe quel hôte d’internet, et d’ordinaire du réseau interne, les messages du lot et la clé du service. Windows ne sépare le réseau interne que sur un poste d’entreprise réglé pour cela. Le conteneur peut aussi lire `C:\Windows`, `C:\Program Files` et les réglages du poste dans le registre. Il lit et écrit sur un disque sans droits d’accès (FAT, exFAT) : une clé USB branchée pendant un lancement, le plus souvent. Les services de Windows qu’un conteneur peut joindre n’ont pas été recensés. Pendant un lancement, les messages du lot s’ouvrent à tout programme de la session de l’agent, même à un programme bridé, comme le processus graphique d’un navigateur. Un iterion piégé peut fermer un dossier qu’il crée : Alpaga le rouvre pour l’effacer, sauf s’il l’a fermé aussi à son propriétaire. Ce dossier reste alors, avec la base du compte, chiffrée, et chaque effacement le dit en erreur. Une lettre de lecteur restée d’un plantage montre le dossier de travail aux programmes de l’agent, jusqu’au lancement suivant du même compte ou à la fermeture de session. Le dossier d’iterion, public, garde un droit de lecture pour tout compte et tout conteneur.
  - Sous Linux et sur Mac, le bac borne les ports, pas l’adresse : un iterion piégé enverrait encore à n’importe quel hôte, réseau interne compris, sur ces ports (sous Linux, aussi par UDP), les messages du lot et la clé du service qu’il a reçus. Sur Mac, il pourrait aussi les faire sortir dans les noms qu’il demande au système de résoudre. D’un chemin qu’il connaît, il saurait s’il existe ; sous Linux, aussi sa taille, ses dates et où mène un lien. Sur Mac, il peut aussi apprendre le nom des disques et des partages réseau montés. Et sur un macOS trop ancien pour que le bac refuse cette demande, celui de dossiers et de fichiers marqués exécutables, en essayant leurs numéros un par un. Jamais un contenu.
  - La liste des appels permis, sous Linux, et le profil, sur Mac, viennent d’une version d’iterion : une nouvelle peut en demander plus, et échouer. Seuls les essais `vrai_iterion_*`, lancés à la main à chaque épinglage, le voient.
  - Le bac du Mac n’a été essayé que sous macOS 15, 26 et 27. D’après le code public d’Apple, iterion n’y démarrerait pas sous macOS 14.0 et 14.1 ; macOS 14.2 le corrige. Sur une version où iterion ne démarre pas, la synthèse échoue et le dit : il n’est jamais lancé sans bac.
  - Une version d’iterion piégée à la source, puis signée par sa propre chaîne de publication, passerait la vérification de signature : chaque montée de version se relit.
  - Pendant une synthèse, iterion n’a rien à aller chercher : le moteur lui donne la clé du service et les messages du lot.
  - La page peut demander ce téléchargement (commande `iterion_install`) : un script injecté (A1) ferait télécharger et lancer ce binaire épinglé, et lui seul, pour lui faire dire sa version. Par `digest_preview`, il le ferait aussi tourner sur le workflow de la synthèse. Ce workflow est celui du moteur : la page ne choisit que les réglages (A5).
  - Un fichier que l’app aurait ouvert sans l’option qui le ferme au lancement d’un autre programme resterait ouvert pour iterion, bac ou non. Le code Rust ouvre tous les siens avec cette option ; une bibliothèque du système pourrait ne pas le faire.
  - Mac, Windows et téléphone : à l’écriture de #1021, le lancement d’un workflow n’y a été ni compilé ni lancé. Les essais du bac existent maintenant sur les trois systèmes, mais la CI ne lance les essais du moteur que sous Linux : ailleurs, ils se lancent à la main.
  - Ce que le vrai iterion fait de la clé, des messages et d’un `.env` du poste pendant une synthèse n’est gardé que par les essais `vrai_iterion_*`, lancés à la main après chaque épinglage. La CI ne les lance pas.
- **À relire.** `src-tauri/src/iterion.rs` et ses essais, `src-tauri/src/iterion/pin.rs`, `outils/epingler-iterion.sh` ; pour le bac de Linux, `src-tauri/src/iterion/desktop/confine.rs`, `src-tauri/src/iterion/desktop/confine/syscalls.rs` et leurs essais (`confine_tests.rs`) ; pour celui du Mac, `src-tauri/src/iterion/desktop/seatbelt.rs`, ses deux profils (`seatbelt.sb`, `seatbelt-workflow.sb`) et ses essais (`seatbelt_tests.rs`) ; pour celui de Windows, `src-tauri/src/iterion/desktop/appcontainer.rs` et ses essais (`appcontainer_tests.rs`) ; pour une synthèse, `src-tauri/src/iterion/desktop/workflow.rs` et ses essais (`workflow_tests.rs`), et `src-tauri/src/matrix/digest/vrai_iterion_tests.rs`.

## Ce qui n’est pas encore couvert

- **La passerelle push**, qui n’est pas encore dans main. Sa revue est dans #41, et la limite de débit dans #169.
- **Les faiblesses pas encore corrigées.** Elles ne sont pas décrites ici. Chacune est suivie en privé, puis ajoutée à cette page une fois corrigée. Pour en signaler une : [SECURITY.md](../SECURITY.md).

## Tenir cette page à jour

Relisez cette page à chacun de ces changements :
- une nouvelle commande du moteur ;
- la CSP ;
- le stockage ;
- une dépendance ;
- un workflow.

Une défense qui change doit garder son renvoi « À relire » exact.
