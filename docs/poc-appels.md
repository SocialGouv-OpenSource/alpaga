# POC : rejoindre un appel de groupe Tchap dans Alpaga

Note de passation, 23 décembre 2026. Elle accompagne la branche `gary/appels-poc`, posée sur `main` (`e4ab898f`, version 0.4.22). C'est un prototype à lire et à reprendre, pas une PR à fusionner telle quelle.

## En bref

- Quand un appel de groupe est en cours dans un canal, un bouton « Rejoindre l'appel » l'ouvre dans Alpaga, avec le micro et la caméra. L'écran d'appel est celui d'Element Call.
- **On rejoint, on ne lance pas.** Le moteur refuse d'ouvrir la page sans appel en cours : sinon, Element Call en lance un et prévient tout le salon. C'est arrivé au premier essai.
- La fonction est derrière un réglage, **éteint par défaut**.
- **Aucun humain n'a encore lancé cette version.** Un prototype plus ancien, dans une fenêtre à part, a été lancé une fois sur Mac : connexion à l'appel réussie, mais seul dans l'appel. Il est sur `gary/appels-poc-fenetre`, avec sa propre note.
- **L'onglet est la forme retenue pour Alpaga** (décision du 23 décembre) : l'appel s'ouvre dans un onglet de la fenêtre, à côté du chat, comme ici. Les tickets [#1158](https://github.com/SocialGouv-OpenSource/alpaga/issues/1158) et [#1161](https://github.com/SocialGouv-OpenSource/alpaga/issues/1161) ont été écrits avant, pour une fenêtre à part.

## Lire la branche

| Commit | Contenu |
|---|---|
| 1. La coque | La barre d'onglets et ce qui isole la page d'un onglet. Rien sur les appels. |
| 2. La visio | Les appels : c'est la partie à reprendre. |
| 3. La version d'essai | Une app à part, pour essayer sans toucher à l'app installée. Ne va pas dans `main`. |
| 4. Cette note | |

Par où commencer :

1. `src-tauri/src/matrix/appel.rs` : le moteur. Appel en cours ou non, droits donnés à la page, serveur d'appel.
2. `src-tauri/src/appel.rs` : l'ouverture, les messages entre la page et le pilote, la fermeture.
3. `src-tauri/src/appel-pont.js` : le script posé dans la page d'Element Call.
4. `src/visio/` : le bouton dans l'en-tête du canal.

## Comment ça marche

1. **Voir l'appel.** `has_active_room_call` et `active_room_call_participants` du SDK, lus dans l'état local. Rien ne part au réseau.
2. **Rejoindre.** Le moteur vérifie qu'un appel est en cours, lit le service de jetons annoncé par le serveur, puis lui demande l'adresse du serveur LiveKit. Il jette le jeton reçu et ne garde que l'adresse.
3. **Ouvrir la page.** Element Call est servi depuis les ressources de l'app, sous sa propre origine (`alpaga-appel://localhost`). Sa politique de contenu ne permet que trois adresses : le service de jetons en https, le serveur LiveKit en wss et en https. Si une adresse est illisible, rien ne s'ouvre.
4. **Parler au salon.** La page s'adresse au pilote de widget du SDK (`WidgetDriver`, option `experimental-widgets`), comme dans Element X. Elle n'a ni le jeton du compte, ni les clés des salons. `grant` filtre ses droits : événements d'appel seulement, jamais les messages du salon.
5. **Quitter.** Raccrocher, fermer l'onglet ou quitter l'app retire la présence d'appel du compte. Le moteur ne peut retirer que celle-là.

La page de l'appel ne peut appeler aucune commande du moteur du chat. La garde du micro du chat, qui sert aux messages vocaux (`capture.rs`), n'est pas modifiée.

## Par où reprendre

