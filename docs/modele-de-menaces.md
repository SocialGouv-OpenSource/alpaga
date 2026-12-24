# Modèle de menaces

Cette page dit ce qu’Alpaga protège, contre qui, et ce qui l’assure. Chaque défense a été vérifiée dans le code de main, le 14 décembre 2026 (version 0.2.0). Chacune renvoie au fichier où la relire.

- Les constats détaillés des revues de sécurité sont dans [securite.md](securite.md).
- Les données traitées, et leurs limites, sont dans [donnees-personnelles.md](donnees-personnelles.md).

**Périmètre.** La page couvre l’app de bureau (Mac, Windows, Linux) et l’app mobile (iPhone, Android). La passerelle des notifications push (#54) n’est pas encore dans main. Sa revue de sécurité est dans #41.

## Ce qu’Alpaga protège

- **La session de l’agent.** Ses jetons donnent accès au serveur Tchap : qui les détient lit et écrit au nom de l’agent.
- **Les clés du chiffrement de bout en bout**, et les messages déchiffrés gardés dans la base locale du SDK.
- **Les actions faites au nom de l’agent** : envoyer un message, inviter, changer un rôle, quitter un salon. L’interface les demande au moteur par des commandes.
- **Le poste de l’agent.** Alpaga ne doit pas devenir une porte d’entrée vers le reste de l’appareil.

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
5. **Entre le moteur et iterion** (ordinateur). iterion est un programme à part, téléchargé puis lancé par le moteur, avec les droits de l’agent : rien ne le confine. Le moteur choisit seulement ce qu’il lui passe.

## Menaces et défenses

### A. Un correspondant malveillant

**A1. Un message piégé exécute du code dans l’interface.** Le message peut contenir du HTML, du Markdown ou un lien. Ce code pourrait appeler toutes les commandes du moteur.
- **Défense.**
  - Aucun HTML reçu n’entre dans la page : il est converti en éléments React d’une liste blanche.
  - Un seul HTML est injecté : l’aperçu de la signature mail. L’app le construit elle-même, avec l’adresse échappée.
  - La CSP n’autorise que les scripts de l’app.
- **À relire.** `src/lib/markdown.tsx` et ses tests (#36), `src/lib/signature.ts`, `src-tauri/tauri.conf.json`.
- **Limite.** Parmi ces commandes, celles de la synthèse (#1020) : voir A5.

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
- **Limite : la synthèse (#1018, #1020, #1033).** La CSP ne couvre pas ce que le moteur envoie lui-même. Du code injecté dans la page peut ranger, par `digest_configure`, sa propre adresse de service, mais aucune clé : la clé se saisit dans une fenêtre à part, où l’agent confirme aussi l’adresse. Seule cette fenêtre a le droit d’appeler les commandes de confirmation, et la page ne peut ni la remplacer, ni la déformer par les commandes de Tauri qui visent une fenêtre (zoom, thème, menus, taille) ; une adresse ou une clé que la fenêtre n’a pas confirmée ne sert jamais (voir « Fenêtre de confirmation de l’adresse de la synthèse » dans [securite.md](securite.md)). Ce qui reste :
  - l’agent confirme une adresse qu’il n’a pas saisie, sans la lire, et y saisit sa clé : la fenêtre le met en garde, montre le serveur entier en avant et dans le bouton, dit ce qui change quand le serveur est le même, et ne répond qu’après un temps de lecture ;
  - la page choisit le moment où la fenêtre se rouvre : le temps de lecture repart à chaque retour au premier plan ;
  - le code injecté choisit les canaux envoyés à l’adresse confirmée, dans les limites du moteur : jamais un message direct (de `m.direct` ou sous la règle `direct`), jamais un salon ouvert aux externes, jamais un espace. Au moment de lire, la règle d’accès se relit sur le serveur (#1021 doit le faire à chaque lecture).
  Ce que le moteur garantit aussi : la clé saisie par l’agent ne part jamais vers une autre adresse que la sienne, ne passe jamais par la page, et n’y revient jamais.
- **À relire.** `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json` ; pour la synthèse, `digest_configure`, `digest_request_key`, `digest_decide`, `key_serves`, `exclusion`, `digest_read_exclusion` et `checked_url` dans `src-tauri/src/matrix/digest.rs`, `src-tauri/src/digest_confirm.rs`, `src-tauri/capabilities/digest-confirm.json`, `src/confirmer-adresse.ts`.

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
- **Défense.** Les journaux ne contiennent ni jeton, ni clé, ni texte de message (#40).
- **À relire.** La ligne « Journaux » du tableau de [donnees-personnelles.md](donnees-personnelles.md).

**D5. Un message lisible sur l’écran verrouillé.**
- **Défense.** Le réglage « Montrer le texte des messages », dans la fenêtre Notifications, retire le texte des notifications.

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
  - Le moteur ne passe à iterion qu’un environnement réduit à quelques variables du système (ni `PATH`, ni rien de la session), et le lance dans un dossier où un `.env` vide l’empêche de charger ceux du poste : sans lui, iterion lit le `.env` le plus proche en remontant jusqu’au dossier personnel. Un délai l’arrête, avec ceux de ses descendants restés dans son groupe de processus sur Mac et Linux.
- **Limites.**
  - Rien ne confine iterion : il tourne avec les droits de l’agent, et peut lire ce que l’agent peut lire, la base locale et la session gardée par le système comprises. La défense est l’épinglage, pas un bac à sable. Une version d’iterion piégée à la source, puis signée par sa propre chaîne de publication, passerait la vérification de signature : chaque montée de version se relit.
  - La page peut demander ce téléchargement (commande `iterion_install`) : un script injecté (A1) ferait télécharger et lancer ce binaire épinglé, et lui seul, pour lui faire dire sa version.
  - Un fichier que l’app aurait ouvert sans l’option qui le ferme au lancement d’un autre programme resterait ouvert pour iterion. Le code Rust ouvre tous les siens avec cette option ; une bibliothèque du système pourrait ne pas le faire.
  - Sous Windows, le délai n’arrête qu’iterion, pas ses descendants.
- **À relire.** `src-tauri/src/iterion.rs` et ses essais, `src-tauri/src/iterion/pin.rs`, `outils/epingler-iterion.sh`.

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
