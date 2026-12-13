# Déclaration d’accessibilité d’Alpaga : brouillon

> **Brouillon, non publié.**
> - Il suit le modèle officiel de la déclaration et reprend l’[auto-évaluation RGAA](audit-rgaa.md) du 13 décembre 2026.
> - Les passages entre crochets sont à compléter par la DNUM : contact, schéma pluriannuel, plan d’actions.
> - Avant de publier, mettre à jour le taux après les corrections en cours et le passage du [protocole des lecteurs d’écran](lecteurs-ecran.md).
> - La déclaration sera publiée sur le site d’Alpaga. L’état de conformité doit aussi figurer dans l’app, par exemple dans « À propos d’Alpaga ».

---

## Déclaration d’accessibilité

Les ministères sociaux s’engagent à rendre leurs services numériques accessibles, conformément à l’article 47 de la loi n° 2005-102 du 11 février 2005.

À cette fin, ils mettent en œuvre la stratégie et les actions suivantes :
- schéma pluriannuel de mise en accessibilité : [lien] ;
- plan d’actions [année] : [lien].

Cette déclaration d’accessibilité s’applique à **Alpaga**, l’application de messagerie Tchap des agents des ministères sociaux, dans sa version [0.2.0] :
- sur ordinateur : macOS et Windows ;
- sur téléphone : iPhone et Android.

## État de conformité

Alpaga est **partiellement conforme** avec le référentiel général d’amélioration de l’accessibilité (RGAA), version 4.1.2, en raison des non-conformités énumérées ci-dessous.

## Résultats des tests

L’auto-évaluation réalisée par l’équipe d’Alpaga en décembre 2026 révèle que **79 % des critères du RGAA version 4.1.2 sont respectés** :
- 50 critères conformes ;
- 13 non conformes ;
- 42 non applicables ;
- 1 critère encore à vérifier sur téléphone.

Le détail est dans la grille d’évaluation : [lien vers la grille].

## Contenus non accessibles

### Non-conformités

- Les liens écrits dans les messages ne se distinguent du texte que par leur couleur, trop proche de celle du texte (critères 3.1 et 10.6).
- Sur téléphone, les actions d’un message s’ouvrent seulement par un appui long : réagir, répondre, modifier, supprimer. Elles restent possibles avec VoiceOver et TalkBack (toucher deux fois et maintenir), mais rien ne signale qu’elles existent, et un clavier n’y accède pas (critères 7.1 et 7.3).
- Au clavier, quatre écarts dans les menus et les fenêtres (critères 7.1, 7.3 et 12.8) :
  - dans le menu d’une section, les flèches s’arrêtent sur un choix désactivé ;
  - le menu « Ranger » reste ouvert après Tab ;
  - le menu du compte n’a pas de nom ;
  - sur Mac, quand la navigation au clavier du système est coupée, Tab seul peut faire sortir d’une fenêtre ouverte.
- Le nombre de résultats d’une recherche n’est pas annoncé par les lecteurs d’écran (critère 7.5).
- Le titre de la fenêtre reste « Alpaga » quel que soit l’écran (critère 8.6).
- Sur téléphone et à la connexion, la zone principale de l’écran n’est pas balisée comme telle (critère 9.2).
- Les listes (canaux, équipes, messages, résultats, membres) ne sont pas balisées comme des listes : un lecteur d’écran n’en annonce pas le nombre d’éléments (critère 9.3).
- Dans une fenêtre très étroite (320 px), des contrôles sortent de l’écran sur ordinateur (critère 10.11).
- La barre d’actions qui apparaît au survol d’un message recouvre une partie du texte, et la touche Échap ne la masque pas (critère 10.13).
- La zone de saisie d’un message n’a pas d’étiquette visible, seulement un texte indicatif (critère 11.1).
- À la création d’un canal, le caractère obligatoire du nom n’est pas indiqué (critère 11.10).

### Dérogations pour charge disproportionnée

Aucune.

### Contenus non soumis à l’obligation d’accessibilité

- Les messages, fichiers, images, vidéos et liens envoyés par les utilisateurs : ce sont des contenus de tiers, que l’application affiche sans les produire.
- La page de connexion de Tchap, ouverte dans le navigateur, et les services externes ouverts depuis l’application (visioconférence, La Suite numérique) : ils relèvent de leurs éditeurs.

## Établissement de cette déclaration

Cette déclaration a été établie le [date de publication]. Elle a été mise à jour le [date].

### Technologies utilisées

- HTML, CSS, JavaScript (React, TypeScript), WAI-ARIA.
- Tauri, qui affiche l’interface dans le moteur web du système :
  - WebKit sur macOS et iPhone ;
  - WebView2 (Chromium) sur Windows ;
  - la WebView d’Android (Chromium).

### Environnement de test

- Moteurs Chromium et WebKit, sur ordinateur et en émulation de téléphone (iPhone, Android), dans le mode démo de l’application.
- [À compléter après le passage du protocole : VoiceOver sur macOS et sur iPhone, NVDA sur Windows, TalkBack sur Android, avec leurs versions.]

### Outils pour évaluer l’accessibilité

- Essais automatiques (Playwright) : noms et rôles, repères, ordre et visibilité du focus, fenêtres et menus au clavier.
- Relevés par script : contrastes, structure, listes, champs de formulaire, espacement du texte.
- Contrôle manuel du code et des écrans.

### Écrans vérifiés

- Ordinateur :
  - connexion ;
  - canal ouvert, avec la liste des canaux ;
  - fil de discussion ;
  - recherche ;
  - paramètres (notifications, apparence, compte).
- Téléphone :
  - connexion ;
  - liste des canaux ;
  - canal ouvert ;
  - fil de discussion ;
  - recherche ;
  - compte.

## Retour d’information et contact

Si vous n’arrivez pas à accéder à un contenu ou à un service, vous pouvez contacter le responsable d’Alpaga. Il vous orientera vers une alternative accessible, ou vous donnera le contenu sous une autre forme.

- Par courriel : [adresse de contact].
- Par le formulaire : [lien].

## Voies de recours

Cette procédure est à utiliser si vous avez signalé au responsable d’Alpaga un défaut d’accessibilité qui vous empêche d’accéder à un contenu ou à un service, sans obtenir de réponse satisfaisante.

Vous pouvez alors saisir le Défenseur des droits :
- par son formulaire en ligne [lien du modèle officiel] ;
- en contactant le délégué du Défenseur des droits de votre région [lien du modèle officiel] ;
- par courrier, gratuit et sans timbre : Défenseur des droits, Libre réponse 71120, 75342 Paris CEDEX 07.
