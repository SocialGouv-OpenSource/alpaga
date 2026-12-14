# Recette avant chaque version

Elle se passe en deux temps (voir « Publier une version » dans le README) :

- **la partie automatique** en local, sur le commit de la version, avant de poser le tag : le tag lance un build Windows d’environ 25 minutes, que GitHub compte double, soit 45 à 60 minutes du quota de CI ;
- **la partie à la main** avec les installateurs du brouillon et les builds de test du téléphone, avant de publier la version : les installateurs Windows n’existent qu’après le tag. Compter une demi-heure par plateforme.

Copier la liste dans le ticket de la version, puis cocher. Une case qui échoue devient un ticket ; la version attend sa correction, ou part avec une limite écrite dans les notes de version.

## Ce qui est automatique

Sur le commit de la version, avant de poser le tag, en local :

```bash
npm run verifier
npm audit
cargo audit --file src-tauri/Cargo.lock
```

- [ ] `npm run verifier` : formatage, types et build de l’interface, tests de l’interface, essais dans Chromium et WebKit en mode démo (accessibilité, parcours du bureau et du téléphone, non-régression des bugs corrigés), clippy, tests du moteur. Playwright demande une fois par machine ses navigateurs : `npx playwright install --only-shell chromium webkit`.
- [ ] `npm audit` et `cargo audit` : aucune dépendance connue comme vulnérable, ou chaque vulnérabilité traitée. `cargo audit` s’installe une fois pour toutes : `cargo install cargo-audit --locked`.
- [ ] Dernier audit du lundi (workflow « Vérifications ») vert, ou vulnérabilités traitées.
- [ ] Workflow « Vérifications » vert sur le commit de main qui sera la version : tous les jobs lancés pour ce commit, sous Linux comme sur Mac, ont réussi.

Le workflow « Vérifications » tourne sur chaque PR et chaque commit de main. La version part donc d’un commit déjà vérifié sous Linux. Le build Windows du tag vérifie la construction dans un environnement propre, et l’audit tourne chaque lundi.

