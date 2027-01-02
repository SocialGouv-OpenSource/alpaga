# Accessibilité : auto-évaluation RGAA 4.1.2

Grille d’Alpaga au 13 décembre 2026, sur `main` (5418969). Cette version comprend :
- le zoom à 200 % et les animations réduites (#161) ;
- les titres et les écrans recouverts inertes sur le téléphone (#170) ;
- les contrastes (#171) ;
- les essais d’accessibilité (#175).

Mise à jour depuis, ligne par ligne : menus et fenêtres au clavier (#172), nombre de résultats d’une recherche annoncé (#174), titre de la fenêtre, zone principale et listes (#194), barre d’actions au survol, étiquette de la saisie et champs obligatoires (#196), liens des messages, déjà soulignés : constat corrigé (#195), actions d’un message au clavier sur le téléphone (#197), colonne en tiroir dans une fenêtre très étroite (#173), puis la revue de #315 : tiroir des équipes (#277), barre du bas (#278), sélecteur d’emoji (#275) et réactions (#301) ; image en grand au doigt (#336).

**0.3.0** (14 décembre 2026, `main` à e76f469) : relecture des écrans arrivés depuis (#138). Elle porte sur les pièces jointes reçues et envoyées, l’image en grand, les nouveaux messages, « qui a réagi », les notifications par canal et la liste des salons. Les lignes changées sont 1.3, 3.2, 7.1, 7.5, 10.13 et 12.8. Puis #452 : l’erreur d’un fichier joint est annoncée, et 7.5 redevient conforme.

**20 décembre 2026** : revue au clavier et au lecteur d’écran des nouveautés du jour (#666), dans la démo et dans le code. Les critères regardés sont 7.1 (composants et leur nom), 7.3 (clavier), 7.5 (messages de statut), 11.1 et 11.10 (formulaires), 12.8 (ordre et perte du focus) et 3.2 (contrastes).
- Conformes, sans changement : « Transférer » (combobox et liste, destinations non chiffrées en `aria-disabled`, état d’envoi en `role="status"`) ; « Quitter le canal » et « Tout marquer comme lu » (fenêtres de confirmation, focus sur Annuler) ; « Ne pas déranger » (choix au clavier ; le nom du bouton du compte dit l’heure de fin, et le focus y revient) ; le bandeau de mise à jour (#617 : le pourcentage n’est plus réannoncé) ; « Remettre l’aperçu » ; la liste des raccourcis (titre par thème, liste de définitions, `kbd`) ; ⌥↑ / ⌥↓ (le titre de la page dit le canal ouvert).
- Sondages : réponses en `fieldset` nommé par la question, boutons radio ou cases à cocher natifs, nombre de votes dans le nom de chaque réponse, barres masquées aux lecteurs d’écran. Corrigé dans #656 : retirer une réponse de « Créer un sondage » rendait le focus au document (12.8) ; le second clic de « Clore le sondage » n’était pas annoncé (7.5).
- Réponse citée : en commençant une réponse, la zone de saisie ne disait pas à quoi elle répondait (7.1). Elle est maintenant décrite (`aria-describedby`) par le bandeau « En réponse à … », comme pendant une modification au téléphone.
- « … écrit » : la ligne n’est volontairement pas une zone d’annonce. Elle se dirait à chaque frappe des autres. Elle reste lisible en parcourant la page (3.2 : 5,9:1 en clair, 7:1 en sombre).
- Signalé à son auteur, dans des PR encore ouvertes : « Aller au message » (#620) met le message en vue sans y porter le focus (12.8), et le bouton de la citation ne dit pas son action ; les brouillons (#659) et les mentions récentes (#633, #644) n’appellent pas de remarque.

**27 décembre 2026** (`main` à 56d243b3, entre la 0.4.27 et la 0.4.28) : relecture des écrans arrivés depuis la 0.3.0, en deux parts.
- **Téléphone** : réponse d’un glissement (#963), taille du texte du système (#953, #1003), partage vers Alpaga sur Android (#962), invitation à une équipe (#1080), feuilles du canal, de l’équipe et d’un message, sondages (#701), rappels (#699), fichiers du canal (#698), signalement (#825), transfert (#616), couleur de peau des emojis (#792).
- **Bureau** : huit volets et 28 fenêtres, relevés par DESKTOP. Le détail est en commentaire de #30.
- **Neuf critères deviennent non conformes** : 5.3, 7.1, 7.5, 10.4, 10.11, 10.12, 11.1, 12.8 et 13.9. Une partie de ces défauts existait déjà et avait échappé aux relevés précédents, qui ne mesuraient ni le bas des fenêtres du téléphone ni les étiquettes masquées.
- **Deux critères passent « à vérifier »** : 4.11 et 4.13, depuis que l’app lit elle-même les vidéos et les sons (#779).
- **Pas examinés** : les onglets, le PARC, les appels, la Synthèse, et le retour par glissement sur l’iPhone (#1447), qui n’est pas encore dans `main`.

**28 décembre 2026** (`main` avec #1467, #1447 et #1552) : nouvelle mesure des critères corrigés depuis la veille.
- **Les neuf critères non conformes redeviennent conformes** : 5.3, 7.1, 7.5, 10.4, 10.11, 10.12, 11.1, 12.8 et 13.9. Leurs onze tickets sont fermés, comme #1485 (noms longs). La mesure a trouvé quelques textes encore coupés, corrigés eux aussi (#1552).
- **Trois critères deviennent non conformes** : 3.2, 4.11 et 10.7. La cause est la même, le lecteur de sons et de vidéos de WebKit, celui de l’app Mac (#1484). Sous Windows, le lecteur de Chromium est conforme.
- **Règle retenue pour un texte coupé par « … »** (10.4, 10.11, 10.12) : il est accepté si le texte entier se lit sans souris, sur le même écran ou un écran plus loin. Une infobulle seule ne suffit pas.
- **Ajouté** : le retour depuis le bord gauche sur l’iPhone (#1447), aux lignes 13.10 et 13.11.

**28 décembre 2026, lecteur des sons et des vidéos** (`main` avec #1484) : l’app a ses propres commandes de lecture, les mêmes partout.
- **Les trois derniers critères non conformes redeviennent conformes** : 3.2, 4.11 et 10.7.
- **Mesuré** sur un son et une vidéo, dans Chromium et WebKit, en clair et en sombre : contraste des textes, nom et focus de chaque commande au clavier, place des commandes dans une fenêtre de 1280 à 320 px. Au téléphone : cibles de 44 px, et texte à 200 % sur 320 px pour un son.
- **Pas essayé** : l’app construite, un vrai téléphone, un lecteur d’écran. Le critère 4.13 reste donc à vérifier avec un vrai lecteur d’écran.

C’est une **auto-évaluation** de l’équipe, pas un audit externe : elle sert à suivre les corrections et à préparer la [déclaration d’accessibilité](declaration.md). Les passages avec les lecteurs d’écran ([protocole](lecteurs-ecran.md)) la confirmeront ou la corrigeront.

## Résultat

| | Critères |
|---|---|
| Conformes (C) | 68 |
| Non conformes (NC) | 0 |
| Non applicables (NA) | 37 |
| À vérifier avec un vrai lecteur d’écran (AV) | 1 |

**Au moins 98 % des critères applicables sont conformes** (68 sur 69). Le 69e, 4.13, reste à vérifier avec un vrai lecteur d’écran. Tant qu’il ne l’est pas, il compte comme non acquis et Alpaga reste déclaré **partiellement conforme**. Jusqu’ici, le taux laissait de côté les critères à vérifier : 96 %, soit 65 sur 68.

Le taux suit la méthode du RGAA :
- un critère est conforme s’il l’est sur tous les écrans de l’échantillon où il s’applique ;
- un seul écran en échec suffit à le rendre non conforme ;
- il n’est non applicable que s’il l’est partout.

Aucune non-conformité connue. Les trois dernières (3.2, 4.11 et 10.7) venaient du lecteur natif de WebKit, dans l’app Mac ; il est remplacé (#1484).

Un critère redevient conforme quand tous ses tickets sont corrigés et que l’écran a été mesuré de nouveau. Le résultat reste à confirmer avec les lecteurs d’écran ([protocole](lecteurs-ecran.md)).

## Méthode

**Échantillon** : les écrans du ticket, sur le bureau et le téléphone.

| Bureau | Téléphone |
|---|---|
| Connexion | Connexion |
| Canal ouvert, avec la colonne et « Aller à… » | Canaux (liste) |
| Fil de discussion | Canal ouvert |
| Recherche | Fil de discussion |
| Paramètres : Notifications, Apparence, Mon compte | Recherche |
| Pièces jointes : envoi, réception, image en grand | Compte |
| | Pièces jointes : envoi, réception, image en grand |

Depuis le 27 décembre 2026, s’y ajoutent les volets et les fenêtres du bureau, et les feuilles et les fenêtres du téléphone, partage reçu et invitation compris.

**Relevés** :
- **Essais automatiques** de `e2e/`, sur le mode démo. Ils tournent dans Chromium, pour Windows et Android, et dans WebKit, pour le Mac et l’iPhone. Ils vérifient :
  - les noms et les rôles ;
  - les repères ;
  - l’ordre et la visibilité du focus ;
  - les fenêtres, menus et panneaux au clavier ;
  - les écrans du téléphone.
- **Relevé par script**, sur chaque écran de l’échantillon :
  - type de document, langue et titre ;
  - identifiants en double, références ARIA et éléments interactifs imbriqués ;
  - titres, repères et listes ;
  - images et champs de formulaire ;
  - liens des messages, espacement du texte (10.12), barre d’actions au survol et fenêtre de 320 px.
- **Contrastes** : relevé de DESIGN dans Chromium, en clair et en sombre, puis corrections (#30, #171). Depuis #315, les essais les mesurent aussi (`contrastesFaibles`) pour le tiroir des équipes, la barre du bas, le sélecteur d’emoji et les pastilles de réaction.
- **Cibles tactiles** : sans critère dans le RGAA 4.1. Mesurées dans #315 : la barre de mise en forme de la zone de saisie (28 × 32 px) et les catégories du sélecteur d’emoji (30 × 30) atteignent le minimum des WCAG 2.2 (24 × 24), mais restent sous les recommandations d’Apple (44 × 44 pt) et d’Android (48 × 48 dp) → #321. Depuis #369, au téléphone, la barre ne porte que « Aa », Emoji, Mention et « Envoyer », en 44 × 44 ; la mise en forme, que « Aa » ouvre, est dans une seconde rangée, de 44 px de haut et de 36 à 44 px de large.
- **Relevé du 27 décembre 2026, téléphone** : chaque écran, feuille et fenêtre atteignable en mode démo.
  - Structure, noms, étiquettes et contrastes : dans Chromium en clair et en sombre, dans WebKit en clair.
  - Texte à 200 % (police d’Android simulée), espacement du critère 10.12, largeur de 320 px et paysage : plus de trente écrans, dans Chromium seulement.
  - Clavier et focus visible : seize des nouveaux écrans, dans Chromium.
  - Défilement des fenêtres : un vrai toucher simulé dans Chromium, puis l’app dans le simulateur d’iPhone, pour « Apparence ».
- **Relevé du 28 décembre 2026**, par script : textes coupés, commandes hors de l’écran et lignes superposées, sur 32 écrans du téléphone et 29 du bureau, connexion et vérification de la session comprises.
  - Téléphone : 200 % (police d’Android simulée, Chromium), 320 px et espacement du texte (Chromium et WebKit).
  - Bureau : fenêtres équivalentes à 150 % et 200 %, 320 px et espacement du texte, dans Chromium et WebKit.
  - Défilement des fenêtres du téléphone : 18 fenêtres, sur un petit écran, en paysage et clavier ouvert (essai, `e2e/telephone/fenetres-defilent.spec.ts`).
  - Les autres critères corrigés s’appuient sur les essais ajoutés avec chaque correction.
- **Lecture du code**, pour ce que l’écran ne montre pas : gestion du focus, raccourcis, annonces, orientation.

**Limites** :
- Aucun lecteur d’écran n’a été utilisé : ce que l’on entend se vérifie avec le [protocole](lecteurs-ecran.md), à la recette.
- La vraie app n’a pas été mesurée, sauf le défilement de deux fenêtres et le retour depuis le bord, dans le simulateur d’iPhone : les relevés portent sur le build dans les moteurs de navigateur. Sont donc concernées WKWebView, WebView2 et la WebView d’Android.
- Aucun téléphone réel : la taille du texte choisie dans les réglages reste à essayer sur un iPhone et sur un Android.
- Le mode démo ne montre qu’un état par écran, avec des données fictives.
- Le code n’est pas passé au validateur du W3C (8.2) : seuls les points ci-dessus ont été vérifiés.

**Hors champ** : les contenus envoyés par les utilisateurs (messages, fichiers, images, liens), contenus de tiers. Hors champ aussi : la page de connexion de Tchap, ouverte dans le navigateur, et les services externes (visioconférence, La Suite numérique).

## Grille

### 1. Images

| Critère | Résultat | Constat |
|---|---|---|
| 1.1 Alternative des images porteuses d’information | C | Les images d’information ont un nom, par exemple « Lu par … » pour les lecteurs d’un message. Aucune `img` sans `alt`, aucun `role="img"` sans nom. |
| 1.2 Images de décoration ignorées | C | Avatars (`aria-hidden`), icônes SVG (`aria-hidden="true"`), images des salons (`alt=""`) : rien n’est exposé. |
| 1.3 Alternative pertinente | C | Les noms donnent l’information de l’image : personnes qui ont lu, état du canal porté par la rangée. Une image reçue a pour alternative son nom de fichier, seule information connue, et sa légende est écrite à côté (#210). C’est un contenu de tiers. |
| 1.4, 1.5 CAPTCHA | NA | Aucun CAPTCHA. |
| 1.6, 1.7 Description détaillée | NA | Aucune image complexe. |
| 1.8 Images texte | NA | Aucune image de texte. |
| 1.9 Légendes d’images | NA | Aucune image légendée. |

### 2. Cadres

| Critère | Résultat | Constat |
|---|---|---|
| 2.1, 2.2 Titre de cadre | NA | Aucun `iframe`. |

### 3. Couleurs

| Critère | Résultat | Constat |
|---|---|---|
| 3.1 Information pas seulement par la couleur | C | Les liens du texte des messages sont soulignés, au repos comme au survol, en clair comme en sombre : la couleur n’est pas seule. C’était déjà le style par défaut du navigateur ; #195 l’écrit dans le style d’Alpaga. Une version précédente de cette grille les disait distingués par leur seule couleur : c’était une erreur de constat. Le reste est conforme : rangée ouverte (filet, #171), onglet actif du téléphone (trait, #171), non-lus (gras et pastille chiffrée). → #180 |
| 3.2 Contraste du texte | C | Mesuré dans Chromium, en clair et en sombre, après corrections (#30, #171) : plus aucun texte sous 4,5:1. Les couleurs sont les mêmes dans WebKit. Depuis #315, les essais mesurent aussi, en clair et en sombre, le tiroir des équipes, la barre du bas, le sélecteur d’emoji et les pastilles de réaction : rien sous 4,5:1. Depuis #433, aussi les pièces jointes et l’image en grand. Le type en pastille d’un fichier (« PDF ») sort de la mesure : il répète la ligne du dessous et il est caché aux lecteurs d’écran. Il reste pâle en sombre (#434).<br>Lecteur des sons et des vidéos (#1484) : la durée est à 9,7:1 au moins, en clair et en sombre. Avant, celle du lecteur de WebKit était à environ 3:1. |
| 3.3 Contraste des composants et éléments graphiques | C | Bords des champs à 3:1 au moins (#171), focus de 3,4 à 5,6:1, icônes au-dessus de 3:1. |

### 4. Multimédia

| Critère | Résultat | Constat |
|---|---|---|
| 4.1 à 4.10, 4.12 | NA | L’interface n’a ni vidéo ni son à elle. Les médias envoyés par les utilisateurs sont des contenus de tiers ; ils ne se lancent que sur « Écouter » ou « Regarder ». Les sons des notifications sont ceux du système. |
| 4.11 Contrôle des médias | C | L’app lit elle-même les vidéos et les sons reçus (#779), avec ses propres commandes depuis #1484 : lecture et pause, position, son coupé ou non, et plein écran d’une vidéo, sauf sous Android.<br>Toutes s’utilisent au clavier et à la souris. Sur le curseur, ← et → font 5 secondes, Début et Fin vont aux deux bouts. Tab entre dans le lecteur et en ressort. Aucune commande ne disparaît quand la place manque, jusqu’à une fenêtre de 320 px.<br>Mesuré dans Chromium et WebKit ; pas essayé dans l’app construite ni sur un vrai téléphone. |
| 4.13 Médias et technologies d’assistance | AV | Le lecteur a un nom, « Vidéo … », « Son … » ou « Réécouter le message vocal ». Depuis #1484, chaque commande a le sien, donné par l’app, et le curseur dit « 7 secondes sur 1 minute ». Pendant la lecture, sa valeur ne change pas à chaque seconde. **À vérifier avec un vrai lecteur d’écran** : VoiceOver, NVDA et TalkBack ([protocole](lecteurs-ecran.md)). |

### 5. Tableaux

| Critère | Résultat | Constat |
|---|---|---|
| 5.3 Tableau de mise en forme | C | L’aperçu de la signature mail, dans « Mon compte », est un tableau de mise en page. Il se lit dans le bon ordre, et porte `role="presentation"` depuis #1473. |
| 5.8 Pas d’éléments de données dans un tableau de mise en forme | C | Le même tableau n’a ni titre, ni en-tête, ni résumé. |
| 5.1, 5.2, 5.4 à 5.7 | NA | Aucun tableau de données dans l’interface. Les tableaux écrits dans les messages sont des contenus de tiers, rendus avec leurs en-têtes (`th`). |

### 6. Liens

| Critère | Résultat | Constat |
|---|---|---|
| 6.1 Lien explicite | C | Liens d’évitement et liens de l’interface explicites par eux-mêmes. |
| 6.2 Lien avec intitulé | C | Aucun lien sans nom (essais automatiques). |

### 7. Scripts

| Critère | Résultat | Constat |
|---|---|---|
| 7.1 Compatibles avec les technologies d’assistance | C | La liste des résultats de « Aller à… » a un nom depuis #1472. Sur un message, « Enregistrer » et « Épingler au canal » ne disent plus un état contraire à leur nom (#1462).<br>Les fenêtres, menus, onglets, la liste « Aller à… » et le panneau de droite exposent rôle, nom et état. Depuis #344, la poignée du panneau de droite est un séparateur nommé (« Largeur du panneau »), relié au panneau qu’il règle (`aria-controls`), qui dit sa largeur et se règle aussi au clavier ; deux boutons, « Élargir le panneau » et « Rétrécir le panneau », la changent sans glisser (WCAG 2.2, critère 2.5.7) ; le menu « Mon compte » a un nom depuis #172. Sur le téléphone, depuis #197, chaque message a un bouton « Plus d’actions », lu après son texte par VoiceOver et TalkBack, qui ouvre la feuille « Actions du message » ; l’appui long reste le geste du doigt. Revus dans #315 : le tiroir des équipes est une fenêtre nommée, ouverte par un bouton qui dit son état ; le sélecteur d’emoji suit le modèle d’une liste de suggestions (`combobox` et `listbox`, emoji actif dit par `aria-activedescendant`, nombre trouvé annoncé) ; chaque pastille de réaction dit l’emoji, le nombre et « vous ». Notifications d’un canal (#303) : des `menuitemradio` dans le menu, au bureau ; des boutons radio dans la feuille, au téléphone, depuis #435. L’image en grand est une fenêtre nommée par le nom du fichier (#238). Relevé du 27 décembre, au téléphone : aucun contrôle sans nom dans les nouvelles feuilles et fenêtres. |
| 7.2 Alternative pertinente | NA | Aucun script n’a d’alternative. |
| 7.3 Contrôlables au clavier et au pointeur | C | Tout se fait au clavier sur le bureau. Depuis #172, ↓ et ↑ atteignent aussi les choix indisponibles d’un menu, sans s’y bloquer, et Tab ferme le menu d’une rangée de canal. Sur le téléphone, la barre d’actions est masquée, mais Tab atteint « Plus d’actions » sur chaque message : invisible jusque-là, le bouton se montre avec le focus et ouvre la même feuille que l’appui long (#197). Au clavier aussi, sur le bureau : le sélecteur d’emoji (flèches, Entrée, Échap) et « Réagir », qui rend le focus à son bouton (#315). Depuis #133, ↑ et ↓ passent d’un message à l’autre, dans le canal comme dans le fil. Au téléphone, répondre d’un glissement (#963) a son équivalent dans la feuille du message, « Répondre en citant ». |
| 7.4 Changement de contexte | C | Aucun changement de contexte sans action de l’utilisateur : choisir un serveur ou un thème ne fait rien d’autre. |
| 7.5 Messages de statut | C | Annoncés :<br>- « Chargement de vos salons… », au lancement (#1474) ;<br>- les recherches sans résultat et l’essai de notification (#1462) ;<br>- les messages qui arrivent (#155) ;<br>- les bandeaux (`role="status"`) ;<br>- les erreurs (`role="alert"`) ;<br>- le nombre de résultats d’une recherche, une fois la frappe posée (#174) ;<br>- les toasts (`role="status"`), dont l’enregistrement et la copie d’une pièce jointe (#238) ;<br>- depuis #452, les erreurs d’un fichier joint, trop volumineux à l’ajout ou refusé à l’envoi : une seule annonce par le toast, qui nomme les fichiers (essai `fichiers-refuses.spec.ts`). |

### 8. Éléments obligatoires

| Critère | Résultat | Constat |
|---|---|---|
| 8.1 Type de document | C | `<!doctype html>`. |
| 8.2 Code valide | C | Sur chaque écran : aucun identifiant en double, aucune référence ARIA cassée, aucun élément interactif dans un autre. Le validateur du W3C n’a pas été passé. |
| 8.3, 8.4 Langue par défaut | C | `lang="fr"`. |
| 8.5 Titre de page | C | « Alpaga ». |
| 8.6 Titre pertinent | C | Depuis #194, le titre dit l’écran affiché, puis « Alpaga » :<br>- sur le bureau, ce que montre la zone principale : « #général – Alpaga », « Fils de discussion – Alpaga » ;<br>- sur le téléphone, l’écran du dessus : « Canaux – Alpaga », « Fil de discussion – Alpaga » ;<br>- sans session : « Connexion – Alpaga », « Vérifiez cette session – Alpaga ».<br>Dans l’app de bureau, la fenêtre native reprend ce titre, que lisent la barre des tâches, Alt+Tab, le menu Fenêtre et les lecteurs d’écran (#206). |
| 8.7, 8.8 Changements de langue | NA | Interface en français seulement. Les messages en d’autres langues sont des contenus de tiers. |
| 8.9 Balises pas seulement pour la présentation | C | Titres, listes et citations des messages sont sémantiques. |
| 8.10 Sens de lecture | NA | Aucun texte de droite à gauche dans l’interface. Les noms, salons, objets et extraits venus des autres sont des contenus de tiers. Depuis #333, ceux qui contiennent des lettres d’une écriture de droite à gauche ou un caractère de contrôle du sens d’écriture sont isolés (`<bdi>`) : ils ne déplacent plus le texte d’Alpaga sur la même ligne. |

### 9. Structuration

| Critère | Résultat | Constat |
|---|---|---|
| 9.1 Titres | C | Depuis #170 :<br>- bureau : équipe en h2, sections en h3, canal en h1, panneau en h2 ;<br>- téléphone : un h1 par écran, sections en h2. |
| 9.2 Structure du document | C | Le bureau a ses repères : « Équipes » et « Canaux » en `nav`, le canal en `main` (un seul), le panneau en `aside`, et la barre du haut en `header` sur Mac. Depuis #194 :<br>- sur le téléphone, un seul `main` entoure les écrans empilés : seul celui du dessus est lisible, les onglets restent hors du `main` ;<br>- l’écran de connexion est un `main`, sur le bureau comme sur le téléphone. |
| 9.3 Listes | C | Depuis #194, les suites visuelles sont des listes (`role="list"` et `role="listitem"`), sans changer leur aspect :<br>- équipes, raccourcis et canaux de chaque section, sur le bureau et le téléphone ;<br>- messages, une liste par jour, après le séparateur du jour ;<br>- résultats de recherche, mentions, messages enregistrés, fils ;<br>- membres et invités ;<br>- groupes du Compte, sur le téléphone.<br>Les listes écrites dans les messages l’étaient déjà. |
| 9.4 Citations | C | Les citations des messages sont des `blockquote`. |

### 10. Présentation

| Critère | Résultat | Constat |
|---|---|---|
| 10.1 Feuilles de styles | C | Toute la présentation est en CSS. |
| 10.2 Contenu présent sans CSS | C | Aucune information portée par une image de fond ou un contenu généré : les icônes sont des SVG en ligne, les filets sont décoratifs et doublés par `aria-current`. |
| 10.3 Compréhensible sans CSS | C | L’ordre du document suit l’écran. |
| 10.4 Texte à 200 % | C | Bureau (⌘ + et Ctrl +, #161) : à 150 % et 200 %, « Envoyer » reste dans la zone de saisie (#1460), et les boutons des fenêtres et les sous-titres des volets se lisent en entier (#1461).<br>Téléphone : le texte suit le réglage du système, sur l’iPhone (#953) et sur Android (#1003), jusqu’à 200 %. À cette taille :<br>- les fenêtres longues défilent jusqu’en bas (#1467) ;<br>- les lignes des feuilles et « N réponses » se lisent en entier (#1469), comme les noms de canal là où on en choisit un (#1470) et les boutons (#1552).<br>Au bureau comme au téléphone, les noms longs de fichiers, de canaux et de personnes passent à la ligne (#1485). Restent coupés des aperçus dont le texte entier se lit un écran plus loin : extrait d’un message, carte d’un lien, dernière réponse d’un fil, nom d’équipe ou de canal dans une liste ou un en-tête.<br>À essayer aussi dans l’app construite, et sur de vrais téléphones. |
| 10.5 Couleurs de fond et de police | C | Couleurs de texte et de fond déclarées ensemble, par les variables du thème. Vérification partielle. |
| 10.6 Liens visibles | C | Les liens du texte des messages sont soulignés (voir 3.1). Les pastilles de personne et de canal se distinguent par leur fond et leur gras. |
| 10.7 Focus visible | C | Contour à chaque arrêt, en clair et en sombre, dans Chromium et WebKit (essais automatiques). Depuis #1484, aussi sur chaque commande du lecteur des sons et des vidéos, à 3,8:1 au moins. |
| 10.8 Contenus cachés | C | Depuis #170, les écrans recouverts du téléphone sont inertes. Les zones réservées aux lecteurs d’écran (`sr-only`) ont vocation à être lues. |
| 10.9, 10.10 Forme, taille ou position | C | Aucune information portée par la seule forme, taille ou position : l’état d’une rangée est aussi dans son nom. |
| 10.11 Pas de double défilement à 320 px | C | Aucun défilement horizontal, et aucune commande hors de l’écran. Corrigés : « Envoyer » (#1460), les boutons des fenêtres (#1461), le nom des thèmes et les noms de « Aller à… » (#1552) au bureau ; le bas des fenêtres longues (#1467) et les noms de canal (#1470) au téléphone.<br>Depuis #173, la colonne des canaux passe en tiroir dans une fenêtre très étroite. À 320 px, sur les écrans relevés alors, plus aucun contrôle ne sortait de l’écran, sans défilement horizontal, dans Chromium et WebKit (essai, #315). Le téléphone tient en 320 px. Sa barre de la zone de saisie aussi depuis #369 : avant, « Envoyer » y était écrasé, et sortait de l’écran dès qu’il manquait quelques pixels (essai, `e2e/telephone/barre-saisie.spec.ts`). |
| 10.12 Espacement du texte | C | Avec l’espacement du critère, rien ne se chevauche.<br>Au téléphone, les noms de canal se lisent en entier là où on en choisit un (#1470).<br>Au bureau, le sous-titre des volets « Brouillons » et « Enregistrés » passe à la ligne (#1552). Dans la colonne, quelques textes de plus passent en points de suspension, dont le sous-titre de l’équipe et un nom de message direct. Leur contenu reste dans l’en-tête du canal et dans le nom de la rangée. |
| 10.13 Contenus au survol ou au focus | C | La barre d’actions d’un message (164 × 36 px) recouvre la fin de sa première ligne. Depuis #196 :<br>- Échap la masque sans bouger le pointeur ni le focus ; elle revient quand le pointeur quitte le message ou que le focus bouge ;<br>- dans le fil ouvert, ou quand le focus est dans le message, Échap ne fait que ça : un second Échap ferme le fil ;<br>- une barre qui a le focus reste visible.<br>Elle reste affichée tant que le pointeur ou le focus est sur le message ou sur elle.<br>Depuis #245, l’adresse d’un lien qui prend le focus au clavier s’affiche dans une bulle en bas de la fenêtre. Échap la masque sans bouger le focus ; elle disparaît quand le focus quitte le lien.<br>Depuis #375, « qui a réagi » s’ouvre au survol et au focus d’une pastille de réaction. La bulle reste tant que le pointeur ou le focus est sur la pastille ou sur elle, et Échap la masque. |
| 10.14 Contenus en CSS atteignables | C | La barre d’actions apparaît aussi au focus (`:focus-within`), et chaque arrêt du focus est visible (essais). |

### 11. Formulaires

| Critère | Résultat | Constat |
|---|---|---|
| 11.1 Étiquette | C | Tous les champs ont un nom. Ceux qui n’ont pas d’étiquette visible ont un `title` qui la reprend (test 11.1.3), par exemple « Aller à… », les filtres et la recherche d’emoji, depuis #1471. Un essai refuse tout nouveau champ sans l’un ni l’autre (`etiquettes-champs.test.ts`). Les zones de saisie (canal, fil, modification) ont une étiquette masquée : depuis #196, un `title` la reprend, par exemple « Message dans #général » (test 11.1.3). |
| 11.2 Étiquette pertinente | C | « Message dans #canal », « Votre serveur Tchap », « Rechercher dans les messages »… |
| 11.3 Étiquettes cohérentes | C | Mêmes étiquettes pour les mêmes fonctions, sur le bureau et le téléphone. |
| 11.4 Étiquette accolée | C | Étiquettes visibles au-dessus des champs, à côté des cases. |
| 11.5 à 11.7 Regroupements et légendes | C | « Accès » de « Nouveau canal » en `fieldset` et `legend`, thème en `radiogroup` nommé. Les cases de Notifications sont nommées par la fenêtre. |
| 11.8 Listes de choix | C | Liste des serveurs Tchap de même nature, sans groupes à faire. |
| 11.9 Intitulé des boutons | C | Aucun bouton sans nom, et les noms suivent les intitulés visibles. |
| 11.10 Contrôle de saisie | C | Depuis #196, les champs obligatoires ont l’attribut `required` : nom d’un nouveau canal, nom dans les paramètres d’un canal ou d’une équipe, nom d’une section, lien d’un signet, clé de récupération. Les champs facultatifs le disent dans leur étiquette, « (facultatif) ». Les droits manquants sont expliqués. |
| 11.11 Suggestions de correction | C | Les seuls refus (droits manquants) disent quoi faire. |
| 11.12 Données modifiables ou récupérables | C | Un message envoyé se modifie, et sa suppression est confirmée dans une fenêtre d’alerte. |
| 11.13 Finalité des champs | NA | Aucun champ de l’échantillon ne recueille de données personnelles : la connexion se fait sur la page de Tchap. |

### 12. Navigation

| Critère | Résultat | Constat |
|---|---|---|
| 12.1 Deux systèmes de navigation | C | Colonne des canaux, « Aller à… » (⌘ K) et recherche. |
| 12.2 Menus à la même place | C | Colonne, en-tête et onglets du téléphone ne bougent pas. |
| 12.3, 12.4 Plan du site | NA | Pas de plan du site : 12.1 est rempli autrement. |
| 12.5 Recherche atteignable de façon identique | C | Bouton de l’en-tête du canal sur le bureau, onglet « Rechercher » sur le téléphone. |
| 12.6 Zones atteignables ou évitables | C | Repères nommés sur le bureau. Sur le téléphone : onglets en `nav`, écrans nommés, titres. |
| 12.7 Lien d’évitement | C | Liens d’évitement sur le bureau. Sur le téléphone, le contenu vient en premier et les onglets à la fin : il n’y a rien à éviter. |
| 12.8 Ordre de tabulation | C | Depuis « Enregistrés » et « Rappels », le focus va au message choisi (#1466).<br>Ordre cohérent sur le bureau (essais). Depuis #133, la liste des messages est un seul arrêt : le message choisi (le dernier, au départ), puis ses actions, et pas celles des autres messages. Avant, chaque message gardait ses boutons, même invisibles. Depuis #1920, la liste des canaux l’est aussi : le canal ouvert, puis ses options. Dans une fenêtre, Tab fait le tour de ses contrôles sans en sortir, y compris sur Mac avec « Navigation au clavier » coupée (#172). Depuis #386, après un choix de menu qui n’ouvre pas de fenêtre (« Copier le lien du canal », « Ranger dans »), le focus revient au bouton du menu, au lieu de tomber sur la page. Sur le téléphone, depuis #324, le focus entre dans le sélecteur d’emoji de la zone de saisie, et Échap le ferme (#320). L’image en grand garde le focus, et le rend à la vignette en se fermant (#238, essai de #433). Le tiroir des équipes, lui, prend le focus et le rend à son bouton (#315). Relevé du 27 décembre, au téléphone : aucune feuille ni fenêtre ne perd le focus, à l’ouverture comme à la fermeture. |
| 12.9 Pas de piège au clavier | C | Aucun piège (essais). |
| 12.10 Raccourcis d’une seule touche | C | Les seules touches seules (+, − et flèches) agissent dans le recadrage d’une photo, quand il a le focus. |
| 12.11 Contenus additionnels atteignables au clavier | C | Menus, listes et panneaux s’ouvrent et se parcourent au clavier (essais). |

### 13. Consultation

| Critère | Résultat | Constat |
|---|---|---|
| 13.1 Limites de temps | NA | Aucune limite de temps à l’écran. Les bandeaux qui disparaissent n’ont pas d’action. Un partage reçu d’Android et oublié plus d’une heure est effacé avant d’être proposé, et l’app le dit (#962). |
| 13.2 Nouvelle fenêtre | C | Le navigateur ne s’ouvre que sur une action de l’utilisateur : connexion, lien. |
| 13.3, 13.4 Documents bureautiques | NA | L’interface n’en propose pas. Les fichiers envoyés sont des contenus de tiers. |
| 13.5, 13.6 Contenus cryptiques | C | Les emojis des réactions sont des caractères Unicode, lus par leur nom. Le bouton dit aussi le nombre et l’état (`aria-pressed`). À confirmer avec les lecteurs d’écran. |
| 13.7 Flashs | NA | Aucun flash. |
| 13.8 Contenus en mouvement | C | Seul l’indicateur de chargement tourne. Les animations sont réduites quand le système le demande (#161). |
| 13.9 Orientation | C | Portrait et paysage, sur l’iPhone comme sur Android : l’app ne force aucune orientation. En paysage, les fenêtres défilent jusqu’en bas depuis #1467 (essai). |
| 13.10 Gestes complexes | C | Glisser un message vers la droite pour y répondre (#963) : « Répondre en citant », dans la feuille du message, fait la même chose. Depuis #277, un glissement vers la droite ouvre le tiroir des équipes, et un glissement vers la gauche le ferme. Les deux ont leur équivalent d’un seul toucher : le bouton « Équipes » de l’en-tête l’ouvre ; un toucher à côté, le choix d’une équipe ou « Retour » le ferment. Dans l’image en grand (#336), pincer zoome ; toucher deux fois fait de même, d’un seul doigt. Zoomée, l’image se déplace du doigt ; toucher deux fois pour revenir à l’image entière, puis deux fois sur un autre point, y mène aussi. La glisser vers le bas la ferme, comme « Fermer » et « Retour ». La glisser de côté passe à l’image voisine du canal, comme les deux boutons sous l’image (#2045). Le retour depuis le bord gauche, geste d’Alpaga sur l’iPhone (#1447) et du système sur Android, est doublé par « Retour ». |
| 13.11 Actions au pointeur annulables | C | Les boutons agissent au relâchement. L’appui long ouvre une feuille, que « Annuler » ferme. L’image en grand glissée vers le bas ne se ferme qu’au relâchement : ramenée avant, elle reste ouverte. Glissée de côté, elle ne laisse place à sa voisine qu’au relâchement aussi (#2045). De même, un message glissé ne lance la réponse qu’au relâchement : ramené avant, il ne se passe rien. Sur l’iPhone, l’écran glissé depuis le bord ne se ferme aussi qu’au relâchement (#1447). |
| 13.12 Mouvement de l’appareil | NA | Aucune fonction par mouvement. |
