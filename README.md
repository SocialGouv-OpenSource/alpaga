# Alpaga

Client pour **Tchap**, sur Mac, Windows et Linux, avec une version de test pour iPhone et Android. Il reprend l’organisation de Mattermost : des équipes, des canaux et des fils de discussion.

> **Nom.** « Alpaga » (identifiant `fr.gouv.social.alpaga`) remplace « Causerie », le nom de travail. Avant toute diffusion publique, dans les magasins d’applications par exemple, le nom doit être validé par le service juridique.
>
> **Application non officielle.** Alpaga n’est pas édité par la DINUM ni par l’équipe Tchap : c’est un client Matrix qui se connecte aux serveurs Tchap avec le compte de l’agent.

## Pourquoi

Les ministères sociaux passent de Mattermost à Tchap. Les clients officiels (Tchap, Element) n’offrent pas l’ergonomie d’équipe à laquelle les agents sont habitués. Alpaga reprend ce modèle :

- les **équipes** sont les espaces Tchap (barre de gauche) ;
- les **canaux** sont les salons de l’espace (barre latérale) ;
- les **fils de discussion** s’ouvrent dans un panneau à droite. La zone de saisie du fil est la même que celle du canal ;
- les **messages directs** sont visibles depuis toutes les équipes ;
- **Aller à ou rechercher (Ctrl K / ⌘ K)** ouvre un canal, une équipe ou une personne au clavier, puis montre les trois messages les plus récents qui contiennent le texte tapé. Ctrl Entrée / ⌘ Entrée les ouvre tous dans le panneau de recherche, avec ses filtres Mentions de moi, Dans, De et Date. Ctrl F / ⌘ F cherche dans le canal ouvert. « Mentions » ouvre ce même panneau, filtré sur les messages qui vous citent ;

