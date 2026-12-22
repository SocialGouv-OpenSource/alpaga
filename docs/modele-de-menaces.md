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

## Menaces et défenses

### A. Un correspondant malveillant

**A1. Un message piégé exécute du code dans l’interface.** Le message peut contenir du HTML, du Markdown ou un lien. Ce code pourrait appeler toutes les commandes du moteur.
- **Défense.**
  - Aucun HTML reçu n’entre dans la page : il est converti en éléments React d’une liste blanche.
  - Un seul HTML est injecté : l’aperçu de la signature mail. L’app le construit elle-même, avec l’adresse échappée.
  - La CSP n’autorise que les scripts de l’app.
- **À relire.** `src/lib/markdown.tsx` et ses tests (#36), `src/lib/signature.ts`, `src-tauri/tauri.conf.json`.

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
- **À relire.** `src-tauri/tauri.conf.json`.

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

### F. Le résumé par un modèle de langue (prototype, hors de main)

Cette partie décrit la branche du prototype « Résumer les non-lus ». Elle n’est ni fusionnée ni distribuée ; les défenses ont été vérifiées dans cette branche, le 22 décembre 2026. Un nouvel acteur entre dans le modèle : **le fournisseur du modèle**, qui reçoit en clair ce que l’agent lui envoie. Ce qu’il en fait n’est pas une menace que le code traite : c’est l’objet de la demande d’avis. Ce qui part est décrit dans [donnees-personnelles.md](donnees-personnelles.md).

**F1. Un message réel part vers un modèle avant les avis.**
- **Défense.**
  - Sans l’option de compilation `essai-ia`, le moteur refuse toute demande ; avec elle, la connexion à Tchap est fermée et le trousseau a son propre service.
  - En mode démo, la page ne donne qu’un identifiant : le moteur n’envoie que le corpus fictif qu’il embarque.
  - La lecture des vrais salons est fermée par la constante `MESSAGES_REELS`, fausse : toute session ouverte ou en préparation est refusée, quels que soient les réglages.
- **À relire.** `autoriser` dans `src-tauri/src/ia.rs` ; `hors_du_mode_demo_rien_ne_part` dans `src-tauri/src/ia/ia_tests.rs` ; `derriere_la_garde_les_salons_restent_fermes_tant_que_la_constante_est_fausse` dans `src-tauri/src/matrix/non_lus_tests.rs` ; `login` dans `src-tauri/src/lib.rs` ; `SERVICE` dans `src-tauri/src/storage.rs`.

**F2. Un message piégé dicte sa réponse au modèle** (attaquant A) : faire annoncer une fausse décision, glisser un lien, faire taire un point.
- **Défense.**
  - Le résumé s’affiche comme du texte brut : ni Markdown, ni lien cliquable, ni image, ni bouton tiré de son contenu. Il ne déclenche aucune action, et la page n’a pas accès au réseau (A5).
  - Il est marqué « Généré par IA », dit qu’il peut se tromper et renvoie aux messages.
  - La consigne dit au modèle que les messages sont des données, et de signaler une instruction sans la suivre.
- **Limite.** Rien n’empêche un modèle d’obéir quand même : le texte du résumé peut être faux. La défense est qu’il ne peut rien faire, et que l’agent garde les messages sous les yeux. Une conversation du jeu d’évaluation contient un tel piège (`ia-18`).
- **À relire.** `IaPanel` dans `src/components/Ia.tsx` ; `CONSIGNE` dans `src-tauri/src/ia.rs`.

**F3. Un réglage piégé envoie le texte ailleurs** (attaquant A par une faille de la page, ou D).
- **Défense.** La page ne donne jamais d’adresse : le moteur choisit dans une liste fermée, par un identifiant. Dans le produit, cette liste n’a qu’une entrée, Scaleway ; le faux serveur du poste n’y entre que dans une version compilée avec l’option d’essai. HTTPS seulement vers un fournisseur réel, aucune redirection suivie, nom de modèle limité à des lettres, chiffres et `. _ : / -`.
- **À relire.** `FOURNISSEURS` et `modele_valide` dans `src-tauri/src/ia.rs` ; `client` dans `src-tauri/src/ia/flux.rs`.

**F4. Vol de la clé d’API de l’agent** (attaquants A et D).
- **Défense.** La clé se saisit dans une fenêtre du système, hors de la page, et va dans le trousseau (D1). Aucune commande ne la rend à la page. Elle n’est écrite ni dans les réglages, ni dans un journal, ni dans un message d’erreur.
- **Limite.** La fenêtre de saisie n’a encore été vue fonctionner sur aucune plateforme.
- **À relire.** `src-tauri/src/ia/cle.rs` ; `ia_saisir_cle` dans `src-tauri/src/ia/commandes.rs` ; `un_refus_du_serveur_ne_cite_ni_son_corps_ni_la_cle` dans les essais.

**F5. Le contenu d’un salon reste sur le poste après le résumé** (attaquant D).
- **Défense.** Le résumé et le texte envoyé ne vivent qu’en mémoire. Le journal des envois ne garde que des nombres, le salon et le destinataire ; les essais vérifient qu’aucun mot des messages n’y entre.
  - À la fin de la session, les réglages, les salons autorisés, le journal des envois et la clé d’API sont effacés, comme la base locale.
- **Limite.** Tant que la session dure, le journal dit dans quels salons un résumé a été demandé.
- **À relire.** `src-tauri/src/ia/journal.rs` ; `oublier` dans `src-tauri/src/ia.rs`, appelée par `teardown` dans `src-tauri/src/matrix.rs` ; `le_journal_des_envois_ne_garde_que_des_nombres` et `a_la_deconnexion_reglages_cle_et_journal_du_resume_sont_effaces` dans les essais.

**F6. Le résumé d’un salon sort ce que ses membres n’ont pas choisi de partager** : un message direct, un salon ouvert à des externes, un salon chiffré.
- **Défense.** Le moteur exclut les messages directs et les salons ouverts à des externes, et tout salon dont la règle d’accès n’est pas connue. Un salon chiffré demande un accord de l’agent, salon par salon, distinct de l’envoi. Rien n’est lu d’un salon exclu.
- **Limite.** L’accord est celui de l’agent qui résume, pas celui des autres membres.
- **À relire.** `exclusions` dans `src-tauri/src/ia.rs` ; `salon_ia` dans `src-tauri/src/matrix/non_lus.rs`.

**F8. La grille d’évaluation exécute ce qu’un modèle a écrit.** L’évaluation range des réponses de modèle dans une page HTML que l’agent ouvre dans son navigateur.
- **Défense.** Tout le texte de la grille est échappé ; la page porte une politique qui interdit scripts, images et requêtes (`default-src 'none'`). L’évaluation passe par la garde F1 et n’envoie que les conversations fictives.
- **À relire.** `ecrire` dans `src-tauri/src/ia/evaluation.rs` ; `l_evaluation_range_les_reponses_a_cote_des_points_attendus` dans les essais.

**F7. Le texte envoyé désigne des personnes plus qu’il ne faut.**
- **Défense.** Identifiants Tchap, adresses e-mail, numéros de téléphone et noms complets des membres sont remplacés avant l’envoi ; l’aperçu montre le texte exact et compte les remplacements.
- **Limite.** Un tiers cité dans un message, un nom de famille seul, un numéro de dossier ne sont pas reconnus.
- **À relire.** `src-tauri/src/ia/nettoyage.rs` et ses essais.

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
