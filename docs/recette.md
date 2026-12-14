# Recette avant chaque version

Elle se passe en deux temps (voir « Publier une version » dans le README) :

- **la partie automatique** en local, sur le commit de la version, avant de poser le tag : le tag lance les builds de toutes les plateformes, de 45 à 60 minutes ;
- **la partie à la main** avec les fichiers du brouillon et le build de TestFlight, avant de publier la version : ils n’existent qu’après le tag. Compter une demi-heure par plateforme.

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

Les parcours du bureau (#116) et du téléphone (#117) et la non-régression des bugs corrigés (#118), en mode démo, vérifient l’interface seule, sans le moteur Rust, Tchap ni la fenêtre native. Ils essaient aussi les nouveautés de l’interface : sélecteur d’emoji, codes `:nom:` et raccourcis comme `:)`, réactions, recherche, tiroir des équipes du téléphone. Sur le téléphone, ils ne remplacent pas un vrai appareil : clavier à l’écran, geste retour d’iOS, encoche. Pour ces nouveautés, la partie à la main ne garde donc que ce que le mode démo ne voit pas : Tchap, le clavier et le doigt.

Les essais du moteur (`cargo test`, #42) passent par un faux serveur Matrix, sans réseau. Ils couvrent la connexion par le lien de retour, son annulation, la reprise et la fin de la session, le jeton refusé, l’envoi, la modification et la suppression des messages, l’envoi après une coupure, la liste des salons et les sections, « Mes fils » et les accusés de lecture, les règles des bannières, les non-lus et la pastille. Ils ne voient ni Tchap, ni le système : trousseau, notifications, navigateur, réseau. Une case à la main où seule la logique du moteur est en jeu se passe donc sur une seule plateforme, au choix : elle porte la mention « une plateforme ».

Dans la CI, sous macOS (#260), les essais dans les navigateurs comparent aussi les vues principales à des captures de référence (#119) : canal et fils de discussion sur le bureau, liste des canaux et canal sur le téléphone, en clair et en sombre. Ils repèrent un changement de l’aspect de ces vues, voulu ou non, sans dire s’il est réussi : ils ne retirent aucune case de la partie manuelle.

## Ce qui reste à faire à la main

Après le tag, avant de publier : avec les fichiers du brouillon (`Alpaga-macOS.dmg`, `Alpaga-Windows-x64-setup.exe`, `Alpaga-Android.apk`) et le build de TestFlight. Le brouillon reste invisible du public tant qu’il n’est pas publié.

**Préparation.** Un compte Tchap de test, pas un compte personnel. Un second compte, pour les messages directs et les notifications. Tchap web ouvert avec le compte de test, pour voir les deux côtés.

Plateformes : **Mac**, **Windows**, **Linux** (Ubuntu LTS avec GNOME : paquet `.deb` et AppImage), **iPhone** (build de TestFlight), **Android** (`Alpaga-Android.apk`). Une case vaut pour chaque plateforme, sauf mention contraire.

### Installation

- [ ] Mac : le `.dmg` s’ouvre, et l’app se lance sans avertissement de macOS : elle est signée et notarisée (#274). Si le job `macos` du tag a prévenu qu’il manquait les secrets d’Apple, elle est signée « ad hoc » : « Ouvrir quand même » laisse alors la lancer.
- [ ] Windows : `Alpaga-Windows-x64-setup.exe` s’installe sans droits d’administrateur, après l’avertissement de SmartScreen.
- [ ] Linux : le paquet `.deb` s’installe avec `sudo apt install ./<fichier>.deb` ; l’AppImage, rendue exécutable (`chmod +x`), se lance.
- [ ] Android : `Alpaga-Android.apk`, téléchargé depuis le téléphone, s’installe après l’autorisation donnée au navigateur, puis « Installer quand même » si Play Protect le signale (#263).
- [ ] iPhone : le build de la version arrive dans TestFlight et s’installe.
- [ ] La version affichée dans « À propos d’Alpaga » (menu du compte) est celle du tag. Le bouton « Site » mène au site d’Alpaga, « Toutes les versions » à la page des versions de ce dépôt (#247).
- [ ] Installée par-dessus la version précédente, l’app reprend la session. Sur Mac, une seule demande d’accès au trousseau, puis plus rien au lancement suivant. Sur iPhone, depuis le build précédent de TestFlight : la session reprend, toujours vérifiée, car la base locale passe telle quelle dans le groupe d’apps (#124).

### Connexion

- [ ] La connexion ouvre la page de Tchap dans le navigateur, puis revient dans l’app.
- [ ] Une plateforme : annuler pendant l’attente du navigateur ramène à l’écran de connexion.
- [ ] Vérification de la session : par comparaison d’emojis avec un autre appareil, ou avec la clé de récupération. Dans Tchap web, la liste des appareils connectés montre alors la session d’Alpaga vérifiée (#325).
- [ ] Après une relance, la session reprend sans nouvelle connexion.
- [ ] Linux : la session est dans le trousseau du bureau (« Mots de passe et clés » sous GNOME) ; le lien de retour rouvre l’app installée par le `.deb` comme l’AppImage déjà lancée une fois.

### Messages

- [ ] Un message mis en forme (gras, liste, lien) arrive tel quel dans Tchap web, et un message de Tchap web arrive dans l’app.
- [ ] Réseau coupé, un message envoyé reste « en cours d’envoi » ; le réseau rétabli, il part sans relancer l’app, et les messages suivants aussi.
- [ ] Une réaction choisie dans le sélecteur (« Réagir » sur le bureau, « Plus de réactions » après un appui long sur le téléphone) et une réponse dans un fil apparaissent des deux côtés (#299).
- [ ] iPhone et Android, au doigt et avec le clavier du téléphone : le bouton Emoji ouvre le sélecteur, qui insère l’emoji touché ; `:pou` propose 👍 ; `:)` suivi d’une espace devient 🙂. Sur iPhone, après l’insertion, la barre de suggestions du clavier ne propose plus l’ancien mot (#298).
- [ ] Une image et un PDF envoyés depuis Tchap web, dans un canal chiffré puis dans un canal en clair : « Analyse antivirus… », puis l'image (avec sa légende) et la carte « PDF · taille ».
- [ ] Le fichier de test EICAR envoyé depuis Tchap web arrive en carte rouge « Bloqué par l'antivirus de Tchap », sans aperçu.
- [ ] Un lien web dans un message s’ouvre dans le navigateur du système.
- [ ] Un lien Tchap vers un canal dont on est membre s’ouvre dans l’app.
- [ ] « Nouveau message » trouve le second compte dans l’annuaire et ouvre la conversation.

### Fils

- [ ] Une plateforme : « Mes fils » montre un fil où l’on a répondu, même dans un canal pas encore ouvert sur l’appareil.
- [ ] Une réponse du second compte dans ce fil met le canal en gras et le fil en tête, avec « Nouvelles réponses ».
- [ ] Ouvrir le fil le marque comme lu, aussi dans Tchap web.

### Notifications

- [ ] Bureau, fenêtre fermée : un message direct du second compte affiche une bannière ; un clic ouvre la conversation ; la pastille de l’icône compte le message.
- [ ] Linux : la bannière joue le son du bureau ; l’icône de la zone de notification prend un point tant qu’un message attend.
- [ ] Mac et téléphone : à la première connexion, le système demande une fois l’autorisation d’afficher les notifications.
- [ ] Une plateforme : une mention dans un canal affiche une bannière ; un message ordinaire n’en affiche pas, sauf dans un canal réglé sur « tous les messages ».
- [ ] Téléphone, app ouverte : un message direct du second compte affiche une bannière.
- [ ] Android, app en arrière-plan, puis retirée des apps récentes : la notification « Alpaga reste connecté » reste affichée ; un message direct du second compte est signalé, et le toucher ouvre Alpaga (#205).
- [ ] iPhone, app en arrière-plan, sans l’avoir fermée d’un balayage vers le haut : un message direct reçu entre-temps est signalé au réveil suivant, choisi par iOS, de quelques minutes à plusieurs heures. Laisser le téléphone une demi-journée (#204).

### Apparence

- [ ] Thème clair, sombre et celui du système (menu du compte, Apparence) : textes lisibles, pas de couleur oubliée.
- [ ] Mascotte sur la page de connexion et dans les listes vides (Mentions, « Mes fils »), et icône de l’app à jour (Dock ou barre des tâches, écran d’accueil du téléphone).
- [ ] Bureau : le titre de la fenêtre nomme l’écran affiché, par exemple « #général – Alpaga », dans le menu Fenêtre du Mac et dans Alt+Tab sous Windows (#231).

### Téléphone

- [ ] Le bouton de l’équipe, à gauche de l’en-tête, ou un glissement du doigt vers la droite sur la liste des canaux, ouvre le tiroir des équipes ; choisir une équipe le referme (#269).
- [ ] Android : le bouton Retour ferme la page du dessus, puis met Alpaga en arrière-plan sans le quitter.

### Accessibilité

- [ ] Le protocole des [essais avec les lecteurs d’écran](accessibilite/lecteurs-ecran.md), sur chaque plateforme : VoiceOver sur Mac, NVDA sur Windows, VoiceOver sur iPhone, TalkBack sur Android. Compter trois quarts d’heure par plateforme, en plus du reste.

### Déconnexion

- [ ] La déconnexion ramène à l’écran de connexion ; après une relance, aucune session n’est reprise.
- [ ] Après une reconnexion, le thème choisi est gardé ; les messages enregistrés et les sections repliées de la barre latérale ne le sont pas (#147, #148).
- [ ] Dans Tchap web, l’appareil d’Alpaga a disparu de la liste des appareils connectés.
- [ ] Session d’Alpaga fermée depuis Tchap web (liste des appareils connectés) : Alpaga revient à l’écran de connexion, avec « Votre session a été fermée ». Après une relance, aucune session n’est reprise.

## Sans compte : le mode démo

Le bouton « Mode démo » de l’écran de connexion montre toute l’interface avec des données fictives, sans réseau. Il sert à vérifier vite l’affichage (thèmes, fenêtres, vue mobile avec `?mobile` dans un navigateur), mais ne remplace pas la recette avec un compte : il ne passe ni par le moteur Rust, ni par Tchap.