Les parcours du bureau (#116) et du téléphone (#117) et la non-régression des bugs corrigés (#118), en mode démo, vérifient l’interface seule, sans le moteur Rust, Tchap ni la fenêtre native. Sur le téléphone, ils ne remplacent pas un vrai appareil : clavier à l’écran, geste retour d’iOS, encoche. Ils ne retirent donc aucune case de la partie manuelle. À venir : les tests du moteur avec un faux serveur Matrix (#42), qui retireront des cases de la partie manuelle.

Dans la CI, sous macOS (#260), les essais dans les navigateurs comparent aussi les vues principales à des captures de référence (#119) : canal et fils de discussion sur le bureau, liste des canaux et canal sur le téléphone, en clair et en sombre. Ils repèrent un changement de l’aspect de ces vues, voulu ou non, sans dire s’il est réussi : ils ne retirent aucune case de la partie manuelle.

## Ce qui reste à faire à la main

Après le tag, avant de publier : avec les installateurs du brouillon (`Alpaga-macOS.dmg`, `Alpaga-Windows-x64-setup.exe`) et les builds de test du téléphone. Le brouillon reste invisible du public tant qu’il n’est pas publié.

**Préparation.** Un compte Tchap de test, pas un compte personnel. Un second compte, pour les messages directs et les notifications. Tchap web ouvert avec le compte de test, pour voir les deux côtés.

Plateformes : **Mac**, **Windows**, **Linux** (Ubuntu LTS avec GNOME : paquet `.deb` et AppImage), **iPhone** (build TestFlight), **Android** (APK de test, voir le README). Une case vaut pour chaque plateforme, sauf mention contraire.

### Installation

- [ ] Mac : le `.dmg` s’ouvre ; « Ouvrir quand même » laisse lancer l’app.
- [ ] Windows : `Alpaga-Windows-x64-setup.exe` s’installe sans droits d’administrateur, après l’avertissement de SmartScreen.
- [ ] Linux : le paquet `.deb` s’installe avec `sudo apt install ./<fichier>.deb` ; l’AppImage, rendue exécutable (`chmod +x`), se lance.
- [ ] La version affichée dans « À propos d’Alpaga » (menu du compte) est celle du tag.
- [ ] Installée par-dessus la version précédente, l’app reprend la session. Sur Mac, une seule demande d’accès au trousseau, puis plus rien au lancement suivant.

### Connexion

- [ ] La connexion ouvre la page de Tchap dans le navigateur, puis revient dans l’app.
- [ ] Annuler pendant l’attente du navigateur ramène à l’écran de connexion.
- [ ] Vérification de la session : par comparaison d’emojis avec un autre appareil, ou avec la clé de récupération.
- [ ] Après une relance, la session reprend sans nouvelle connexion.
- [ ] Linux : la session est dans le trousseau du bureau (« Mots de passe et clés » sous GNOME) ; le lien de retour rouvre l’app installée par le `.deb` comme l’AppImage déjà lancée une fois.

### Messages

- [ ] Un message mis en forme (gras, liste, lien) arrive tel quel dans Tchap web, et un message de Tchap web arrive dans l’app.
- [ ] Réseau coupé, un message envoyé reste « en cours d’envoi » ; le réseau rétabli, il part sans relancer l’app, et les messages suivants aussi.
- [ ] Une réaction et une réponse dans un fil apparaissent des deux côtés.
- [ ] Une image et un PDF envoyés depuis Tchap web, dans un canal chiffré puis dans un canal en clair : « Analyse antivirus… », puis l'image (avec sa légende) et la carte « PDF · taille ».
- [ ] Le fichier de test EICAR envoyé depuis Tchap web arrive en carte rouge « Bloqué par l'antivirus de Tchap », sans aperçu.
- [ ] Une image s'ouvre en grand au clic ; Échap, « Fermer » ou un clic sur le fond la referment, et le focus revient sur la vignette.
- [ ] « Copier l'image » sur une photo de plusieurs Mo, puis la coller dans Aperçu (Fichier > Nouveau depuis le presse-papiers) ou dans un document.
- [ ] « Télécharger » le même PDF deux fois : « nom.pdf », puis « nom (1).pdf » dans Téléchargements ; « Afficher dans le dossier » montre le second.
- [ ] Le fichier enregistré est marqué comme venu d’Internet. Sur Mac, `xattr -p com.apple.quarantine` suivi du chemin du fichier donne une valeur, et non « No such xattr ». Sous Windows, ses Propriétés montrent « Ce fichier provient d’un autre ordinateur ». Aucun job de la CI ne le vérifie : elle ne lance les essais du moteur ni sur Mac ni sous Windows.
- [ ] Le trombone ouvre le choix du Finder ; un PDF et une photo envoyés dans un salon chiffré s'ouvrent dans Tchap web, la photo à la bonne taille.
- [ ] Un fichier glissé depuis le Finder sur la conversation, puis une capture d'écran collée (⌘V), se joignent au message ; un fichier lâché sur la liste des canaux ne remplace pas l'app.
- [ ] Une vidéo de plus de 20 Mio reste en rouge, « Trop volumineux », et ne part pas.
- [ ] Une photo prise au téléphone, avec sa position, envoyée depuis Alpaga : téléchargée depuis Tchap web, elle est à l'endroit, et ses informations (sur Mac, Aperçu > Outils > Afficher l'inspecteur) ne montrent ni position ni appareil (#365).
- [ ] Un fichier SVG arrive dans Tchap web en fichier à télécharger, pas en image.
- [ ] Un lien web dans un message s’ouvre dans le navigateur du système.
- [ ] Un lien Tchap vers un canal dont on est membre s’ouvre dans l’app.
- [ ] « Nouveau message » trouve le second compte dans l’annuaire et ouvre la conversation.

### Fils

- [ ] « Mes fils » montre un fil où l’on a répondu, même dans un canal pas encore ouvert sur l’appareil.
- [ ] Une réponse du second compte dans ce fil met le canal en gras et le fil en tête, avec « Nouvelles réponses ».
- [ ] Ouvrir le fil le marque comme lu, aussi dans Tchap web.

### Notifications

- [ ] Bureau, fenêtre fermée : un message direct du second compte affiche une bannière ; un clic ouvre la conversation ; la pastille de l’icône compte le message.
- [ ] Linux : la bannière joue le son du bureau ; l’icône de la zone de notification prend un point tant qu’un message attend.
- [ ] Mac et téléphone : à la première connexion, le système demande une fois l’autorisation d’afficher les notifications.
- [ ] Une mention dans un canal affiche une bannière ; un message ordinaire n’en affiche pas, sauf dans un canal réglé sur « tous les messages ».
- [ ] Téléphone, app ouverte : un message direct du second compte affiche une bannière. App fermée, aucune notification tant que le push n’est pas livré (#54).

### Apparence

- [ ] Thème clair, sombre et celui du système (menu du compte, Apparence) : textes lisibles, pas de couleur oubliée.
- [ ] Mascotte sur la page de connexion, et icône de l’app à jour (Dock ou barre des tâches, écran d’accueil du téléphone).

### Accessibilité

- [ ] Le protocole des [essais avec les lecteurs d’écran](accessibilite/lecteurs-ecran.md), sur chaque plateforme : VoiceOver sur Mac, NVDA sur Windows, VoiceOver sur iPhone, TalkBack sur Android. Compter trois quarts d’heure par plateforme, en plus du reste.

### Déconnexion

- [ ] La déconnexion ramène à l’écran de connexion ; après une relance, aucune session n’est reprise.
- [ ] Dans Tchap web, l’appareil d’Alpaga a disparu de la liste des appareils connectés.
- [ ] Session d’Alpaga fermée depuis Tchap web (liste des appareils connectés) : Alpaga revient à l’écran de connexion, avec « Votre session a été fermée ». Après une relance, aucune session n’est reprise.

## Sans compte : le mode démo

Le bouton « Mode démo » de l’écran de connexion montre toute l’interface avec des données fictives, sans réseau. Il sert à vérifier vite l’affichage (thèmes, fenêtres, vue mobile avec `?mobile` dans un navigateur), mais ne remplace pas la recette avec un compte : il ne passe ni par le moteur Rust, ni par Tchap.