- **[#1160](https://github.com/SocialGouv-OpenSource/alpaga/issues/1160) (voir l'appel) peut partir tout de suite.** Il n'a besoin ni de la coque, ni d'Element Call : `call_state` suffit côté moteur, avec les options déjà actives du SDK.
- **[#1161](https://github.com/SocialGouv-OpenSource/alpaga/issues/1161) (rejoindre) s'appuie sur la coque.** Tout ce qui est propre aux appels est dans `matrix/appel.rs`, `appel.rs`, `appel-pont.js` et `src/visio/`. La coque apporte le reste : l'origine à part, la politique de contenu, le micro et la caméra, la barre, la fermeture.
- La visio se branche par **une déclaration** (`VISIO`, dans `appel.rs`), un comportement (`Behaviour`) et une ligne dans `coque/registre.rs`.

## Construire et essayer sur Mac

```bash
npm ci
bash outils/essai-appel.sh
```

- Le script télécharge Element Call 0.30.2 depuis npm, vérifie son empreinte et le pose dans `src-tauri/essai/element-call/`, ignoré par git. Compter dix à quinze minutes la première fois.
- L'app s'appelle « Alpaga Essai Appel » (`src-tauri/target/release/bundle/macos/`). Elle a son propre identifiant, ses données et son trousseau. Elle ne se met pas à jour et n'est signée que pour le Mac qui la construit.
- L'ouvrir depuis le Finder et se connecter : elle compte comme un nouvel appareil du compte. Se déconnecter à la fin.
- Dans les réglages d'apparence, cocher « Appels dans Alpaga (essai) ». Le bouton paraît dans un canal où un appel est en cours : le lancer depuis Tchap web, dans un salon d'essai.
- Le journal (`~/Library/Logs/fr.gouv.social.alpaga.essai-appel/`, lignes « appel : ») contient des identifiants de comptes et de salons : ne pas le joindre à un ticket.

Lire un échec dans le journal :

| Ligne | Sens |
|---|---|
| aucune ligne « page » | la page ne s'est pas chargée |
| « csp » | un serveur ou un contenu a été bloqué ; la ligne le nomme |
| « média, refusé » | micro ou caméra refusés |
| « refusés : … » après « droits accordés » | ce que le filtre des droits a écarté |

## Ce qui est vérifié

**Par des essais automatiques, sur cette branche**

| Quoi | Résultat |
|---|---|
| Moteur (`cargo test`) | 443 réussis, 13 ignorés |
| clippy : Mac, iPhone, version terminal | aucun avertissement |
| Vitest | 529 réussis |
| Barre d'onglets, Chromium et WebKit | 58 réussis, 68 captures non jouées |
| Interface du chat, Chromium | 366 réussis, 20 ignorés |
| `cargo audit` | aucune vulnérabilité |
| App d'essai | construite et signée, jamais lancée |

- Ces chiffres viennent d'un Mac. **La CI de GitHub n'a pas tourné sur cette branche**, et la partie moteur des appels n'a jamais été compilée pour Windows.
- **Avec la fonction Cargo `essai-appel`, huit essais du chat échouent** (sept dans `matrix/sso.rs`, un dans `toast.rs`) : ils attendent le lien de l'app normale, et l'app d'essai a le sien. Sans elle, tout passe.

Ces essais couvrent notamment : aucune commande du moteur acceptée depuis la page, droits limités à l'appel, rien demandé au réseau sans appel en cours, aucun renvoi suivi par la demande de jeton, micro et caméra refusés sans déclaration.

**Par un humain, sur le prototype en fenêtre seulement (Mac, 21 décembre)** : connexion à l'appel, jeton obtenu, micro et caméra accordés par macOS, écran d'appel affiché.

**Jamais vérifié**

- Voir et entendre un autre participant, et le chiffrement de bout en bout à plusieurs.
- La politique de contenu limitée à trois adresses, pendant un vrai appel dans WebKit.
- L'onglet lui-même dans l'app : focus, clavier, VoiceOver, fermeture pendant un appel.
- Micro et caméra refusés par macOS, et la reprise après le refus.

## Limites connues

- **Plateformes.** Mac seulement. Sous Windows, ni case ni bouton, et les commandes refusent : l'appel n'y a jamais été essayé, et le son des autres pourrait ne pas partir (`autoplay` est fermé). Linux : la vue web n'y a pas WebRTC aujourd'hui.
- **macOS 11** : la garde du micro et de la caméra n'y est pas assurée. À régler avant toute diffusion.
- **Serveurs d'appel.** Un participant qui passe par un autre service que celui du compte ne sera ni vu ni entendu. L'app le compte et prévient avant d'entrer, pas s'il arrive ensuite.
- **`/sfu/get`**, le chemin du service de jetons, est l'ancien. S'il disparaît, plus aucun appel ne s'ouvre.
- Si le serveur LiveKit renvoie vers un autre nom de serveur, la page sera bloquée.
- **Dans une app normale sur Mac, la case existe, éteinte.** Allumée, « Rejoindre » répond qu'Element Call n'est pas dans cette version. L'app normale n'a pas non plus le droit à la caméra : `Entitlements.plist` n'a que le micro.
- Pas de partage d'écran, pas de sonnerie, un seul appel à la fois.

## Licence d'Element Call : question ouverte

- Element Call est sous AGPL-3.0, ou sous licence commerciale d'Element. Alpaga est sous MIT.
- **Rien n'a été distribué.** Aucun fichier d'Element Call n'est dans cette branche ni dans son historique : le script le télécharge sur la machine qui construit.
- Avant de le livrer dans une version, il faut un avis sur la distribution des deux ensemble. Tant qu'il n'est pas rendu, l'équipe principale ne met rien dans `main` qui serve Element Call.

## Entrer dans `main` : le découpage prévu

La coque entre la première, éteinte et invisible, puis les appels.

| PR | Contenu | Ce qu'elle permet |
|---|---|---|
| 1. Coque : le contrat ([#1163](https://github.com/SocialGouv-OpenSource/alpaga/issues/1163)) | La déclaration d'une intégration et les règles qui refusent le reste | Écrire et essayer la déclaration des appels |
| 2. Coque : la vue ([#1164](https://github.com/SocialGouv-OpenSource/alpaga/issues/1164)) | La vue native de l'onglet, Mac et Windows | Ouvrir une page dans un onglet, depuis le moteur |
| 3. Coque : la barre ([#1165](https://github.com/SocialGouv-OpenSource/alpaga/issues/1165)) | La barre d'onglets, le réglage, les essais dans les navigateurs | Essayer un appel en entier dans l'app |
| 4. Appels, côté moteur | `matrix/appel.rs`, `appel.rs`, `experimental-widgets` | |
| 5. Appels, côté interface | Le bouton, la documentation | |
| 6. Element Call dans l'app | Le paquet, les droits de signature, les textes du micro et de la caméra | |

- Les PR 4 à 6 attendent la réponse sur la licence. La 4 touche un chemin sensible (`matrix-sdk` dans `Cargo.toml`).
- Ne partent jamais : `essai.rs`, `outils/essai-appel.sh`, `tauri.essai-appel.conf.json`, la fonction Cargo `essai-appel`, et ses lignes dans `storage.rs`, `updates.rs` et `matrix.rs`.

## Le lien avec la coque

- La coque reste à l'équipe principale. Un défaut trouvé dedans se signale par un ticket, plutôt que de se corriger ici.
- Sa version la plus récente est sur `gary/coque-parc`, puis sur `main` à mesure des trois premières PR. Cette branche en porte une copie du 23 décembre (`45b2f1b3`, plus la correction d'un délai de fermeture qui pouvait couper l'appel suivant).
