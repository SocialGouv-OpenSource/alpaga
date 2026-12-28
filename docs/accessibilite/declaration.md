# Déclaration d’accessibilité d’Alpaga : brouillon

> **Brouillon, non publié.**
> - Il suit le modèle officiel de la déclaration et reprend l’[auto-évaluation RGAA](audit-rgaa.md) du 28 décembre 2026 (#30).
> - Les passages entre crochets sont à compléter par la DNUM : contact, schéma pluriannuel, plan d’actions.
> - Avant de publier, vérifier le critère 4.13, essayer un texte agrandi sur de vrais téléphones, passer le [protocole des lecteurs d’écran](lecteurs-ecran.md), puis mettre le taux et l’état de conformité à jour.
> - La déclaration sera publiée sur le site d’Alpaga. L’état de conformité doit aussi figurer dans l’app, par exemple dans « À propos d’Alpaga ».

---

## Déclaration d’accessibilité

Les ministères sociaux s’engagent à rendre leurs services numériques accessibles, conformément à l’article 47 de la loi n° 2005-102 du 11 février 2005.

À cette fin, ils mettent en œuvre la stratégie et les actions suivantes :
- schéma pluriannuel de mise en accessibilité : [lien] ;
- plan d’actions [année] : [lien].

Cette déclaration d’accessibilité s’applique à **Alpaga**, l’application de messagerie Tchap des agents des ministères sociaux, dans sa version [0.4.29, une fois publiée] :
- sur ordinateur : macOS, Windows et Linux ;
- sur téléphone : iPhone et Android.

## État de conformité

Alpaga est **partiellement conforme** avec le référentiel général d’amélioration de l’accessibilité (RGAA), version 4.1.2 : un critère applicable (4.13) reste à vérifier avec un vrai lecteur d’écran.

## Résultats des tests

L’auto-évaluation réalisée par l’équipe d’Alpaga en décembre 2026 révèle qu’**au moins 98 % des critères applicables du RGAA version 4.1.2 sont respectés** (68 sur 69) :
- 68 critères conformes ;
- aucun non conforme ;
- 37 non applicables ;
- 1 critère encore à vérifier avec un vrai lecteur d’écran (4.13), compté comme non acquis.

Le détail est dans la grille d’évaluation : [lien vers la grille].

## Contenus non accessibles

### Non-conformités

Aucune connue à ce jour.

Un critère reste à vérifier : l’utilisation du lecteur de sons et de vidéos avec un lecteur d’écran (critère 4.13).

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

- Essais automatiques (Playwright) : noms et rôles, repères, ordre et visibilité du focus, fenêtres et menus au clavier, contrastes des composants revus.
- Relevés par script : contrastes, structure, listes, champs de formulaire, espacement du texte.
- Contrôle manuel du code et des écrans.

### Écrans vérifiés

- Ordinateur :
  - connexion ;
  - canal ouvert, avec la liste des canaux ;
  - fil de discussion ;
  - recherche ;
  - paramètres (notifications, apparence, compte) ;
  - pièces jointes : envoi, réception, image en grand ;
  - volets et fenêtres.
- Téléphone :
  - connexion ;
  - liste des canaux ;
  - canal ouvert ;
  - fil de discussion ;
  - recherche ;
  - compte ;
  - pièces jointes : envoi, réception, image en grand ;
  - feuilles et fenêtres, dont le partage vers Alpaga.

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
