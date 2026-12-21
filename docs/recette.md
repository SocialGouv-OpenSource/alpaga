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

Les essais du moteur (`cargo test`, #42) passent par un faux serveur Matrix, sans réseau. Ils couvrent la connexion par le lien de retour, son annulation, la reprise et la fin de la session, le jeton refusé, la clé de récupération (#316), le nombre de réponses des fils (#288), les non-lus et la dernière position lue (#366), l’envoi, la modification et la suppression des messages, l’envoi après une coupure, la liste des salons et les sections, « Mes fils » et les accusés de lecture, les règles des bannières, les non-lus et la pastille. Ils ne voient ni Tchap, ni le système : trousseau, notifications, navigateur, réseau. Une case à la main où seule la logique du moteur est en jeu se passe donc sur une seule plateforme, au choix : elle porte la mention « une plateforme ».

Dans la CI, sous Linux (#418), les essais dans les navigateurs comparent aussi les vues principales à des captures de référence (#119) : canal, fils de discussion et fenêtre « Notifications de #canal » sur le bureau, liste des canaux et canal sur le téléphone, en clair et en sombre. Ils repèrent un changement de l’aspect de ces vues, voulu ou non, sans dire s’il est réussi : ils ne retirent aucune case de la partie manuelle.

## Ce qui reste à faire à la main

Après le tag, avant de publier : avec les fichiers du brouillon (`Alpaga-macOS.dmg`, `Alpaga-Windows-x64-setup.exe`, `Alpaga-Linux-x64.deb`, `Alpaga-Linux-x64.AppImage`, `Alpaga-Android.apk`) et le build de TestFlight. Le brouillon reste invisible du public tant qu’il n’est pas publié.

**Préparation.** Un compte Tchap de test, pas un compte personnel. Un second compte, pour les messages directs et les notifications. Tchap web ouvert avec le compte de test, pour voir les deux côtés.

Plateformes : **Mac**, **Windows**, **Linux** (Ubuntu LTS avec GNOME : `Alpaga-Linux-x64.deb` et `Alpaga-Linux-x64.AppImage`), **iPhone** (build de TestFlight), **Android** (`Alpaga-Android.apk`). Une case vaut pour chaque plateforme, sauf mention contraire.

### Installation

- [ ] Mac : le `.dmg` s’ouvre, et l’app se lance sans avertissement de macOS : elle est signée et notarisée (#274). Si le job `macos` du tag a prévenu qu’il manquait les secrets d’Apple, elle est signée « ad hoc » : « Ouvrir quand même » laisse alors la lancer.
- [ ] Windows : `Alpaga-Windows-x64-setup.exe` s’installe sans droits d’administrateur, après l’avertissement de SmartScreen.
- [ ] Windows, mise à jour automatique (#713) : depuis la version précédente installée, « Installer et redémarrer » ferme Alpaga, et la nouvelle version revient seule en moins d’une minute, sans fenêtre « Failed to kill Alpaga ». Si l’installateur échoue malgré tout, l’ancienne version revient à la fermeture de sa fenêtre.
- [ ] Windows, après cette mise à jour (#747) : dans l’Explorateur, `%TEMP%` ne contient plus de dossier `Alpaga-<version>-updater-…`, au plus tard après un second lancement d’Alpaga. Le journal dit combien de dossiers temporaires ont été supprimés.
- [ ] Linux : le paquet `.deb` s’installe avec `sudo apt install ./<fichier>.deb` ; l’AppImage, rendue exécutable (`chmod +x`), se lance.
- [ ] Android, sur un vrai téléphone 64 bits, pas l’émulateur : `Alpaga-Android.apk`, téléchargé depuis le téléphone, s’installe après l’autorisation donnée au navigateur, puis « Installer quand même » si Play Protect le signale (#263). Il est signé par la clé de l’utilisateur : l’empreinte SHA-256 du certificat, dans le résumé du job `android` du tag, est celle de cette clé. Elle restera la même à chaque version, qui s’installera ainsi par-dessus la précédente.
- [ ] iPhone : le build de la version arrive dans TestFlight et s’installe.
- [ ] La version affichée dans « À propos d’Alpaga » (menu du compte) est celle du tag. Le bouton « Site » mène au site d’Alpaga, « Toutes les versions » à la page des versions de ce dépôt (#247).
- [ ] Installée par-dessus la version précédente, l’app reprend la session. Sur Mac, une seule demande d’accès au trousseau, puis plus rien au lancement suivant. Sur iPhone, depuis le build précédent de TestFlight : la session reprend, toujours vérifiée, car la base locale passe telle quelle dans le groupe d’apps (#124).

### Connexion

- [ ] La connexion ouvre la page de Tchap dans le navigateur, puis revient dans l’app.
- [ ] Une plateforme : annuler pendant l’attente du navigateur ramène à l’écran de connexion.
- [ ] Vérification de la session : par comparaison d’emojis avec un autre appareil, ou avec la clé de récupération. Dans Tchap web, la liste des appareils connectés montre alors la session d’Alpaga vérifiée (#325).
- [ ] Après une relance, la session reprend sans nouvelle connexion.
- [ ] Une plateforme : l’écran « Vérifiez cette session » ouvert, fermer la session d’Alpaga depuis Tchap web (liste des appareils connectés). Alpaga revient à l’écran de connexion et y reste ; à la connexion suivante, la clé de récupération est de nouveau demandée (#338).
- [ ] Linux, avec l’AppImage : la connexion ouvre la page de Tchap dans le navigateur par défaut (#501).
- [ ] Bureau, une plateforme : sur l’écran « Connexion en cours », « Copier le lien », puis le lien collé dans un navigateur mène à la page de Tchap, et la connexion revient dans l’app (#501).
- [ ] Linux : la session est dans le trousseau du bureau (« Mots de passe et clés » sous GNOME) ; le lien de retour rouvre l’app installée par le `.deb` comme l’AppImage déjà lancée une fois.
- [ ] Linux sans trousseau (bureau léger, WSL) : à l’ouverture, l’écran de connexion explique pourquoi la session ne sera pas gardée et comment y remédier, dans un encadré d’information gris avec une icône « i », pas dans le cadre rouge des erreurs (#589).
- [ ] Bureau, première connexion (#676) : après la vérification de la session, l’accueil s’ouvre (« Étape 1 sur 3 »). Suivant, Précédent, Passer et Échap marchent au clavier ; le focus va au titre de chaque écran. Au lancement suivant, il ne revient pas ; « Découvrir Alpaga », dans le menu du compte, le rouvre. En clair et en sombre.

### Messages

- [ ] Linux, X11 avec un pilote NVIDIA : taper plus de 250 caractères dans la zone de saisie d’un canal, puis effacer, sans que la fenêtre gèle (#759).
- [ ] Un message mis en forme (gras, liste, lien) arrive tel quel dans Tchap web, et un message de Tchap web arrive dans l’app.
- [ ] Une plateforme : depuis Tchap web, le second compte nomme un canal d’un seul caractère invisible (par exemple U+200B) et prend un nom d’affichage fait d’espaces. La liste des salons, l’en-tête et le titre de la fenêtre disent « Canal sans nom » ; ses messages portent le nom tiré de son identifiant (#381). Son message direct à deux, lui, porte ce même nom dans la liste, l’en-tête et la bannière, et un groupe nommé de blancs reste « Conversation sans nom » (#436).
- [ ] « Nouveau canal », puis « Nouvelle section », avec un nom fait seulement d’espaces ou de caractères invisibles (U+200B, U+2800…). Le message « Ce nom ne contient aucun caractère visible » s’affiche sous le champ, et le bouton reste grisé ; une lettre le débloque (#437).
- [ ] Réseau coupé, un message envoyé reste « en cours d’envoi » ; le réseau rétabli, il part sans relancer l’app, et les messages suivants aussi.
- [ ] Une réaction choisie dans le sélecteur (« Réagir » sur le bureau, « Plus de réactions » après un appui long sur le téléphone) et une réponse dans un fil apparaissent des deux côtés (#299).
- [ ] iPhone et Android, au doigt et avec le clavier du téléphone : le bouton Emoji ouvre le sélecteur, qui insère l’emoji touché ; `:pou` propose 👍 ; `:)` suivi d’une espace devient 🙂. Sur iPhone, après l’insertion, la barre de suggestions du clavier ne propose plus l’ancien mot (#298). `:thumbsup:` devient 👍 même quand le clavier corrige le mot, et l’emoji proposé par le clavier pendant un code prend sa place, sans deux-points en trop (#227).
- [ ] Un message commencé dans un canal, et un autre dans un fil, sans les envoyer : après avoir quitté l’app (retirée des apps récentes sur le téléphone) puis l’avoir rouverte, chacun est toujours dans sa zone de saisie. Envoyé, il n’y revient plus.
- [ ] Une image et un PDF envoyés depuis Tchap web, dans un canal chiffré puis dans un canal en clair : « Analyse antivirus… », puis l'image (avec sa légende) et la carte « PDF · taille ».
- [ ] Sons et vidéos (#779) : depuis Tchap sur le téléphone, le second compte envoie un message vocal, puis une courte vidéo. Dans Alpaga, après « Analyse antivirus… », « Écouter » lit le message vocal dans la conversation (lecture, pause, avancée, au clavier aussi), et « Regarder » la vidéo. Mac : si le message vocal ne se lit pas, la carte dit « Format illisible ici » et « Télécharger » reste possible. Aucun fichier n’apparaît dans Téléchargements ni dans le dossier temporaire.
- [ ] Fichiers du canal (#671) : dans un canal de test chiffré où le second compte a envoyé une image et un PDF il y a quelques jours, « Fichiers du canal » les liste, les plus récents d’abord, avec « Fichiers envoyés depuis le … » ou « Tout l’historique… ». « Chercher plus loin » remonte. Images / Documents filtrent. L’image s’ouvre en grand, le PDF se télécharge. Refermer puis rouvrir le panneau : la liste est là tout de suite.
- [ ] Téléphone, fichiers du canal (#698) : toucher le nom du canal, puis « Fichiers du canal » ouvre le panneau en plein écran. Le PDF s’enregistre dans Téléchargements (Android) ou se partage ; le bouton de retour ramène au canal.
- [ ] Le fichier de test EICAR envoyé depuis Tchap web arrive en carte rouge « Bloqué par l'antivirus de Tchap », sans aperçu.
- [ ] Une image s'ouvre en grand au clic ; Échap, « Fermer » ou un clic sur le fond la referment, et le focus revient sur la vignette.
- [ ] Téléphone : une photo de plusieurs Mo touchée s'ouvre en grand. Pincer, puis toucher deux fois, zooment sur le point touché, et l'image reste nette ; zoomée, elle suit le doigt sans laisser de vide au bord. Glissée vers le bas, ou par le Retour d'Android, elle se referme ; un petit glissement la remet en place. Un appui long sur l'image n'ouvre aucun menu du système, et le geste suivant marche encore.
- [ ] Téléphone, thème clair : image ouverte en grand, l'heure et les icônes de la barre d'état (et, sur Android, celles de la barre de navigation) sont claires sur le noir. Image fermée, elles redeviennent foncées, et la page n'a pas changé de thème entre-temps (#336).
- [ ] « Copier l'image » sur une photo de plusieurs Mo, puis la coller dans Aperçu (Fichier > Nouveau depuis le presse-papiers) ou dans un document.
- [ ] « Télécharger » le même PDF deux fois : « nom.pdf », puis « nom (1).pdf » dans Téléchargements ; « Afficher dans le dossier » montre le second.
- [ ] Le fichier enregistré est marqué comme venu d’Internet. Sur Mac, `xattr -p com.apple.quarantine` suivi du chemin du fichier donne une valeur, et non « No such xattr ». Sous Windows, ses Propriétés montrent « Ce fichier provient d’un autre ordinateur ». Aucun job de la CI ne le vérifie : elle ne lance les essais du moteur ni sur Mac ni sous Windows.
- [ ] Le trombone ouvre le choix du Finder ; un PDF et une photo envoyés dans un salon chiffré s'ouvrent dans Tchap web, la photo à la bonne taille.
- [ ] Un fichier glissé depuis le Finder sur la conversation, puis une capture d'écran collée (⌘V), se joignent au message ; un fichier lâché sur la liste des canaux ne remplace pas l'app.
- [ ] Une vidéo de plus de 20 Mio reste en rouge, « Trop volumineux », et ne part pas.
- [ ] Une photo prise au téléphone, avec sa position, envoyée depuis Alpaga : téléchargée depuis Tchap web, elle est à l'endroit, et ses informations (sur Mac, Aperçu > Outils > Afficher l'inspecteur) ne montrent ni position ni appareil (#365).
- [ ] Une photo brute (DNG) jointe avec un PDF : le PDF part, puis une seule question, « Envoyer ce fichier quand même ? », avec le nom du fichier. VoiceOver l’annonce comme une alerte, et le focus est sur « Ne pas l’envoyer ». Échap : rien ne part, la photo reste jointe, et le focus revient à la zone de saisie. « Envoyer quand même » : elle part (#450).
- [ ] Un fichier SVG arrive dans Tchap web en fichier à télécharger, pas en image.
- [ ] Un lien web dans un message s’ouvre dans le navigateur du système.
- [ ] Bureau : un lien glissé depuis le navigateur et lâché sur la liste des messages s’ouvre dans le navigateur ; la fenêtre d’Alpaga ne change pas (#364).
- [ ] Téléphone : un lien dont le texte ne montre pas le site (« cliquez ici ») affiche le site et l’adresse complète avant de s’ouvrir ; un appui long sur un lien montre son adresse sans l’ouvrir (#245).
- [ ] Un lien Tchap vers un canal dont on est membre s’ouvre dans l’app.
- [ ] « Nouveau message » trouve le second compte dans l’annuaire et ouvre la conversation.
- [ ] Mention dans la zone de saisie (#552) : choisir le second compte dans la liste des mentions. Son nom apparaît dans une étiquette violette, qui suit le texte quand on écrit avant, qu’on passe à la ligne ou que la zone défile. Effacer une lettre du nom : l’étiquette disparaît. Même chose en modifiant un message, et au téléphone.
- [ ] Bureau, fiche d’une personne (#503) : un clic sur le nom ou l’avatar du second compte, dans un message, ouvre sa fiche : photo, nom et adresse e-mail. Le bouton de copie met l’adresse dans le presse-papiers ; « Envoyer un message » ouvre la conversation avec lui. Échap ferme la fiche et rend le focus au nom.
- [ ] Téléphone, fiche d’une personne (#531) : toucher le nom ou l’avatar du second compte, dans un message, ouvre une feuille avec sa photo, son nom et son adresse e-mail. Le bouton de copie met l’adresse dans le presse-papiers ; « Envoyer un message » ferme la feuille et ouvre la conversation ; « Fermer » la ferme. Un appui long sur le nom ouvre toujours les actions du message. VoiceOver et TalkBack annoncent le nom comme un bouton.
- [ ] Bureau : un canal de test au nom écrit en arabe, où le second compte écrit. La ligne « Début de #… », le titre de la fenêtre et la bannière restent dans l’ordre, et la date d’un résultat de recherche reste à droite du nom (#333, #334, #360).
- [ ] Une plateforme : un message enregistré sur l’ordinateur apparaît dans « Enregistrés » sur le téléphone, et inversement (#26).
- [ ] Qui a réagi : au survol d’une réaction (bureau) ou à l’appui long (téléphone), le second compte est nommé, et « vous » quand on a réagi aussi.
- [ ] Transférer (#616) : « Transférer… » sur un message du second compte, dans un canal de test ; chercher la conversation avec lui et Entrée. Le message y arrive tel quel, de notre part, sur Tchap web aussi, sans notification de mention. Une image d’un canal chiffré : un canal non chiffré est grisé (« Non chiffré ») et refusé.
- [ ] Sondages (#627) : le second compte crée dans Tchap web un sondage à votes visibles. Alpaga montre la question, les réponses et les votes. Voter, puis changer de réponse : Tchap web compte un seul vote, le dernier. Un sondage à votes masqués ne montre que « résultats à la clôture ». Clos dans Tchap web : « Sondage clos », la réponse gagnante en gras, plus de vote possible.
- [ ] Créer un sondage (#637) : au bureau, « Créer un sondage » dans la zone de saisie ; question, trois réponses, votes visibles à la clôture. Tchap web le montre, et le second compte y vote. « Clore le sondage » puis « Confirmer la clôture » : Tchap web le montre clos, avec les résultats.
- [ ] Qui écrit (#605) : le second compte, dans Tchap web, écrit sans envoyer dans un canal ouvert dans Alpaga : « … écrit… » s’affiche sous la zone de saisie (au téléphone, juste au-dessus), puis disparaît quand il envoie ou efface. Dans l’autre sens, Tchap web montre qu’Alpaga écrit, et plus rien après l’envoi. « Signaler quand j’écris » décoché (Apparence) : Tchap web ne voit plus rien, mais Alpaga montre toujours le second compte qui écrit.
- [ ] Quitter un canal (#604) : dans un canal de test sur invitation, « Quitter le canal… » (menu du canal ou clic droit ; au téléphone, feuille du canal) demande confirmation et dit qu’il faudra une invitation pour revenir. Seul administrateur du canal, l’avertissement le dit. Après « Quitter le canal », il sort de la liste, sur Tchap web aussi ; le bureau ouvre un autre canal, le téléphone revient à la liste. Annuler ou Échap ne change rien.

### Fils

- [ ] Une plateforme, « Fils de discussion » (#517) : ouvrir un canal, remonter jusqu’à un fil ancien où l’on a répondu, puis aller dans un autre canal. Dans « Fils de discussion », cliquer ce fil : il s’ouvre. Revenir à « Fils de discussion » : le fil est toujours dans la liste, sans « Nouvelles réponses » s’il vient d’être lu. Même essai avec « Tous les fils » et un fil où l’on n’a pas participé.
- [ ] Une plateforme : « Mes fils » montre un fil où l’on a répondu, même dans un canal pas encore ouvert sur l’appareil.
- [ ] Une plateforme, compteur de « Fils de discussion » (#515) : Alpaga fermé, le second compte répond dans un fil que vous avez lancé et jamais ouvert. À l’ouverture d’Alpaga, sans ouvrir ce canal, la pastille de « Fils de discussion » compte ce fil une fois la recherche finie ; elle ne monte pas quand on ouvre ensuite les canaux un à un, y compris avec « Tous les fils » affiché.
- [ ] Une réponse du second compte dans ce fil met le canal en gras et le fil en tête, avec « Nouvelles réponses ».
- [ ] Ouvrir le fil le marque comme lu, aussi dans Tchap web.
- [ ] Bureau, recherche dans l’index (#672) : au premier lancement de cette version, la note du panneau de recherche dit « Indexation de l’historique en cours », puis, quelques minutes plus tard, « Recherche dans l’index de cet appareil ». Un mot d’un message d’il y a plusieurs semaines, dans un canal chiffré jamais ouvert pendant la séance, le trouve ; un clic l’ouvre à sa place. « reunion » trouve aussi « réunion ».
- [ ] Windows, index de recherche (#736) : après la mise à jour, la note du panneau de recherche dit « Index de l’historique indisponible sur cet appareil ». Le journal ne contient plus de ligne « Recreating the search index », et le dossier `recherche` de la base locale n’existe plus. Un message reçu pendant la séance se retrouve par la recherche.
- [ ] Bureau : le panneau de droite (fil, recherche, membres) s’ouvre plus large ; son bord gauche se glisse à la souris, et au clavier (Tab, puis ← et →) ; la largeur est gardée après une relance (#344).
- [ ] Bureau, au clavier : Maj + Tab depuis la zone de saisie va au dernier message ; ↑ et ↓ passent d’un message à l’autre ; Tab entre dans ses actions ; Échap revient à la zone de saisie (#133).

### Nouveaux messages

- [ ] Bureau : un canal lu sur Tchap web jusqu’à un message, puis trois messages du second compte. En ouvrant le canal, une ligne « Nouveaux messages » précède le premier des trois ; elle reste jusqu’à ce qu’on quitte le canal, et n’est plus là à la visite suivante (#358).
- [ ] Un canal ouvert, puis Alpaga mis en arrière-plan (téléphone), sa fenêtre fermée ou Alpaga quitté (bureau) : sur Tchap web, la position lue du compte est au dernier message, et à la réouverture, la ligne « Nouveaux messages » ne revient pas au-dessus de messages déjà vus (#390).
- [ ] Bureau : en lisant plus haut dans un canal, un message du second compte fait apparaître « ↓ 1 nouveau message » au-dessus de la zone de saisie ; le bouton ramène en bas (#358).
- [ ] Bureau : clic droit sur un canal, « Marquer comme non lu ». Il passe en gras et le reste tant qu’on y est, même si un message arrive. En sortir puis y revenir le rend lu, comme « Marquer comme lu » ; Tchap web montre la même marque (#498).
- [ ] Bureau : sur un message au milieu d’un canal, « Plus d’actions » puis « Marquer comme non lu » (ou ⌥ clic sur le message). La ligne « Nouveaux messages » apparaît au-dessus de lui, et le canal passe en gras. En sortir puis y revenir : la ligne est au même endroit, et le canal redevient lu ; à la visite suivante, plus de ligne. Dans Tchap web, noter ce que montre le canal juste après la marque (#741).
- [ ] Bureau : dans un canal de test, taper « / » : la liste des 9 commandes s’ouvre. Essayer chacune : « /me salue » s’affiche « * Votre nom salue », ici et dans Tchap web ; « /msg @personne bonjour » ouvre la conversation directe et y envoie « bonjour » ; « /join », « /leave » (avec confirmation), « /mute », « /invite », « /header », « /dnd » et « /shrug » font ce que dit leur aide. « /inconnue » ne part pas et le texte reste (#742).
- [ ] Liste des salons : un canal non lu montre son nombre de messages non lus dans une pastille grise, et une mention garde la pastille rouge. Une réponse de fil seule ne compte pas dans ce nombre (#358) et ne met pas le canal en gras, même dans une conversation privée : ouvrir le canal le marque comme lu, le fil reste dans « Fils de discussion » (#502). Les canaux lus passent en retrait, au téléphone comme au bureau (#410).
- [ ] Téléphone : un canal mis en sourdine (Notifications : Aucune) reste en retrait, sans gras ni nombre, même avec des messages non lus ; seules ses mentions gardent la pastille rouge (#410).
- [ ] Téléphone, liste des salons (#491) : une mention du second compte dans un canal non lu remplace la pastille grise par la rouge, avec le nombre des mentions. Trois messages du second compte dans une conversation privée, puis dans une conversation à plusieurs : la pastille rouge dit 3, sans mention.
- [ ] Téléphone, tiroir des équipes (#491) : la pastille d’une équipe donne le total des mentions de ses canaux ; sans mention, un point tant qu’un de ses canaux est non lu.
- [ ] iPhone, notifications autorisées (#491) : une mention et deux messages privés du second compte, puis Alpaga mis en arrière-plan : l’icône de l’app porte 3. Un message ordinaire de canal n’y change rien. Tout lu (aussi depuis Tchap web, au retour dans Alpaga), le nombre disparaît ; après une déconnexion aussi.
- [ ] Android (#491) : un message privé du second compte, Alpaga en arrière-plan : la notification s’affiche, et l’icône prend la pastille du lanceur (point ou nombre, selon le téléphone).
- [ ] Android, notifications retirées quand le salon est lu (#491) : Alpaga en arrière-plan, le second compte envoie deux messages privés, puis une mention dans un canal : trois notifications. Lire la conversation privée dans Tchap web : ses deux notifications disparaissent en quelques secondes, celle du canal reste, la pastille du lanceur aussi. Lire le canal dans Tchap web : la dernière notification part, et la pastille avec elle. Refaire l’essai Alpaga retiré des apps récentes, puis en lisant dans Alpaga sur le téléphone, ouvert par son icône et non par la notification.
- [ ] Android, même sujet : conversation ouverte dans Tchap web, le second compte y écrit ; la notification du téléphone s’affiche puis disparaît en quelques secondes. Une conversation lue à moitié dans Tchap web (un nouveau message arrive ensuite) garde ses notifications. Processus d’Alpaga arrêté en gardant ses notifications affichées (`adb shell am crash fr.gouv.social.alpaga` ; « Forcer l’arrêt » ne convient pas, il les retire), lire le salon dans Tchap web, rouvrir Alpaga par son icône : la notification restée affichée disparaît. Se déconnecter avec des notifications affichées : elles disparaissent toutes.
- [ ] Mac et Windows, avec les installateurs de la version : la pastille de l’icône (Dock, barre des menus, barre des tâches) suit les non-lus sans se figer. Elle monte à l’arrivée d’un message du second compte, et baisse quand on le lit, aussi dans Tchap web. Après une déconnexion, elle revient à zéro et ne réapparaît pas (#372).
- [ ] Bureau : après une mise en veille d’une demi-heure, un message du second compte apparaît dans la liste et dans le canal ouvert, sans relancer Alpaga (#253).
- [ ] Bureau, sortie de veille (#700) : capot fermé dix minutes, le second compte envoie une mention et un message direct. Capot rouvert, le bandeau « Sortie de veille : mise à jour des messages… » apparaît puis disparaît en quelques secondes, et les deux messages ont leur bannière. Avec plus de trois messages, une dernière bannière dit combien d’autres attendent.
- [ ] Bureau, nouveau réseau (#700) : passer du Wi-Fi au partage de connexion du téléphone. En moins de 10 s, le bandeau « Nouveau réseau : mise à jour des messages… » passe, et un message du second compte arrive sans relancer Alpaga.
- [ ] Tout marquer comme lu (#606) : avec plusieurs canaux non lus dans une équipe, « Tout marquer comme lu… » (menu de l’équipe ; au téléphone, options de l’équipe) donne leur nombre, puis les fait passer en lus, sur Tchap web aussi. Les fils non lus et les messages directs gardent leur pastille. Même chose depuis le menu d’une section personnelle. Sans canal non lu, la fenêtre le dit.
- [ ] Bureau, canal suivant au clavier (#648) : ⌥ ↓ et ⌥ ↑ (Alt sous Windows et Linux) ouvrent le canal suivant et précédent de la liste, en bouclant ; avec Maj, le prochain non lu, en sautant les canaux lus. Dans la zone de saisie avec du texte, ⌥ ↑ déplace le curseur et ne change pas de canal.

### Notifications

- [ ] Bureau, fenêtre fermée : un message direct du second compte affiche une bannière ; un clic ouvre la conversation ; la pastille de l’icône compte le message.
- [ ] Bureau, liste des salons (#491) : trois messages du second compte dans une conversation privée, puis dans une conversation à plusieurs : la pastille rouge de la conversation dit 3, sans mention, et la pastille de l’icône compte ces messages. Une mention dans un canal non lu remplace sa pastille grise par la rouge ; dans la colonne des équipes, la pastille de son équipe donne le total des mentions de ses canaux.
- [ ] Bureau, liste des salons (#491) : régler un canal sur « Tous les messages », puis le second compte y écrit deux messages sans mention : la pastille du canal reste grise et dit 2, la pastille de son équipe et celle de l’icône ne comptent pas ces messages ; une mention la fait passer au rouge. Dans Tchap web, marquer comme non lue une conversation privée déjà lue : dans Alpaga, elle passe en gras avec un point, sans nombre, et la pastille de l’icône ne change pas.
- [ ] Bureau : un message ordinaire du second compte dans un canal, sans mention, met un point. Mac : « • » sur l’icône du Dock, et l’alpaga à point dans la barre des menus, clair comme sombre. Windows : un point sur le bouton de la barre des tâches. Le point disparaît quand tout est lu. Avec le réglage « mentions et messages privés », rien ne s’affiche pour ces messages, comme avant.
- [ ] Bureau, ouverture de session (#778) : dans « Apparence », la case « Ouvrir Alpaga à l’ouverture de session » est décochée au départ. Cochée, puis session fermée et rouverte (ou ordinateur redémarré) : Alpaga s’ouvre seul, sans fenêtre, avec son icône dans la barre des menus (Mac) ou près de l’horloge (Windows) ; un clic sur l’icône, ou sur le Dock, ouvre la fenêtre ; une bannière arrive pour un message direct. Mac : Alpaga figure dans Réglages Système, Général, Ouverture. Décochée : il ne s’ouvre plus seul.
- [ ] Linux : la bannière joue le son du bureau ; l’icône de la zone de notification prend un point tant qu’un message attend.
- [ ] Mac et téléphone : à la première connexion, le système demande une fois l’autorisation d’afficher les notifications.
- [ ] Une plateforme : une mention dans un canal affiche une bannière ; un message ordinaire n’en affiche pas, sauf dans un canal réglé sur « tous les messages ».
- [ ] Une plateforme : dans le menu du canal, ses notifications. « Tous les messages » : un message ordinaire du second compte affiche une bannière ; « Mentions et mots-clés » : seulement une mention ; « Aucune » : rien. Le choix se retrouve dans Tchap web (#24).
- [ ] Bureau, mots-clés (#785) : « Mon compte », « Notifications », ajouter un mot rare. Tchap web le montre dans ses mots-clés. Un message du second compte qui contient ce mot, dans un canal sans mention, affiche une bannière dans Alpaga et notifie dans Tchap. Le retirer : il disparaît aussi de Tchap web, et le même message ne prévient plus.
- [ ] Bureau, fenêtre « Notifications de #canal » (#500) : « Préférences de notification… » du menu du canal, ou clic droit sur un canal de la liste puis « Notifications… », sans l’ouvrir. Chaque niveau a son explication ; un choix est enregistré aussitôt, et se retrouve dans le menu du canal et dans Tchap web. « Aucune : mettre en sourdine » met le canal en retrait dans la liste, avec la cloche barrée. Pour un message direct, la fenêtre parle de conversation. La note du bas dit l’état de l’ordinateur ; notifications coupées dans « Notifications », elle passe en alerte et « Les rétablir… » y ramène. Réseau coupé : le choix revient à sa valeur d’avant et l’erreur s’affiche dans la fenêtre.
- [ ] Ignorer @room (#500) : dans la fenêtre « Notifications de #canal » d’un canal sans réglage, cocher « Ignorer les mentions de tout le canal (@room) ». Le second compte y écrit un message avec @room : pas de bannière, pas de pastille rouge, le canal passe seulement en non lu ; le même message dans un autre canal prévient comme une mention. Un message avec @room et votre nom prévient comme une mention. Dans Tchap web, le @room ignoré n’est pas surligné. Passer le canal en « Tous les messages » puis revenir à « Par défaut » : la case reste cochée. En sourdine, la case est inactive (« Sans objet ») ; la sourdine levée, elle est décochée. Message direct : pas de case.
- [ ] Événements du canal (#500) : dans un canal réglé sur « Tous les messages », lu jusqu’au bout, le second compte change le nom puis le sujet, un troisième compte rejoint le canal puis le quitte. Les lignes d’arrivée et de départ s’affichent dans la conversation ; aucune bannière, la rangée ne passe pas en gras, l’icône de l’app ne change pas. Un message ordinaire, ensuite, notifie comme avant.
- [ ] Téléphone, app ouverte : un message direct du second compte affiche une bannière.
- [ ] Téléphone, feuille « Notifications » d’un canal (#500) : titre du canal, puis « Notifications ». La feuille « Notifications de #canal » montre les quatre niveaux, « Par défaut » avec « Mentions et mots-clés » dessous, « Aucune (sourdine) » avec « Ni notification ni non-lu ». Toucher « Tous les messages » : la coche s’y déplace, la feuille reste ouverte, et le choix se retrouve dans Tchap web. « Aucune (sourdine) » : après « Fermer », le canal passe en retrait dans la liste, avec sa cloche barrée. Dans un message direct, « Par défaut » dit « Tous les messages ».
- [ ] Téléphone, même feuille (#500) : la rangée « Notifications de ce téléphone » dit « Activées » et ouvre la fenêtre « Notifications ». Y décocher « Me prévenir des messages qui me concernent », puis rouvrir la feuille : la rangée dit « Coupées », en couleur d’alerte, avec une cloche barrée. En mode avion, un choix de niveau revient à celui d’avant, et la feuille affiche « Réglage des notifications impossible : … Votre choix précédent est conservé. » ; aucun message bref ne s’affiche en plus, même après « Fermer ».
- [ ] Téléphone, même feuille, « Ignorer les mentions @room » (#500) : dans un canal sans réglage, toucher l’interrupteur, qui s’allume ; la feuille reste ouverte. Le second compte écrit un message avec @room : pas de bannière ni de pastille rouge, le canal passe seulement en non lu. La case du bureau et Tchap web montrent le même réglage. « Aucune (sourdine) » : l’interrupteur s’éteint et s’estompe, avec « Sans objet : le canal est en sourdine » ; le toucher ne change rien. Message direct : pas d’interrupteur. En mode avion, il revient à son état d’avant et la feuille affiche « Réglage de @room impossible ».
- [ ] Android, app en arrière-plan, puis retirée des apps récentes : la notification « Alpaga reste connecté » reste affichée ; un message direct du second compte est signalé, et le toucher ouvre Alpaga (#205).
- [ ] iPhone, app en arrière-plan, sans l’avoir fermée d’un balayage vers le haut : un message direct reçu entre-temps est signalé au réveil suivant, choisi par iOS, de quelques minutes à plusieurs heures. Laisser le téléphone une demi-journée (#204).

### Apparence

- [ ] Thème clair, sombre et celui du système (menu du compte, Apparence) : textes lisibles, pas de couleur oubliée.
- [ ] Mascotte sur la page de connexion et dans les listes vides (Mentions, « Mes fils »), et icône de l’app à jour (Dock ou barre des tâches, écran d’accueil du téléphone).
- [ ] Bureau : le titre de la fenêtre nomme l’écran affiché, par exemple « #général – Alpaga », dans le menu Fenêtre du Mac et dans Alt+Tab sous Windows (#231).
- [ ] Bureau, la fenêtre garde sa place (#777) : déplacée et redimensionnée, puis Alpaga quitté et relancé, elle rouvre au même endroit et à la même taille. De même agrandie, et en plein écran sur Mac. Fermée (Alpaga reste dans la barre des menus) puis Alpaga quitté, elle s’ouvre quand même au lancement suivant. Après une mise à jour automatique, elle revient à sa place. Avec un second écran débranché depuis, elle s’ouvre sur l’écran principal.
- [ ] Mac, la barre des menus (#636) : tout est en français. « À propos d’Alpaga » et « Réglages… » (⌘ ,) ouvrent leur fenêtre ; ⌘ H masque Alpaga ; ⌘ Q le quitte. Édition : copier, coller et annuler marchent dans la zone de saisie ; ⌘ K et ⌘ F ouvrent « Aller à… » une seule fois. Présentation : ⌘ =, ⌘ − et ⌘ 0 changent la taille du texte d’un seul cran ; plein écran. Fenêtre : ⌘ W ferme la fenêtre sans quitter, ⌘ M la réduit. Aide : le guide s’ouvre dans le navigateur ; « Raccourcis clavier » (⌘ /) ouvre la liste et la referme, une seule fois par frappe. Windows et Linux : Ctrl , ouvre « Apparence ».

### Téléphone

- [ ] Aperçus de liens (#582) : un message envoyé depuis Element ou Tchap web avec un lien qui a un aperçu montre sa carte sous le texte : titre et description sur deux lignes au plus, puis le site. Le bouton de la carte, assez grand pour le doigt, ouvre le lien dans le navigateur ; un appui long sur la carte ouvre les actions du message.
- [ ] Aperçu retiré (#628) : écrire un lien, attendre sa carte, cliquer le × (bulle « Retirer l’aperçu : il ne partira pas avec le message »). « Remettre l’aperçu de … » prend sa place et la fait revenir ; effacer le lien le fait disparaître. Envoyé sans carte, le message part sans aperçu.
- [ ] Connexion perdue (#572) : Alpaga ouvert, passer en mode avion. Au bout d’environ 15 s, un bandeau jaune « Connexion au serveur Tchap perdue… » apparaît en haut de la liste des canaux, et sous l’en-tête d’un canal ouvert. VoiceOver et TalkBack l’annoncent. Le réseau revenu, il disparaît.
- [ ] Marquer comme non lu (#537) : appui long sur un canal lu de la liste, puis « Marquer comme non lu » : il passe en gras avec un point, ici et dans Tchap web. Sur un canal non lu, l’entrée dit « Marquer comme lu », et le canal perd sa pastille. Même chose depuis le titre d’un canal ouvert ; il ne se relit qu’en le quittant puis en y revenant.
- [ ] Le bouton de l’équipe, à gauche de l’en-tête, ou un glissement du doigt vers la droite sur la liste des canaux, ouvre le tiroir des équipes ; choisir une équipe le referme (#269).
- [ ] Android : le bouton Retour ferme la page du dessus, puis met Alpaga en arrière-plan sans le quitter.
- [ ] Les boutons de la zone de saisie, répartis sur sa largeur, et les catégories du sélecteur d’emoji se touchent sans erreur (#321).
- [ ] iPhone, clavier ouvert : la recherche du sélecteur de la feuille d’actions (appui long, « Plus de réactions ») montre une rangée de plus, sans vide en bas (#304).
- [ ] iPhone réglé en français : les menus dessinés par le système sont en français, dont le choix du trombone (« Photothèque », « Prendre une photo », « Choisir un fichier »), l’appareil photo et le menu Copier-Coller (#382).
- [ ] iPhone, après #469 : « Partager », sur une image ouverte en grand, ouvre la feuille de partage d’iOS ; « Enregistrer l’image » l’ajoute à Photos, après l’autorisation demandée. Sur la carte d’un PDF, « Partager » puis « Enregistrer dans Fichiers » le range sous son nom. Sur iPad, la feuille s’ouvre en bulle au milieu de l’écran (#336).
- [ ] Android 10 et plus : « Enregistrer dans Téléchargements », sur une image puis sur un PDF, les range dans Téléchargements ; le message donne le nom gardé (« nom (1).pdf » la seconde fois). « Partager » ouvre la feuille d’Android, et l’app choisie (Gmail, Drive…) reçoit le fichier sous son nom (#336).
- [ ] Un fichier bloqué par l’antivirus n’a ni « Partager » ni « Enregistrer dans Téléchargements », ni sur sa carte, ni dans les actions de son message (#336).
- [ ] Aucune copie ne reste. Android, de retour dans Alpaga après un partage, puis après un enregistrement dans Téléchargements : le dossier des copies est vide (`adb shell run-as fr.gouv.social.alpaga ls cache/partage`). iPhone, la feuille de partage fermée : `Library/Caches` du conteneur de l’app (`xcrun simctl get_app_container booted fr.gouv.social.alpaga data`) n’a plus de dossier `partage` rempli (#336).
- [ ] Android, une fois l’appareil photo proposé à l’envoi (#336) : une photo prise puis envoyée, une autre retirée de la zone de saisie, puis une prise annulée. Ensuite, `adb shell ls /sdcard/Android/data/fr.gouv.social.alpaga/files/Pictures` ne montre aucun fichier (#383).

### Accessibilité

- [ ] Le protocole des [essais avec les lecteurs d’écran](accessibilite/lecteurs-ecran.md), sur chaque plateforme : VoiceOver sur Mac, NVDA sur Windows, VoiceOver sur iPhone, TalkBack sur Android. Compter trois quarts d’heure par plateforme, en plus du reste.
- [ ] Raccourcis clavier (#651) : ⌘ / (Ctrl / sous Windows et Linux) ouvre la liste, et la referme ; aussi depuis le menu du compte. Les touches affichées sont celles du système ; chaque raccourci de la liste marche.

### Déconnexion

- [ ] La déconnexion ramène à l’écran de connexion ; après une relance, aucune session n’est reprise.
- [ ] Après une reconnexion, le thème choisi est gardé, et les messages enregistrés reviennent, puisqu’ils sont dans le compte ; les sections repliées de la barre latérale ne sont pas gardées (#148, #26).
- [ ] Dans Tchap web, l’appareil d’Alpaga a disparu de la liste des appareils connectés.
- [ ] Session d’Alpaga fermée depuis Tchap web (liste des appareils connectés) : Alpaga revient à l’écran de connexion, avec « Votre session a été fermée ». Après une relance, aucune session n’est reprise.
- [ ] Bureau : le journal (Mac : `~/Library/Logs/fr.gouv.social.alpaga/alpaga.log`) note « synchronisation : en marche » après la connexion. Après la déconnexion, il ne contient plus que la ligne de fin de session, et `alpaga.1.log` n’existe plus.

## Sans compte : le mode démo

Le bouton « Mode démo » de l’écran de connexion montre toute l’interface avec des données fictives, sans réseau. Il sert à vérifier vite l’affichage (thèmes, fenêtres, vue mobile avec `?mobile` dans un navigateur), mais ne remplace pas la recette avec un compte : il ne passe ni par le moteur Rust, ni par Tchap.