Le moteur est [matrix-rust-sdk](https://github.com/matrix-org/matrix-rust-sdk), le même que celui de l’application mobile Tchap. Il assure la synchronisation (sliding sync), le chiffrement de bout en bout et le stockage local chiffré.

## Ce qui fonctionne

| Fonction | État |
| --- | --- |
| Connexion Tchap : page du serveur ouverte dans le navigateur, jamais de mot de passe dans l’app (seule exception, une option absente par défaut pour un autre serveur Matrix : voir « Sécurité ») | ✅ |
| Session gardée dans le trousseau (macOS, iPhone), le gestionnaire d’identifiants (Windows), le trousseau du bureau par Secret Service (Linux) ou un fichier chiffré par une clé du Keystore (Android) | ✅ |
| Vérification de la session depuis un autre appareil (comparaison d’emojis) ou avec la clé de récupération | ✅ |
| Équipes (espaces), canaux, messages directs, invitations, favoris, basse priorité | ✅ |
| Sections personnelles de la barre latérale (créer, renommer, monter ou descendre, supprimer ; ranger un canal par son bouton « … » ou un clic droit), au format d’Element : les mêmes que dans Tchap web | ✅ |
| Lecture, envoi en Markdown, réactions avec n’importe quel emoji, accusés de lecture, non-lus et mentions, réponses des fils comprises (comme dans Element) ; dans la liste des canaux, un point signale les nouvelles réponses d’un fil où l’on n’a pas participé | ✅ |
| Mentions à la saisie : « @ » propose les membres du canal, les plus actifs d’abord, et « @room » ; « # » propose les canaux, et le canal cité devient un lien | ✅ |
| Envoyer plus tard, sur ordinateur : l’horloge à côté d’« Envoyer » programme un message ; Alpaga doit être ouvert à l’heure choisie, sinon le message ne part pas et Alpaga prévient. Pas pour un message avec un fichier joint | ✅ |
| Images et fichiers reçus, montrés après l’analyse de l’antivirus de Tchap ; un fichier refusé n’est jamais téléchargé | ✅ |
| Sélecteur d’emoji dans la zone de saisie, comme dans Mattermost : recherche en français (« cœur », « pouce ») ou par code (`:+1:`), catégories, récents, nom et code en aperçu ; au clavier, flèches, Entrée et Échap ; liste chargée à la première ouverture | ✅ |
| Nouveau message : chercher une personne dans l’annuaire Tchap (« Aller à… », ou « Nouveau message » dans le menu du crayon et le « + » de Messages directs) ; comme dans Element, la conversation à deux qui existe déjà s’ouvre, sinon elle n’est créée qu’au premier message, dont le texte commencé est gardé dans « Brouillons » | ✅ |
| Messages épinglés : leur liste dans le panneau de droite (menu du canal ou punaise de l’en-tête), un clic mène au message | ✅ |
| Commandes « / » de Mattermost dans la zone de saisie, avec suggestions (`/me`, `/msg`, `/join`, `/leave`, `/mute`, `/invite`, `/header`, `/dnd`, `/shrug`) | ✅ |
| Blocs de code : bouton « Copier », avec la langue du bloc | ✅ |
| Messages très longs repliés, avec « Afficher plus » | ✅ |
| Messages d’un à trois emojis seulement : affichés en grand ; couleur de peau au choix dans le sélecteur d’emoji | ✅ |
| Fils de discussion : lecture et réponse ; sur ordinateur, « Voir dans le canal » ramène au message qui a lancé le fil | ✅ |
| Vue « Fils de discussion » : « Mes fils », ceux où l’on a participé dans tous les salons, nouvelles réponses en tête ; ou « Tous les fils » | ✅ |
| Parcourir les canaux d’une équipe et les rejoindre | ✅ |
| Repère « externes autorisés » (règle d’accès Tchap) | ✅ |
| Recherche et mentions (un seul panneau, avec ses filtres), « Tous les fils » | ⚠️ limitées aux messages déjà chargés sur l’appareil |
| Messages enregistrés : retrouvés sur tous vos appareils, le texte chiffré sur chacun | ✅ |
| Création de canaux avec les réglages du client Tchap : chiffrés, ouverts à l’équipe ou sur invitation, externes au choix (définitif) | ✅ |
| Forums, comme dans le client Tchap : les agents de Tchap les trouvent et les rejoignent sans invitation (sur le serveur Intradef, seuls ceux de ce serveur), avec tout l’historique ; **non chiffrés**, sans externes | ✅ |
| Membres d’un canal ou d’une équipe : invitations (annuaire Tchap ou adresse e-mail, invitation par e-mail sans compte Tchap), rôles et retraits, ouverture aux externes (définitive) | ✅ |
| Menu de l’équipe (espace Tchap) : inviter, voir les membres, changer le nom et la description | ✅ |
| Notifications système, sur ordinateur (Mac, Windows et Linux) et sur téléphone : messages privés, mentions, mots-clés et invitations, selon les règles de notification du compte Tchap ; son et texte du message réglables ; un clic ouvre le canal. Sur le téléphone, aussi en arrière-plan, sans passerelle de push ([docs/push.md](docs/push.md)) | ✅ |
| Notifications réglables par canal (par défaut, tous les messages, mentions et mots-clés, aucune : sourdine), d’un clic dans le menu du canal ou dans la fenêtre « Notifications de #canal », qui explique chaque niveau et permet d’ignorer les mentions de tout le canal (@room) ; rangées dans les règles du compte comme avec Tchap web : un canal coupé n’a plus de pastille | ✅ |
| Fenêtre fermée, Alpaga reste ouvert : pastille sur l’icône (Dock, barre des tâches, lanceur Linux selon le bureau) et icône dans la barre des menus (Mac), près de l’horloge (Windows) ou dans la zone de notification (Linux, avec un point quand un message attend) | ✅ |
| Mots-clés de notification : la liste se règle dans « Notifications » ; un message qui en contient un prévient comme une mention, aussi dans Tchap | ✅ |
| Signaler un message à la modération de Tchap (menu « Plus d’actions » ; appui long au téléphone), avec un motif au choix | ✅ |
| Ignorer une personne, comme dans Tchap : ses messages et ses invitations sont masqués ; « Mon compte », « Personnes ignorées » permet d’y revenir | ✅ |
| Mon compte : photo de profil recadrée avant l’envoi, liste rouge de l’annuaire, page de compte Tchap (mot de passe, appareils connectés), signature mail à copier ; le nom, tiré de l’adresse e-mail, ne se change pas sur Tchap | ✅ |
| Thème clair, sombre ou celui du système (menu du compte, Apparence) ; sur Mac, barre de titre aux couleurs de l’application | ✅ |
| Densité des messages au choix sur ordinateur, standard ou compacte, une ligne par message (Apparence) | ✅ |
| Barre latérale : le tri de chaque section, par nom ou par activité récente | ✅ |
| Ouvrir Alpaga à l’ouverture de session, au choix (Apparence, décoché par défaut) : l’app reste dans la barre des menus, fenêtre cachée, et prévient des nouveaux messages | ✅ |
| Raccourcis d’emoji transformés pendant la saisie : `:)` devient 🙂, de même `:(` `;)` `:D` `:P` `8)` `<3` et `:'(` ; jamais dans du code ni au milieu d’un mot ; Retour arrière juste après garde le texte tapé ; réglage dans Apparence | ✅ |
| Codes d’emoji comme dans Mattermost : `:pou` propose 👍 et les autres, choisis aux flèches et à Entrée ou au doigt ; `:+1:` tapé en entier devient 👍 ; jamais dans du code, une heure ni une adresse | ✅ |
| La Suite numérique : cartes sous les liens Visio, Docs, Grist, Fichiers et France Transfert ; visio en un clic depuis un canal (« Lancer une réunion Visio » ou `/visio`) et signets ; menu des services dans la barre des équipes (voir plus bas) | ✅ |
| Liens Tchap (`tchap.gouv.fr`, `matrix.to`) vers un canal ou une personne : ouverts dans Alpaga, aussi collés dans « Aller à… » ; « Copier le lien du canal » | ✅ |
| Version mobile, iPhone et Android : même moteur, interface pour le téléphone (voir plus bas) | ⚠️ en test : iPhone sur TestFlight, Android par l’APK joint aux versions |
| Envoi d’images et de fichiers, jusqu’à 20 Mio : trombone, glisser-déposer ou image collée ; photos envoyées sans leur position ni leurs autres métadonnées | ✅ |
| Image reçue ouverte en grand, zoomée (les flèches du clavier la déplacent) et copiée ; pièce jointe enregistrée dans Téléchargements, après le feu vert de l’antivirus | ✅ |
| Messages vocaux et vidéos reçus lus dans la conversation, après le feu vert de l’antivirus : rien n’est téléchargé avant le clic sur « Écouter » ou « Regarder », ni écrit en clair sur le disque | ✅ |
| Position partagée depuis Tchap ou Element : carte avec les coordonnées et la précision, lien vers OpenStreetMap ; aucune tuile chargée, rien ne part vers un service tiers à l’affichage | ✅ |
| Index de recherche complet, salons chiffrés compris | 🔜 |

Un **mode démo** (bouton sur l’écran de connexion) montre l’interface avec des données fictives, sans réseau.

## La Suite numérique

Alpaga relie Tchap aux autres outils de l’État sans compte ni autorisation particulière : tout s’ouvre dans le navigateur, où l’agent est déjà connecté (ProConnect).

- **Cartes.** Un lien vers une salle Visio, un document Docs ou Grist, un partage Fichiers ou un envoi France Transfert devient, sous le message, une carte avec son bouton (« Rejoindre », « Ouvrir »).
- **Réunion Visio du canal et signets.** Ce sont des messages épinglés, au format Matrix : le lien est envoyé dans le canal, puis épinglé. Le dernier lien Visio épinglé devient le bouton « Rejoindre la réunion Visio » de l’en-tête ; les autres liens épinglés, des signets sous l’en-tête. Tchap web les montre dans ses messages épinglés. Comme dans Tchap, seuls les administrateurs du canal épinglent ; les autres membres peuvent partager le lien dans la conversation.
- **Appels de groupe.** Quand un appel de groupe est en cours dans un de vos canaux, Alpaga l’affiche, sur ordinateur, dans la liste et en haut du canal, et propose de le rejoindre dans Tchap web. Il ne passe pas lui-même les appels.
- **Liens Tchap.** Un lien vers un canal dont on est membre, ou vers une personne, s’ouvre dans Alpaga ; sinon dans Tchap web. Dans un document ou un courriel, ces liens ouvrent Tchap web : seuls ceux cliqués dans Alpaga ouvrent Alpaga.
- **Nouvelle salle.** « Lancer une réunion Visio » ou `/visio` pose dans la conversation le lien d’une nouvelle salle. La salle se crée quand une personne connectée par ProConnect suit le lien ; qui a ce lien peut y entrer.

## Identité visuelle

- **Mascotte** : un alpaga blasé, en plusieurs poses communes au bureau et au mobile (`src/mobile/mascotte/`, en WebP) :
  - `icone` à côté du nom d’Alpaga sur les écrans d’accueil, dans « À propos d’Alpaga » et sur l’écran d’attente du mobile ;
  - `aguets` penché par-dessus la carte de connexion, sur ordinateur ;
  - `cafe`, `casque`, `lunettes`, `ordinateur` et `perplexe` dans les états vides, au-dessus de la phrase qui dit quoi faire (`EmptyState`, dans `src/components/ui.tsx`).
  - Ces poses viennent des dessins du site (dépôt `alpaga-website`, 224 px) ; `icone` reste celle de l’icône de l’app.
- **Couleurs** : thème clair blanc et gris. L’accent violet de l’icône, `#7044c8` en clair et `#7a54dc` en sombre (`--primary`, dans `src/styles.css`), marque les liens, la sélection, le focus et les boutons principaux (`--btn`).
- **Icône de l’app** : la tête de l’alpaga, simplifiée, sur un carré violet uni. Elle vient du site : dépôt `alpaga-website`, branche `gh-pages`, dossier `icones/` (#380). Le site y garde aussi le logo, en couleur et en monochrome. L’app en reprend toutes les tailles et tous les formats :
  - Mac et Windows : `src-tauri/icons/` ;
  - iPhone et Android : voir [Version mobile](#version-mobile-ios-et-android) ;
  - à côté du nom d’Alpaga, dans l’app : `src/mobile/mascotte/icone.webp`.
- **Barre des menus (Mac) et zone de notification (Windows)** : le même alpaga, embarqué en images brutes RGBA (`src-tauri/src/icons.rs`). Dans la barre des menus, c’est une image « template », noire sur transparent : `menu-bar-32x44`, et `menu-bar-dot-32x44`, avec le point des messages non lus (#358). Les PNG voisins servent seulement à voir ces images.
- **Téléphones** : icônes et écran de lancement, voir [Version mobile](#version-mobile-ios-et-android).

## Installer une version de test

Les installateurs se téléchargent sur le [site d’Alpaga](https://socialgouv-opensource.github.io/alpaga-website/) ou sur la [page des versions](https://github.com/SocialGouv-OpenSource/alpaga/releases) de ce dépôt, sans compte GitHub. Les versions jusqu’à la 0.2.0 sont sur celle du dépôt [`alpaga-website`](https://github.com/SocialGouv-OpenSource/alpaga-website/releases).

Les nouveautés de chaque version sont décrites dans les [notes de version](CHANGELOG.md).

Pour les agents, le [guide d’Alpaga](docs/guide.md) explique l’installation, la connexion et l’usage au quotidien.

Depuis la 0.4.18, l’app Mac est signée et notarisée par Apple. L’installateur Windows ne porte pas encore de signature reconnue : au premier lancement, Windows demande une confirmation.

**Mac** (Apple Silicon ou Intel, macOS 13 ou plus) : télécharger `Alpaga-macOS.dmg`, l’ouvrir, glisser Alpaga dans Applications, puis lancer Alpaga.

En venant d’une version antérieure à la 0.4.18, macOS peut redemander au premier lancement l’accès au trousseau, pour reprendre la session Tchap : saisir le mot de passe d’ouverture de session et choisir « Toujours autoriser ».

**Windows** (10 ou 11, 64 bits) : télécharger `Alpaga-Windows-x64-setup.exe`, qui installe Alpaga pour la session, sans droits d’administrateur (`Alpaga-Windows-x64.msi` l’installe pour tout le poste et demande ces droits). Si le navigateur signale un fichier peu téléchargé, le conserver depuis la liste des téléchargements.

1. Lancer l’installateur : SmartScreen affiche « Windows a protégé votre ordinateur ».
2. Cliquer sur « Informations complémentaires », puis sur « Exécuter quand même ».

Une nouvelle version demande les mêmes étapes.

**Linux** (x86-64, Ubuntu 22.04 ou une distribution aussi récente) :

- Debian, Ubuntu et leurs dérivées : télécharger `Alpaga-Linux-x64.deb`, puis l’installer depuis le dossier du téléchargement avec `sudo apt install ./Alpaga-Linux-x64.deb`. Alpaga rejoint la liste des applications. Une nouvelle version s’installe de la même façon, par-dessus la précédente.
- Autres distributions : télécharger `Alpaga-Linux-x64.AppImage`, la rendre exécutable avec `chmod +x Alpaga-Linux-x64.AppImage`, puis la lancer. Si elle refuse de démarrer en parlant de FUSE, installer `libfuse2` (`libfuse2t64` depuis Ubuntu 24.04), ou prendre le `.deb`.

La session Tchap est gardée dans le trousseau du bureau, par Secret Service (GNOME Keyring ou KeePassXC, par exemple). Sans trousseau, Alpaga dit quoi installer et demande de se reconnecter à chaque lancement.

**Android** (8.0 ou plus, téléphones 64 bits) : depuis le téléphone, télécharger `Alpaga-Android.apk`, joint à chaque version depuis la 0.3.0 et signé, puis l’ouvrir.

1. Android demande d’autoriser le navigateur à installer des applications : ouvrir les paramètres proposés, activer l’autorisation, puis revenir.
2. Toucher « Installer ». Si Play Protect signale une application inconnue, choisir « Plus de détails », puis « Installer quand même ».

Une nouvelle version s’installe de la même façon, par-dessus la précédente : la session Tchap est gardée.

### Les mises à jour

L’app de bureau propose elle-même ses nouvelles versions : au lancement, puis toutes les 6 heures, elle interroge GitHub et affiche un bandeau « Installer et redémarrer ». Rien ne s’installe sans ce clic. Avant d’installer, le bouton « Nouveautés », dans le bandeau et dans « À propos d’Alpaga », montre ce que changent les versions plus récentes que la vôtre. Cela vaut pour le Mac, pour Windows (l’installateur `.exe` met à jour sans droits d’administrateur ; le `.msi` se met à jour par lui-même) et pour l’AppImage. Le `.deb` ne se met pas à jour seul : chaque version se télécharge sur le site et s’installe par-dessus la précédente, et « À propos d’Alpaga » le dit. Le téléphone se met à jour par son installation habituelle, et une version construite pour le développement ne cherche rien.

L’app ne vérifie que les versions dont la signature correspond à la clé publique de `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`). Elle suit la dernière version publiée (« Latest »). Chaque version publiée est stable : il n’y a plus de canal de test, et plus de réglage « Recevoir les versions de test ». Les versions jusqu’à la 0.4.4 n’ont pas ce moteur : elles s’installent à la main une dernière fois.

### Dans le terminal (aperçu)

`alpaga-tui` est Alpaga dans le terminal, pour Mac et Linux. Il tourne sur le même moteur que l’app, sans interface graphique : sous Linux, il n’exige ni GTK ni WebKit.

Ce qu’il fait :

- connexion à Tchap par le navigateur ;
- canaux par équipe, avec les non-lus et les mentions ;
- lecture des canaux et des fils, envoi de messages et réponse en citant ;
- ouvrir le lien d’un message, copier son texte ou le lien vers lui ;
- recherche et mentions, qui ouvrent le canal sur le message trouvé ;
- une phrase à l’écran quand la connexion est coupée ;
- clé de récupération, ou vérification par emojis.

C’est un appareil à part de l’app de bureau : sa session est séparée, et sa base locale est chiffrée de la même façon.

Les binaires sont joints à chaque version. Installation, première connexion et touches : [`tui/README.md`](tui/README.md).

## Lancer en développement

Prérequis : Node 20 ou plus, Rust stable (`rustup`). Sur Mac, les outils en ligne de commande Xcode.

```bash
npm install
npm run tauri dev
```

Pour l’interface seule dans un navigateur, en mode démo :

```bash
npm run dev
```

Puis ouvrir http://localhost:1420.

`task` liste les commandes du dépôt, chacune avec ce qu’elle fait (go-task, facultatif, fourni par devbox : [docs/preparer-son-poste.md](docs/preparer-son-poste.md)).

Les compilations de développement et d’essai du moteur n’ont pas d’informations de débogage (`[profile.dev]` de `src-tauri/Cargo.toml`) : elles sont plus petites et plus rapides, et une panique donne toujours son fichier et sa ligne. Pour déboguer avec lldb, les remettre le temps d’une session : `CARGO_PROFILE_DEV_DEBUG=true npm run tauri dev`.

Cargo garde dans `src-tauri/target` une compilation du moteur par configuration (dépendances d’une autre branche, essais, clippy), et n’en efface aucune. À chaque nouveau ticket, ou si le disque se remplit, les retirer :

```bash
cargo clean -p alpaga --manifest-path src-tauri/Cargo.toml
```

`cargo clean --manifest-path src-tauri/Cargo.toml` vide tout le dossier : la compilation suivante reprend aussi toutes les dépendances, en quelques minutes.

## Contribuer

Le travail se suit dans les tickets du dépôt et sur le board du projet. Chaque tâche a son ticket, découpé en sous-tickets quand elle est grosse. Une branche courte part de `main` pour un seul ticket, et sa PR le ferme (« Closes #N »). L’auteur de la PR active sa fusion automatique : elle se fusionne seule dès qu’elle est verte (voir « Fusionner une PR », plus bas).

Les essais et les builds tournent sur GitHub, pas en local : le dépôt est public, et ses runners sont gratuits. En local, seulement les contrôles instantanés, avant de pousser :

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml --check
npx tsc --noEmit
```

Pour itérer, pousser sa branche dans une PR en brouillon : la vérification sous Linux y tourne à chaque poussée. Quand la PR est prête, la sortir du brouillon (`gh pr ready <N>`). Les jobs macOS, dont les runners sont rares, ne tournent pas sur les PR : pour les lancer sur une branche avant la fusion, `gh workflow run checks.yml --ref <branche>`. Pour essayer l’app sur un appareil, la construire sur GitHub depuis sa branche (`gh workflow run build.yml`, voir « Construire les installateurs »).

La CI lance sous Linux le script des vérifications, `npm run verifier` (`outils/verifier.sh`). Il s’arrête à la première erreur. Il vérifie :

- le formatage du moteur (`cargo fmt --check`, selon `src-tauri/rustfmt.toml` : lignes de 120 caractères au plus ; `cargo fmt --manifest-path src-tauri/Cargo.toml` le corrige) ;
- l’interface : types (`tsc`) et build (Vite), puis ses tests (`npm test`) ;
- les essais dans Chromium et WebKit, sur ce build en mode démo (`npx playwright test`, essais dans `e2e/`) : l’accessibilité (rôles et noms accessibles, ordre et visibilité du focus, fenêtres et menus au clavier), le parcours du bureau (canal, message, fil, « Mes fils », recherche, « Aller à… », thèmes), celui du téléphone (équipe, canal, message, fil, onglets Fils, Mentions et Rechercher, thèmes, bouton Retour et retour du système) et la non-régression des bugs corrigés, sur le bureau et le téléphone (un essai par bug visible dans la démo, liste en tête de `e2e/commun/non-regression.spec.ts`). Dans la CI, sous Linux (ubuntu-24.04, Chromium et WebKit), ils comparent aussi les vues principales du bureau et du téléphone, en clair et en sombre, à des captures de référence (`e2e/captures/`) faites sur cette image (#418). Les captures de référence n’ont qu’un rédacteur, DESIGN : ce sont des PNG, et un conflit sur ces fichiers ne se fusionne pas. Une PR qui change l’aspect ne committe pas de captures : son auteur prévient DESIGN, qui les refait après la fusion, dans une PR à lui, depuis les artefacts `captures-linux-*` du lancement de « Vérifications » de sa PR (voir `e2e/captures.ts`). Le protocole des essais à la main avec les lecteurs d’écran est dans [docs/accessibilite](docs/accessibilite/lecteurs-ecran.md), avec l’[auto-évaluation RGAA](docs/accessibilite/audit-rgaa.md) et le brouillon de la déclaration d’accessibilité ;
- le moteur : `cargo clippy --all-targets -- -D warnings`, puis `cargo test --lib` (tous les essais du moteur sont dans la bibliothèque).

Le workflow « Vérifications » (`.github/workflows/checks.yml`) lance ces vérifications sous Linux, en parties parallèles : « Moteur (Linux) », « Interface et Chromium (Linux) » et « WebKit (Linux) ». Sur une PR, brouillon compris, seules tournent celles que concerne ce qu’elle touche. Le job « npm run verifier » en fait la synthèse : c’est la seule vérification que `main` exige. Elle attend aussi deux jobs sous Linux, qui tournent quand une PR, brouillon compris, ou un commit de `main` touche leurs fichiers, et toujours à la demande : « Android (Kotlin) » construit un APK de débogage, et compile ainsi le code natif d’Android (`src-tauri/gen/android/`, `src-tauri/tauri.android.conf.json`, `.cargo/`) ; « iPhone (réglages) » vérifie sans Mac la syntaxe des réglages du projet de l’iPhone (`src-tauri/gen/apple/`, `src-tauri/Info.ios.plist`, `src-tauri/tauri.ios.conf.json`), par `outils/verifier-iphone.py`. Deux PR fusionnées sans conflit peuvent casser ce code ensemble : sur `main` aussi, ces jobs le voient. « Moteur (Linux) » installe les bibliothèques système de Tauri par `outils/bibliotheques-tauri.sh`, comme le build `linux`, la couverture et l’essai répété : un téléchargement apt trop lent y est coupé, puis relancé, deux fois au plus (#479). En local, `outils/verifier.sh` lance une seule partie (`moteur`, `interface`, `navigateurs`, `chromium` ou `webkit`). Il accepte aussi `tui` (la version terminal) et `outils` (les essais des scripts), que `npm run verifier` ne joue pas. Le workflow tourne à chaque PR, à chaque commit sur main et à la demande (onglet Actions, « Run workflow »). Le dépôt est public : les runners standard de GitHub sont gratuits. clippy ne compile que le code du système où il tourne : une alerte propre à Linux n’apparaît que là. Un autre job compile le code réservé à l’iPhone, que `npm run verifier` ne compile sur aucun ordinateur : clippy pour la cible de l’iPhone, sans signature ni build de l’app, sur un runner macOS Intel (`macos-26-intel`). L’après-midi, GitHub manque de Mac arm64, et les Mac Intel sont un autre réservoir. « Code de Windows (clippy) » fait de même, sur un runner Windows, pour le code propre à Windows : notifications, et dépendances du bureau comme le gestionnaire d’identifiants. Un dernier job, « Navigateurs sur macOS », lance sur le même Mac Intel tous les essais des navigateurs, essais propres au Mac compris, mais sans comparer les captures de référence, qui se comparent sous Linux. Les deux jobs macOS, « Code de l’iPhone (clippy) » et « Navigateurs sur macOS », ne tournent pas sur les PR : seulement sur main et à la demande (« Run workflow », sur n’importe quelle branche : `gh workflow run checks.yml --ref <branche>`). « Code de Windows (clippy) » tourne sur une PR hors brouillon qui touche le moteur, et une PR qui sort du brouillon relance ses vérifications. Sur main et à la demande, les trois tournent toujours. Sur main, un commit plus récent annule les jobs macOS du précédent, en file ou en cours : seul le dernier commit de main passe sur macOS. Les vérifications sous Linux et sous Windows, elles, tournent pour chaque commit. Chaque lundi, le workflow cherche aussi les dépendances connues comme vulnérables (`npm audit`, `cargo audit`).

Le workflow « Couverture du moteur » (`.github/workflows/couverture.yml`) mesure, avec cargo-llvm-cov, la part du code du moteur (`src-tauri/src`, hors fichiers d’essais `*_tests.rs`) qu’exerce `cargo test`. Il se lance à la main (onglet Actions, « Couverture du moteur », « Run workflow ») et tourne aussi dans une PR qui modifie son workflow. Le chiffre (lignes, fonctions, régions) et le détail fichier par fichier sont dans le résumé du lancement ; le rapport HTML, ligne par ligne, est dans l’artefact `couverture-html`.

Le workflow « Bout en bout » (`.github/workflows/bout-en-bout.yml`) fait tourner le vrai moteur contre un Synapse jetable (`outils/synapse-essai.sh`, image épinglée par son condensat), avec deux comptes créés à chaque lancement : ce sont les essais du moteur marqués `#[ignore]` dont le nom commence par `reel_`. Il tourne sur un tag `v*` et à la demande (onglet Actions, « Run workflow »), jamais sur une PR : il ne bloque aucune fusion.

Le workflow « Essai répété » (`.github/workflows/repeter.yml`) départage un essai instable : il le lance N fois sur GitHub (20 par défaut, 200 au plus), à la main, et le résumé du lancement donne le nombre d’échecs. Un essai du moteur se nomme en entier (`module::essai`) ; un essai des navigateurs, par son fichier ou `fichier:ligne`, dans Chromium ou WebKit :

```bash
gh workflow run repeter.yml --ref <branche> -f partie=moteur -f essai=<module::essai> -f fois=50
```

```bash
gh workflow run repeter.yml --ref <branche> -f partie=navigateurs -f essai=<fichier:ligne> -f navigateur=webkit
```

Il tourne sous Linux. `-f systeme=mac-intel` le lance sur un Mac Intel, rare : l’organisation n’en a que 5 à la fois.

Dependabot (`.github/dependabot.yml`) propose le 1er de chaque mois, tôt le matin, une PR qui met à jour les actions des workflows, toutes ensemble, chaque version 7 jours après sa sortie (#186). Elle est en anglais et sans « Closes » : DEVOPS la renomme en français et la fusionne. Quand elle touche `build.yml`, un build d’essai `toutes` la vérifie, le matin. Les dépendances npm et cargo ne passent pas par lui : l’audit du lundi et les alertes Dependabot signalent leurs failles.

Ni nom de collègue, ni identifiant Matrix, ni nom de salon, ni secret dans le dépôt, les tickets ou les captures d’écran : le mode démo n’a que des données fictives.

### Fusionner une PR

Une PR se fusionne quand :

- `cargo fmt` et `tsc` sont propres en local ;
- « npm run verifier » (Linux) est vert sur la PR : c’est la seule vérification qui bloque. « Code de Windows (clippy) » ne fait qu’informer, comme les jobs macOS quand on les lance sur une branche : GitHub n’a que peu de Mac à la fois, et les attendre bloquait toutes les PR ;
- elle n’est plus en conflit avec `main` ;
- la relecture est faite, quand elle est requise : une dépendance nouvelle, du code qui traite des entrées venues d’ailleurs (liens, fichiers, HTML ou Markdown, contenu des notifications), les secrets, la signature ou les droits de la CI.

La fusion passe par la fusion automatique de GitHub. Quand la PR est prête, son auteur l’active, en squash, avec pour titre « <titre de la PR> (#<N>) ». `main` exige « npm run verifier » vert : la PR se fusionne seule dès qu’il l’est.

```bash
gh pr merge <N> --auto --squash --subject "<titre de la PR> (#<N>)" --body "Closes #<ticket>…"
```

On ne surveille pas la CI : ni `gh pr checks --watch`, ni boucle. Le corps du commit de fusion porte :

- « Closes #<ticket> » ;
- « Pour les agents : … », une phrase simple et au vouvoiement, si les agents voient le changement. RELEASE rassemble ces lignes dans les [notes de version](CHANGELOG.md) à chaque version ;
- « Pour le README : … », si le README doit changer : installation, plateformes, CI, façon de travailler.

RELEASE ne relance pas les vérifications : il prépare les versions. Si un job de « Vérifications » échoue sur `main`, l’auteur de la fusion en cause le répare tout de suite, par un correctif ou un retour arrière, en PR.

Le README n’a qu’un rédacteur, RELEASE. Les autres PR n’y touchent pas : elles disent ce qui doit y changer par la ligne « Pour le README », que RELEASE reprend au moins une fois par jour et avant chaque version. Seul RELEASE modifie aussi `CHANGELOG.md` et les numéros de version : chaque fusion mettrait les suivantes en conflit.

## Version mobile (iOS et Android)

Même moteur Rust et même logique (`src/lib/store.ts`) que sur le bureau ; seule l’interface change, dans `src/mobile/` :

- onglets en bas : **Canaux**, **Fils**, **Mentions**, **Rechercher**, **Compte** ;
- les équipes, s’il y en a plusieurs, dans un tiroir caché par défaut : le bouton de l’équipe, à gauche de l’en-tête, ou un glissement vers la droite sur la liste l’ouvre ; choisir une équipe le referme ;
- le canal, puis le fil, s’ouvrent en pleine page ; la zone de saisie est la même que sur le bureau ;
- **appui long sur un message** : réagir, répondre dans le fil, copier le texte, enregistrer ;
- les fenêtres du bureau (inviter, paramètres, mon compte, notifications…) s’affichent en plein écran ;
- le bouton Retour d’Android ferme la page du dessus.

Pour la voir dans un navigateur, en mode démo : `npm run dev`, puis http://localhost:1420/?mobile (ou un affichage « téléphone » des outils de développement).

Prérequis :

- **iOS** : Xcode (App Store), puis `sudo xcode-select -s /Applications/Xcode.app/Contents/Developer`, `sudo xcodebuild -runFirstLaunch` et `xcodebuild -downloadPlatform iOS` (simulateur) ; CocoaPods (`brew install cocoapods`) ; `rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios`.
- **Android** : JDK 17, SDK Android avec le NDK, et les variables `JAVA_HOME`, `ANDROID_HOME`, `NDK_HOME` ; `rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`.

```bash
npm run tauri ios dev
```

```bash
npm run tauri android dev
```

Sans serveur de développement (interface intégrée à l’APK), puis installation dans l’émulateur :

```bash
npm run tauri android build -- --debug --apk --target aarch64
```

```bash
adb install -r src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

Même chose pour le simulateur iOS (l’app est dans `src-tauri/gen/apple/build/arm64-sim/`) :

```bash
npm run tauri ios build -- --debug --target aarch64-sim
```

```bash
xcrun simctl install booted src-tauri/gen/apple/build/arm64-sim/Alpaga.app && xcrun simctl launch booted fr.gouv.social.alpaga
```

GitHub fait aussi ces deux builds d’essai, depuis n’importe quelle branche, sans rien compiler en local : voir « [Construire les installateurs](#construire-les-installateurs) ».

Les journaux Rust d’Android vont dans logcat : `adb logcat -s alpaga`.

Les réglages propres à chaque plateforme sont dans `src-tauri/tauri.ios.conf.json` et `src-tauri/tauri.android.conf.json` ; les ajouts à l’`Info.plist` d’iOS (langue française, pour que les menus et sélecteurs du système le soient aussi ; barre d’état qui suit l’apparence du téléphone ; autorisations appareil photo et photos pour la photo de profil), dans `src-tauri/Info.ios.plist` ; les projets Xcode et Android Studio générés, dans `src-tauri/gen/`. Le projet Android a été retouché à la main après `tauri android init` ; ne pas relancer `init` sans reporter ces retouches :

- `MainActivity.kt` : barre d’état qui suit l’apparence du téléphone ; marges des barres du système et hauteur du clavier transmises à la page (`window.AlpagaAndroid`), car la WebView ne les donne pas en affichage bord à bord ; bouton Retour qui ferme la page du dessus puis met Alpaga en arrière-plan sans le quitter ; reprise après la mort du processus de rendu de la WebView (plantage, ou arrêt par le système quand la mémoire manque) : l’activité est recréée avec une nouvelle WebView, sans arrêter le moteur (#297). Le client de WebView que génère wry s’y branche par `.cargo/config.toml` ;
- `app/build.gradle.kts` : composant Java de `rustls-platform-verifier` (vérification des certificats des serveurs par Android), à la version de Cargo.lock ; signature de l’APK de version par une clé gardée hors du dépôt (voir « Android : version de test signée ») ;
- `SyncService.kt` : service de premier plan, démarré quand l’app quitte l’écran avec une session ouverte (#205) : la synchronisation continue en arrière-plan, même après un retrait des apps récentes, et signale les nouveaux messages, sans Firebase ; il affiche la notification permanente « Alpaga reste connecté » et poste les notifications de messages quand l’app n’a plus d’activité ;
- `AndroidManifest.xml` et `res/xml/` : exclusion des sauvegardes et des transferts entre téléphones ; déclaration de `SyncService` (type `specialUse`) ;
- `res/mipmap-*` et `res/drawable/` : icône adaptative (l’alpaga sur violet uni), avec sa couche monochrome pour les icônes à thème d’Android 13 et plus (#380) ;
- `res/drawable-*dpi/ic_stat_alpaga.png` : petite icône des notifications, blanche sur transparent, tirée du logo monochrome du site ; `SyncService.kt` la prend pour ses deux notifications, et le moteur la donne à chaque notification du greffon (#389) ;
- `res/values*/colors.xml` et `themes.xml` : fond de lancement blanc, ou `#161b24` en sombre, comme l’écran d’attente de la page.

Le projet Xcode (`src-tauri/gen/apple/`) n’a que deux retouches après `tauri ios init` : l’icône pleine (`Assets.xcassets/AppIcon.appiconset`, l’alpaga sur violet uni, sans les marges de l’icône du bureau, enregistrée sans couche de transparence comme l’exige l’App Store) et l’écran de lancement : l’icône d’Alpaga au centre, sur fond blanc ou `#161b24` en sombre, comme l’écran d’attente de la page (`LaunchScreen.storyboard`, avec `LaunchIcon` et `LaunchBackground` dans `Assets.xcassets`).

### TestFlight

Chaque build de TestFlight part aujourd’hui du Mac de l’utilisateur, envoyé par Xcode avec la signature automatique : ni `.p12` ni secret, seulement le compte Apple connecté dans Xcode. La voie de la CI existe, mais elle n’est pas en service (voir plus bas).

Une fois pour toutes :

- dans Xcode, Réglages, Comptes : se connecter avec un identifiant Apple membre de l’équipe « Fabrique numerique des ministeres sociaux » (76GBKHVK25). Le premier envoi crée alors l’identifiant `fr.gouv.social.alpaga` et le profil de l’app. Xcode signe avec le certificat de distribution que garde Apple (« Cloud Managed Apple Distribution ») : aucune clé à exporter ;
- dans App Store Connect, Apps, « + », Nouvelle app : iOS, identifiant de lot `fr.gouv.social.alpaga`. Créer l’app demande le rôle Admin ou Gestionnaire d’apps ;
- l’identifiant `fr.gouv.social.alpaga` porte le groupe d’apps `group.fr.gouv.social.alpaga`, que déclare `alpaga_iOS.entitlements` : l’app y range sa base locale, pour l’extension de notification (#124).

Ces trois réglages sont faits. Reste, sur le Mac qui envoie, le fichier des options d’envoi, hors du dépôt :

```bash
mkdir -p ~/.alpaga && cat > ~/.alpaga/envoi-testflight.plist <<'FIN'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>method</key>
	<string>app-store-connect</string>
	<key>destination</key>
	<string>upload</string>
	<key>teamID</key>
	<string>76GBKHVK25</string>
	<key>signingStyle</key>
	<string>automatic</string>
	<key>manageAppVersionAndBuildNumber</key>
	<false/>
</dict>
</plist>
FIN
```

À chaque version, une fois le tag posé (voir « Publier une version », où monte aussi le numéro de build, `bundleVersion` dans `src-tauri/tauri.ios.conf.json` : l’App Store refuse deux builds de même numéro), construire l’archive depuis le commit du tag, en tête détachée (`git switch --detach v0.3.0`, par exemple). Il faut environ 7 minutes :

```bash
npm run tauri ios build -- --export-method app-store-connect
```

L’archive est dans `src-tauri/gen/apple/build/alpaga_iOS.xcarchive`, et l’app signée pour l’App Store dans `src-tauri/gen/apple/build/arm64/`. Avant l’envoi, `plutil -p src-tauri/gen/apple/build/DistributionSummary.plist` montre ce que porte cette app : la version (`versionNumber`), le numéro de build (`buildNumber`) et le groupe d’apps (`com.apple.security.application-groups`). Puis envoyer l’archive, en 2 minutes environ :

```bash
xcodebuild -exportArchive -archivePath src-tauri/gen/apple/build/alpaga_iOS.xcarchive -exportOptionsPlist ~/.alpaga/envoi-testflight.plist -exportPath src-tauri/gen/apple/build/envoi -allowProvisioningUpdates
```

L’envoi se termine par « Upload succeeded » puis « ** EXPORT SUCCEEDED ** ». « No Accounts » veut dire qu’aucun compte n’est connecté dans Xcode : s’y reconnecter (Réglages, Comptes), puis relancer l’envoi. Le build réécrit `src-tauri/gen/apple/alpaga_iOS/alpaga_iOS.entitlements` sans en changer le contenu, mais sans son commentaire : `git checkout src-tauri/gen/apple/alpaga_iOS/alpaga_iOS.entitlements` le rend.

Le build apparaît dans App Store Connect, onglet TestFlight, après quelques minutes de traitement. Aucune question sur le chiffrement : depuis le build 2, `src-tauri/Info.ios.plist` déclare `ITSAppUsesNonExemptEncryption` à `false`, comme Element X ; l’app chiffre les messages avec des algorithmes standard (Olm et Megolm). Les notes du build (« What to Test ») sont écrites dans le ticket de l’envoi : les coller dans App Store Connect, sur le build.

La voie de la CI n’est pas en service. Sur un tag `v*`, le job `ios` de `build.yml` signerait l’archive sans compte Xcode, avec un certificat `.p12` et un profil (signature manuelle), puis l’enverrait sur TestFlight avec une clé d’API App Store Connect. Ses six secrets ne sont pas posés (voir « Une fois pour toutes : les secrets de signature », dans « Publier une version ») : sur un tag, le job échoue dès le début, en nommant les secrets absents, sans retenir le brouillon des autres plateformes. Une fois les secrets posés, il enverra le build du tag suivant. Le relancer pour un tag dont le build est déjà parti du Mac échouerait : même numéro de build.

Limites actuelles :

- **Notifications** : pas de push. Alpaga prévient quand il se synchronise : sur ordinateur, tant qu’il tourne ; sur iPhone, quand iOS le réveille, parfois après plusieurs heures ; sur Android, tant que son service de premier plan tourne. Le push demanderait une passerelle et des clés Apple (APNs) et Google (FCM) propres à Alpaga : celles de Tchap sont liées à l’app officielle. Détail : [docs/push.md](docs/push.md).
- **Session sur Android** : `keyring` n’a pas de trousseau Android. La session est chiffrée (AES-256-GCM) avec une clé du Keystore Android, créée dans le téléphone, dans sa puce de sécurité quand il en a une, et qui n’en sort pas (`SessionCipher.kt` dans le projet Android). Le fichier chiffré est rangé dans le dossier privé de l’app, exclu des sauvegardes en ligne et des transferts vers un autre téléphone (`res/xml/data_extraction_rules.xml` et `backup_rules.xml` du projet Android). Une session enregistrée en clair par une version précédente est chiffrée à la première ouverture. Sur iOS, elle est dans le trousseau.

### Android : version de test signée

Android n’installe un APK de version que signé, et n’accepte ensuite de mise à jour que signée par la même clé. Cette clé est créée et gardée par l’utilisateur, jamais dans le dépôt. La perdre obligerait chacun à désinstaller l’app, et donc à se reconnecter, pour passer à la version suivante : la sauvegarder, avec son mot de passe, dans un coffre à part.

Une fois pour toutes, dans un terminal où `JAVA_HOME` est défini comme pour construire l’app (le `keytool` de macOS ne marche pas sans Java installé pour tout le système) :

```bash
mkdir -p ~/.alpaga && "$JAVA_HOME/bin/keytool" -genkeypair -keystore ~/.alpaga/signature-android.p12 -storetype PKCS12 -alias alpaga -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Alpaga, O=Fabrique numerique des ministeres sociaux, C=FR"
```

keytool demande le mot de passe de la clé. Le ranger ensuite dans le trousseau de macOS, d’où il passe dans un secret de GitHub sans être affiché (voir « Une fois pour toutes : les secrets de signature », dans « Publier une version ») :

```bash
security add-generic-password -s "Alpaga Android" -a signature -w
```

À chaque version, sur le tag `v*`, le job `android` de `build.yml` construit l’APK des téléphones 64 bits (arm64-v8a), signé par cette clé, puis vérifie sa signature, sa version et son architecture (`outils/verifier-apk.sh`). Il donne l’empreinte SHA-256 du certificat (la même à chaque version) et celle du fichier. Le job `publication` joint l’APK à la version, sous le nom `Alpaga-Android.apk`, avec les installateurs Windows et Mac. Sans les secrets Android, ou si le job `android` échoue, la version part sans l’APK, avec un avertissement : un APK non signé n’est jamais publié. Un build d’essai, lancé à la demande, est un APK de débogage : `outils/verifier-apk.sh --debogage` exige qu’il ne porte que la clé de débogage de Gradle, et il ne peut pas passer pour une version.

## Construire les installateurs

Les installateurs se construisent sur GitHub, par le workflow `build.yml` décrit plus bas. Pour essayer l’app depuis une branche, même une branche d’essai qu’on ne fusionne pas, lancer sa construction, puis télécharger l’artefact du lancement (`alpaga-windows`, `alpaga-macos`, `alpaga-linux`, `alpaga-android-debug` ou `alpaga-ios-simulateur`) :

```bash
gh workflow run build.yml --ref <branche> -f plateforme=<windows|macos|linux|android|ios|toutes>
gh run download <id du lancement>
```

Pour les téléphones, ce sont des builds d’essai, gardés 7 jours : un APK de débogage pour l’émulateur Android, et l’app du simulateur de l’iPhone. Pour les installer :

```bash
gh run download <id du lancement> -n alpaga-android-debug && adb install -r Alpaga-Android-debug.apk
```

```bash
gh run download <id du lancement> -n alpaga-ios-simulateur && unzip Alpaga-simulateur.zip && xcrun simctl install booted Alpaga.app && xcrun simctl launch booted fr.gouv.social.alpaga
```

Une construction sur un Mac ne sert qu’à ce que GitHub ne fait pas, comme une app signée par son propre certificat Apple Development :

```bash
npm run tauri build -- --bundles app,dmg
```

Le résultat se trouve dans `src-tauri/target/release/bundle/`.

Le trousseau de macOS ne laisse lire la session Tchap sans rien demander qu’à l’app qui l’a enregistrée, reconnue à sa signature. Il ne reconnaît une app d’une compilation à l’autre que si elle est signée par un certificat délivré par Apple (« Apple Development » ou « Developer ID Application ») ; signée « ad hoc » ou avec un certificat auto-signé, chaque compilation est pour lui une nouvelle app. Quand macOS a dû demander l’accès, Alpaga réenregistre la session à son nom : avec un certificat Apple, les compilations suivantes n’ont plus rien à demander, alors qu’un build ad hoc redemande une fois à chaque compilation. Signez donc toujours avec le même certificat Apple :

```bash
APPLE_SIGNING_IDENTITY="Apple Development: Prénom Nom (ÉQUIPE)" npm run tauri build -- --bundles app,dmg
```

Un certificat « Apple Development » s’obtient avec un identifiant Apple, depuis Xcode (Réglages, Comptes, Gérer les certificats). Il ne sert qu’au développement : pour distribuer l’app, il faut un Developer ID et la notarisation.

Le workflow `.github/workflows/build.yml` construit le `.msi` et le `.exe` (NSIS) pour Windows, le `.dmg` universel pour Mac (Apple Silicon et Intel), le `.deb` et l’AppImage pour Linux (x86-64), ainsi que l’APK Android et l’app iPhone (voir « Version mobile »). Pour une version, il construit tout : il la reconnaît à son tag `v*`, sur lequel `version.yml` lance le workflow. Sur demande, depuis l’onglet Actions (« Run workflow »), il construit `windows`, `macos`, `linux`, `android`, `ios` ou `toutes` ; pour Android et l’iPhone, ce sont alors des builds d’essai : un APK de débogage, signé par la clé de débogage de Gradle, et l’app du simulateur (voir plus haut). Ni les PR ni les push sur `main` ne le lancent. Le dépôt est public : les runners de GitHub sont gratuits, Mac compris. Un build d’essai ne se lance que pour une PR qui change le job concerné. Pour `macos`, `ios` et `toutes`, il se lance le matin, avant 14 h UTC : l’après-midi, GitHub manque de Mac arm64, et un build `macos` en occupe un 45 à 54 minutes (#367). Les installateurs sont joints à l’exécution, onglet « Artifacts ». Sur un tag, et pour `linux` ou `toutes` à la demande, le job `demarrage-linux` essaie de démarrer l’AppImage sous xvfb. Le job `macos` vérifie le `.dmg` (`outils/verifier-dmg.sh`) : signature, deux architectures, version, macOS 13 au minimum. Le job `linux` construit sous Ubuntu 22.04, dont la glibc laisse l’AppImage tourner sur les distributions plus récentes, puis vérifie les paquets (`outils/verifier-linux.sh`) : version, architecture, lien de retour de la connexion déclaré dans le `.desktop`. Pour une version, le job `publication` dépose aussi les installateurs dans une version en brouillon de ce dépôt.

Sur un tag, le job `macos` signe l’app Mac avec le certificat « Developer ID Application » de l’équipe 76GBKHVK25, puis Apple notarise l’app et le `.dmg`. macOS les ouvre alors sans avertissement, et le trousseau reconnaît chaque nouvelle version : il ne redemande plus l’accès à la session. Il faut pour cela les secrets `APPLE_CERTIFICATE` et `APPLE_CERTIFICATE_PASSWORD`, et la clé d’API App Store Connect de l’iPhone pour la notarisation (voir « Une fois pour toutes : les secrets de signature »). Le nom de l’identité de signature contient celui du titulaire du compte Apple : il est lu dans le certificat pendant le build, et masqué dans les journaux, qui sont publics.

Sur demande, ou sans ce certificat, l’app Mac est signée « ad hoc » (`APPLE_SIGNING_IDENTITY="-"`) : sans cette signature, un Mac Apple Silicon la dirait « endommagée » une fois téléchargée, sans proposer de l’ouvrir quand même. Au premier lancement, macOS Gatekeeper refuse alors de l’ouvrir : Réglages Système > Confidentialité et sécurité > « Ouvrir quand même ». L’installateur Windows n’est pas signé non plus, d’où l’avertissement de SmartScreen (voir « Installer une version de test ») : il faudra un certificat de signature de code.

## Publier une version

Les installateurs sont publiés dans les [versions de ce dépôt](https://github.com/SocialGouv-OpenSource/alpaga/releases). Celles jusqu’à la 0.2.0 sont restées dans le dépôt `alpaga-website`. La construction pour toutes les plateformes se fait sur un tag `vX.Y.Z`, que le workflow « Version » (`.github/workflows/version.yml`) pose seul : dès qu’un commit de `main` change le numéro dans `package.json` et `src-tauri/tauri.conf.json` (les deux doivent s’accorder, sinon il échoue), il pose le tag sur ce commit et lance `build.yml` dessus. Pendant les builds, `bout-en-bout.yml` essaie le chiffrement contre un vrai Synapse, la reprise après une coupure et le profil de la version précédente rouvert par la nouvelle : la publication exige sa réussite. Avant de publier, `essai-mise-a-jour.yml` installe sous Windows, sur le Mac et avec l’AppImage les paquets tout juste construits par-dessus la version précédente. Si les jobs de Windows, de Mac et de Linux et ces trois essais réussissent, le job `publication` publie la version, **stable et marquée « Latest »**, avec `Alpaga-macOS.dmg`, `Alpaga-Windows-x64-setup.exe`, `Alpaga-Windows-x64.msi`, `Alpaga-Linux-x64.deb` et `Alpaga-Linux-x64.AppImage`, ainsi que `Alpaga-Android.apk` si le job `android` a réussi. Elle joint aussi `latest.json` et les fichiers `.sig` des archives de mise à jour (Mac, Windows, AppImage), que lit la mise à jour automatique (voir « Les mises à jour »). Si un de ces fichiers manque, la version part sans `latest.json`, avec un avertissement : elle n’est jamais bloquée par eux, mais les installations ne la reçoivent pas toutes seules. Les binaires Mac d’une version se construisent sur des machines de GitHub, neuves à chaque fois.

### Le droit de publier

Le job `publication` écrit dans les versions avec le jeton que GitHub donne au workflow (`GITHUB_TOKEN`), qui reçoit pour ce seul job le droit `contents: write`. Il n’y a donc aucun secret à tenir.

Pour vérifier ce droit sans rien publier : onglet Actions, « Build », « Run workflow », plateforme `essai-publication`. Le job crée un brouillon d’essai, le relit puis le supprime ; aucun tag n’est créé.

### Une fois pour toutes : les secrets de signature

Les jobs `macos`, `ios` et `android` de `build.yml` signent les versions avec des secrets que l’utilisateur crée et range lui-même : personne d’autre n’en voit la valeur. Ils ne servent qu’aux tags `v*`. Le mieux est de les ranger dans un environnement `versions`, réservé à ces tags : Settings > Environments > New environment `versions`, puis « Deployment branches and tags » > « Selected branches and tags », avec la règle de tag `v*`. Une PR ou une branche ne peut alors pas les lire. Sans cet environnement, retirer `--env versions` des commandes.

| Secret | Contenu | Où l’obtenir |
| --- | --- | --- |
| `IOS_CERTIFICATE` | certificat « Apple Distribution » de l’équipe 76GBKHVK25, avec sa clé privée : `.p12`, en base64 | Trousseaux d’accès > Mes certificats > Exporter. S’il manque : Xcode > Réglages > Comptes > Gérer les certificats > « + » (rôle Admin) |
| `IOS_CERTIFICATE_PASSWORD` | mot de passe de ce `.p12` | choisi à l’export |
| `IOS_MOBILE_PROVISION` | profil « App Store Connect » de `fr.gouv.social.alpaga`, lié à ce certificat, en base64 | developer.apple.com > Profiles > « + » |
| `APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_PRIVATE_KEY` | Key ID, Issuer ID et fichier `.p8` d’une clé d’API App Store Connect, accès « Developer » : envoi sur TestFlight, notarisation de l’app Mac | App Store Connect > Utilisateurs et accès > Intégrations > « + » (rôle Admin ; le `.p8` ne se télécharge qu’une fois) |
| `APPLE_CERTIFICATE` | certificat « Developer ID Application » de l’équipe 76GBKHVK25, seul, avec sa clé privée : `.p12`, en base64 | developer.apple.com > Certificates > « + » > « Developer ID Application », à partir d’une demande de certificat (Trousseaux d’accès > Assistant de certification) ; c’est ainsi que le certificat actuel a été fait, Xcode refusant de le créer. Seul le titulaire du compte (Account Holder) peut le créer. Puis Trousseaux d’accès > Mes certificats > Exporter ce seul certificat |
| `APPLE_CERTIFICATE_PASSWORD` | mot de passe de ce `.p12` | choisi à l’export |
| `ANDROID_KEYSTORE` | la clé Android (voir « Android : version de test signée »), en base64 | `~/.alpaga/signature-android.p12` |
| `ANDROID_KEYSTORE_PASSWORD` | son mot de passe | le trousseau de macOS (« Alpaga Android ») |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | clé qui signe les archives de mise à jour (créée le 20 décembre ; sa partie publique est `plugins.updater.pubkey`, dans `src-tauri/tauri.conf.json`) et son mot de passe | rangés par l’utilisateur ; les jobs `windows`, `macos` et `linux` les lisent dans l’environnement `versions` |

Chaque commande lit la valeur sur l’entrée standard, ou la demande sans l’afficher :

```bash
base64 -i certificat.p12 | gh secret set IOS_CERTIFICATE --env versions -R SocialGouv-OpenSource/alpaga
gh secret set IOS_CERTIFICATE_PASSWORD --env versions -R SocialGouv-OpenSource/alpaga
base64 -i profil.mobileprovision | gh secret set IOS_MOBILE_PROVISION --env versions -R SocialGouv-OpenSource/alpaga
gh secret set APPLE_API_KEY --env versions -R SocialGouv-OpenSource/alpaga
gh secret set APPLE_API_ISSUER --env versions -R SocialGouv-OpenSource/alpaga
gh secret set APPLE_API_PRIVATE_KEY --env versions -R SocialGouv-OpenSource/alpaga < AuthKey_CLE.p8
base64 -i developer-id.p12 | gh secret set APPLE_CERTIFICATE --env versions -R SocialGouv-OpenSource/alpaga
gh secret set APPLE_CERTIFICATE_PASSWORD --env versions -R SocialGouv-OpenSource/alpaga
base64 -i ~/.alpaga/signature-android.p12 | gh secret set ANDROID_KEYSTORE --env versions -R SocialGouv-OpenSource/alpaga
security find-generic-password -s "Alpaga Android" -a signature -w | gh secret set ANDROID_KEYSTORE_PASSWORD --env versions -R SocialGouv-OpenSource/alpaga
```

Le certificat « Apple Distribution » et le profil durent un an, l’actuel certificat Developer ID jusqu’au 22 janvier 2028. Il faut les refaire à l’échéance, ou quand l’app gagne une capacité, par exemple les notifications push. Sans ces secrets, les jobs `ios` et `android` d’un tag échouent avec un message qui le dit. Le job `macos`, lui, continue avec un avertissement : l’app est signée ad hoc sans le certificat Developer ID, et n’est pas notarisée sans la clé d’API. La publication de Windows et de Mac ne dépend d’aucun de ces secrets. Aujourd’hui, les secrets Android et les cinq secrets Apple du Mac sont posés. Manquent les trois `IOS_*` : le build de TestFlight part encore du Mac (voir [TestFlight](#testflight)).

### À chaque version

Par exemple, pour la version 0.2.0 :

1. Monter la version à la main dans `src-tauri/tauri.conf.json` (c’est celle que portent les installateurs) et dans `src-tauri/Cargo.toml`, puis dans `package.json` et les fichiers de verrouillage :

   ```bash
   npm version 0.2.0 --no-git-tag-version
   cargo update --workspace --manifest-path src-tauri/Cargo.toml
   ```

   La première commande change `package.json` et `package-lock.json` ; la seconde reporte la version de `src-tauri/Cargo.toml` dans `src-tauri/Cargo.lock`, sans toucher aux dépendances. Augmenter aussi `bundleVersion` dans `src-tauri/tauri.ios.conf.json` : l’App Store refuse deux builds de même numéro.

   Dans `CHANGELOG.md`, la section « À venir » prend le titre « 0.2.0 — » suivi de la date, avec les lignes « Pour les agents » des fusions faites depuis la version précédente ; une nouvelle section « À venir », vide, s’ouvre au-dessus. Ces lignes se retrouvent ainsi :

   ```bash
   git log v0.1.1..HEAD --format=%b | grep '^Pour les agents'
   ```

2. Committer et pousser, par une PR (« Version X.Y.Z »), en fusion automatique, comme les autres. Il n’y a plus de branche `release/X.Y.Z`, de « Vérifications » macOS ni de tag à poser : `main` est vérifié sous Linux à chaque fusion, et le build du tag construit et vérifie le Mac lui-même. Les audits des dépendances, qui ne compilent rien, tournent en parallèle ; ils ne retiennent pas la version :

   ```bash
   npm audit
   cargo audit --file src-tauri/Cargo.lock
   ```

   `cargo audit` s’installe une fois pour toutes : `cargo install cargo-audit --locked`. Ce qui fusionne sur `main` après la PR de version ira dans la version suivante : une version sort dès que des correctifs utiles sont fusionnés, même petite, et pas plus de quelques heures ne séparent deux versions.

3. À la fusion de la PR, le workflow « Version » pose le tag et lance « Build » (environ 1 h 15 : une estimation, pas une mesure). Les jobs `windows`, `macos` et `linux` construisent les installateurs, `macos` et `linux` les vérifient, chaque installateur de bureau est essayé par-dessus la version précédente, puis `publication` les publie, en version stable (« Latest »). Le job `ios` échoue tant que ses secrets ne sont pas posés : le build de TestFlight part alors du Mac (voir [TestFlight](#testflight)). Le job `android` construit l’APK signé, que `publication` joint aussi. Si un job échoue, « Re-run failed jobs » ne relance que lui, et ceux qui en dépendent. Si le tag existe déjà, ou si les deux numéros ne s’accordent pas, rien ne se lance. Un tag poussé à la main ne lance pas « Build » : seul `version.yml` le lance.

4. Ajouter aux notes de la version la section X.Y.Z de `CHANGELOG.md` (`gh release edit vX.Y.Z --notes-file …`), et les problèmes connus, s’il y en a.

5. Passer la partie à la main de la [recette](docs/recette.md), avec les installateurs et l’APK de la version, et le build de TestFlight : copier sa liste dans le ticket de la version, puis cocher. Une case qui échoue devient un ticket, corrigé dans la version suivante, ou écrit comme limite dans les notes.

Chaque version publiée est stable : elle devient « Latest », donc celle que téléchargent les liens du site (`releases/latest/download/…`) et que reçoivent les installations, sans geste de personne. Le site d’Alpaga propose seul la dernière version (workflow `versions.yml` du dépôt `alpaga-website`). Une version qui échoue n’est pas publiée : le tag reste, et on la corrige dans la suivante. Un brouillon, lui, n’est jamais « Latest ».

Pour retirer une version publiée : la première commande montre ce qui serait fait, sans rien changer (la version qui redeviendrait « Latest » et le `latest.json` que liraient les apps) ; la seconde, où le numéro se tape deux fois, la retire vraiment. Une app déjà passée à la version retirée ne se voit rien proposer.

```bash
outils/retirer-version.sh vX.Y.Z
outils/retirer-version.sh vX.Y.Z --retirer vX.Y.Z
```

Pour retirer un tag posé par erreur : `git push --delete origin v0.2.0`, `git tag -d v0.2.0`, puis supprimer la version si elle existe.

## Architecture

Détail du moteur, de l’interface et de la version mobile : [docs/architecture.md](docs/architecture.md).

```
src/                      Interface (React + TypeScript)
  App.tsx                 Écrans selon l’état de session
  App.css                 Règles des fenêtres étroites
  styles.css              Variables (couleurs, thèmes) et styles communs
  components/             Barres, canal, fil, panneaux, fenêtres, chacun avec sa feuille de style
  components/index.css    Feuilles des composants, dans l’ordre de la cascade
  lib/store.ts            État de l’application et actions
  lib/tauri.ts            Pont vers le moteur Rust
  lib/demo.ts             Moteur de démonstration
  lib/suite.ts            Services de La Suite numérique (liens reconnus)
src-tauri/src/            Moteur (Rust)
  matrix.rs               Connexion, synchro, salons, timelines, fils
  model.rs                Données échangées avec l’interface
  storage.rs              Session dans le trousseau du système
```

## Sécurité

- **Mot de passe.** Avec Tchap, Alpaga ne le voit jamais : la connexion se fait sur la page du serveur Tchap, dans le navigateur. À la fin, le navigateur rouvre l’application par son lien `fr.gouv.social.alpaga://`, comme l’appli Tchap de bureau avec le sien ; un code aléatoire écarte tout lien qui ne vient pas de la connexion en cours. Le pare-feu de Tchap refuse les retours vers une adresse locale (`127.0.0.1`). Une option, absente par défaut et activée sur ordinateur par un fichier posé sur le poste (`autre-serveur.json`), ou présente d’office dans la version d’essai « Alpaga Essai », permet de se connecter à un autre serveur Matrix : dans ce cas seulement, le mot de passe est tapé dans l’app et envoyé à ce serveur, en HTTPS (sauf sur cet ordinateur). Alpaga ne le garde pas et ne l’écrit pas au journal.
- **Données locales.** La base locale (messages, clés de chiffrement, messages enregistrés) est chiffrée. Sa phrase de passe est aléatoire et rangée dans le trousseau du système, avec le jeton de session.
- **Déconnexion.** Elle ferme la session sur le serveur et efface la base locale, le trousseau et ce que l’interface gardait du compte (sections repliées). Restent les réglages du poste : thème, dernier serveur choisi, filtre des fils. La liste des messages enregistrés reste dans les données du compte, avec les seuls identifiants des salons et des messages : elle revient à la connexion suivante, sur cet appareil ou un autre.
- **Liens.** Les liens web s’ouvrent dans le navigateur du système, jamais dans l’application. Seuls les liens Tchap vers un canal ou une personne restent dans Alpaga, qui ouvre la conversation.
- **Pièces jointes.** L’antivirus de Tchap analyse chaque image et chaque fichier reçus avant qu’Alpaga ne les télécharge, comme le client web : un fichier refusé n’est jamais téléchargé. Les images déchiffrées ne sont pas gardées en clair sur le disque. Un fichier téléchargé va dans le dossier Téléchargements, sans jamais en écraser un autre. Un fichier envoyé reste en mémoire, jamais écrit sur le disque, et part chiffré dans un salon chiffré.
- **Images.** L’interface n’affiche que les images servies par l’application elle-même (avatars et images des messages passés par le moteur, photos choisies sur l’ordinateur), plus le logo publié par Tchap dans l’aperçu de la signature mail. Une nouvelle photo de profil est recadrée et réduite sur l’ordinateur : seule l’image recadrée part vers Tchap.

Pour signaler une faille, en privé : [SECURITY.md](SECURITY.md). Ce qu’Alpaga protège, contre qui, et comment : [docs/modele-de-menaces.md](docs/modele-de-menaces.md). Constats détaillés des revues de sécurité : [docs/securite.md](docs/securite.md). Données personnelles traitées, et où : [docs/donnees-personnelles.md](docs/donnees-personnelles.md).

## Licence

Le code d’Alpaga est publié sous [licence MIT](LICENSE), © 2026 Direction du numérique des ministères sociaux (DNUM).
