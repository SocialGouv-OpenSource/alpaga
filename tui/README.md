# Alpaga dans le terminal

`alpaga-tui` est Alpaga dans le terminal (#635). Il tourne sur le moteur Rust de l'app, sans Tauri ni WebKit : sous Linux, il n'exige ni GTK ni WebKit.

Ce qu'il fait :
- connexion à Tchap par le navigateur ;
- liste des canaux par équipe, avec les non-lus et les mentions ;
- lecture d'un canal et de ses fils, envoi de messages, avec des mentions ;
- clé de récupération, ou vérification par emojis depuis un autre appareil.

## L'installer

Il faut :

- un Mac Apple Silicon, sous macOS 11 ou plus récent ;
- ou Linux x86-64, avec glibc 2.34 ou plus récente et `libdbus-1` : Ubuntu 22.04 ou Debian 12 au minimum. Si `libdbus-1.so.3` manque : `sudo apt install libdbus-1-3`.

Dans un terminal, pour l'installer ou le mettre à jour (`alpaga-tui --version` donne le numéro installé) :

```bash
curl -fsSL https://raw.githubusercontent.com/SocialGouv-OpenSource/alpaga/main/tui/installer.sh | sh
```

Le script prend le binaire de la dernière version publiée et le met dans `~/.local/bin`, ou dans le dossier donné par `ALPAGA_TUI_DOSSIER`. Le relancer met alpaga-tui à jour. Le binaire n'est pas signé, mais téléchargé ainsi, il se lance sans l'avertissement de macOS, que déclencherait un téléchargement par le navigateur.

### Quand une version plus récente est publiée

Au lancement, une fois par jour au plus, alpaga-tui demande à GitHub le numéro de la dernière version, à la même adresse que l'app de bureau. Si elle est plus récente que la vôtre, une ligne le dit dans la liste des canaux, et la commande ci-dessus s'affiche dans le terminal quand vous quittez. Rien ne s'installe tout seul. Laissé ouvert plusieurs jours, alpaga-tui ne redemande rien avant d'être relancé. Juste après une version, tant que son binaire n'est pas encore en ligne, la commande installe la précédente, et le dit.

La demande ne contient ni votre compte, ni votre numéro de version ; comme pour toute visite, GitHub voit l'adresse IP de votre réseau. Sans réseau, ou si la demande échoue, rien ne s'affiche.

`alpaga-tui --sans-recherche-de-version` s'en passe pour un lancement. Pour toujours, ajoutez à votre `~/.zshrc` ou `~/.bashrc` :

```bash
alias alpaga-tui='alpaga-tui --sans-recherche-de-version'
```

### Un binaire plus récent que la dernière version

Pour un binaire de `main`, plus récent que la dernière version, lancez le workflow « TUI » à la demande. Une fois le lancement fini, téléchargez le binaire, gardé 30 jours :

```bash
gh workflow run tui.yml --ref main
gh run list --workflow tui.yml --branch main --event workflow_dispatch --limit 1
gh run download <numéro du lancement> -n alpaga-tui-macos   # ou alpaga-tui-linux
chmod +x alpaga-tui
```

Celui du Mac n'est construit que si le Mac qui sert aux builds est libre ; le résumé du lancement le dit. Il est aussi construit chaque nuit : pour le prendre, remplacez `workflow_dispatch` par `schedule`.

## La première connexion

1. Lancez `alpaga-tui` dans un terminal (ou `./alpaga-tui`, pour un binaire de `main`).
2. Choisissez votre serveur Tchap avec ↑ et ↓, puis appuyez sur Entrée. La page de connexion de Tchap s'ouvre dans votre navigateur. Si elle ne s'ouvre pas, copiez le lien affiché dans votre navigateur.
3. Connectez-vous comme d'habitude.
4. À la fin, si la page du serveur demande de continuer, cliquez sur « Continuer ». Le navigateur affiche « Connexion reçue, vous pouvez revenir au terminal » : revenez au terminal.
   - En secours, si la TUI n'a rien reçu, collez-y le lien de retour, qui commence par `fr.gouv.social.alpaga://`. Sous Linux, `./alpaga-tui installer-lien` peut aussi le faire passer à la TUI ouverte.
5. La TUI est un **nouvel appareil** de votre compte, à part de l'app de bureau. Pour lire l'historique chiffré, déverrouillez-la avec votre clé de récupération, tapée ou collée, puis Entrée. Elle s'affiche en points. Vous pouvez aussi la vérifier depuis un autre appareil déjà connecté (Ctrl+E), en comparant les emojis.

Le Trousseau de macOS peut demander, une fois, l'accès de `alpaga-tui` à sa session : acceptez (« Toujours autoriser »).

## Les touches

### Liste des canaux

| Touche | Effet |
|---|---|
| ↑ ↓ | choisir un canal |
| Entrée | l'ouvrir ; sur une invitation à un canal ou à une équipe, la prendre ou la refuser |
| Tab | équipe suivante |
| `/` | rechercher dans les messages ; le canal s'ouvre sur le message trouvé |
| `p` | parcourir les canaux de l'équipe, en rejoindre un |
| `n` | nouvelle conversation directe |
| `N` | nouveau canal, dans l'équipe affichée si vous pouvez y en ajouter un, sinon hors équipe : son nom, son objet, qui peut le rejoindre, et les externes |
| `m` | les messages qui vous mentionnent |
| `f` | les fils où vous participez, dans l'équipe ouverte et vos conversations privées ; Tab passe à l'équipe suivante, et le bas du cadre nomme les autres équipes où un fil attend |
| `g` | vos rappels et vos messages enregistrés ; Suppr (fn+⌫ sur Mac) en retire un |
| `l` | les membres du canal ; Entrée écrit à la personne choisie |
| `i` | inviter quelqu'un dans le canal |
| `o` | les fichiers du canal |
| `u` | marquer le canal comme non lu, ou comme lu |
| `+` | mettre le canal en favori, ou l'en retirer |
| `-` | mettre le canal en basse priorité, ou l'en retirer |
| `x` | quitter le canal, après une confirmation qui dit comment y revenir |
| `a` | ce qui notifie dans le canal, et vos mots-clés |
| `z` | « Ne pas déranger » : une mention ne fait plus sonner le terminal, et n'affiche plus de notification |
| `t` | montrer aux autres quand vous écrivez dans un canal, ou non ; coupé au départ |
| `v` | vérifier cette session |
| `c` | donner la clé de récupération |
| `r` | les rapports d'erreur : ce qui part, accepter ou couper ; seulement dans une version qui peut en envoyer (voir « Rapports d'erreur ») |
| `d` | se déconnecter |
| `?` | la liste de ces touches, et le numéro de version |
| `q` | quitter ; le lancement suivant revient à la même équipe, sur le même canal |

### Canal ou fil ouvert

| Touche | Effet |
|---|---|
| Entrée | envoyer le message, ou répondre dans le fil |
| Ctrl+J | passer à la ligne ; la saisie grandit jusqu'à un tiers de l'écran, puis défile. Alt+Entrée aussi, sauf dans le Terminal du Mac : sans « Utiliser Option comme touche Méta », **elle y envoie le message** |
| `@` puis un nom | mentionner quelqu'un : ↑ ↓ choisit, Entrée ou Tab insère, Échap ferme la liste ; la personne citée s'affiche en couleur et sera prévenue |
| `@room` | prévenir tout le canal ; proposé si vous en avez le droit |
| `/me` puis un texte | envoyer une action, « Camille arrive » ; elle ne prévient personne |
| ↑ ↓ | choisir un message ; dans un texte de plusieurs lignes, déplacer le curseur |
| PgPréc | la page précédente ; les messages plus anciens se chargent s'il le faut |
| PgSuiv | la page suivante, jusqu'aux derniers messages |
| Ctrl+D | revenir de là aux derniers messages |
| Ctrl+F | joindre un fichier : son chemin se tape (Tab complète), se colle ou se glisse |
| Ctrl+P | créer un sondage, dans un canal |
| Ctrl+L | les membres du canal ; de là, Tab invite quelqu'un |
| Ctrl+O | les fichiers du canal |
| Ctrl+S | rechercher dans les messages du canal ; Tab élargit la même recherche à tous les canaux, ou revient à celui-ci, et Échap revient au canal |
| Ctrl+E | les messages épinglés du canal |
| Ctrl+N | aller au nouveau canal, quand un bandeau dit que celui-ci a été remplacé |
| ← → | déplacer le curseur dans la saisie ; Début (ou Ctrl+A) et Fin vont aux bouts de la ligne, Ctrl+Début et Ctrl+Fin à ceux du texte |
| Retour arrière, Suppr | effacer devant ou derrière le curseur ; Ctrl+W efface le mot d'avant |
| Ctrl+U | effacer la saisie |
| Échap | quitter le canal ou le fil, en gardant le message commencé pour le retour ; il se garde aussi pendant la frappe, toutes les deux secondes, si la TUI s'arrête d'un coup |

Les messages d'un canal partent dans l'ordre où vous les écrivez, fils compris. Si l'un attend plus d'une demi-seconde, « Envoi en cours… » s'affiche au bord de la saisie. Un message refusé est annoncé en bas de l'écran, et son texte revient dans la saisie, devant ce que vous y avez écrit depuis.

### Inviter quelqu'un

`i` dans la liste, ou Ctrl+L puis Tab dans un canal, ouvre « Inviter ». Les personnes que vous connaissez sont proposées tout de suite, dans le même ordre que dans l'app : celles de vos conversations privées, les plus récentes d'abord, puis les membres des canaux de l'équipe ouverte. L'annuaire de Tchap vient dessous, quand vous le demandez.

| Touche | Effet |
|---|---|
| un nom, une adresse e-mail | filtrer les personnes connues |
| Tab | chercher ce texte dans l'annuaire |
| ↑ ↓ | choisir une personne |
| Entrée | l'inviter ; `o` confirme, toute autre touche annule. Si personne de connu ne répond, Entrée cherche dans l'annuaire |
| Échap | fermer |

Sur chaque ligne, un mot dit si la personne est déjà membre, déjà invitée, externe, ou si le canal est fermé aux externes. Une personne sans compte Tchap reçoit l'invitation par e-mail. Sur Tchap, seuls les modérateurs et les administrateurs d'un canal peuvent y inviter, sauf réglage contraire. Ouvrir un canal aux externes, un choix définitif, se fait dans l'app.

### Fichiers du canal

`o` dans la liste, ou Ctrl+O dans un canal, montre ses fichiers, fils compris, les plus récents d'abord.

| Touche | Effet |
|---|---|
| ↑ ↓ | choisir un fichier |
| Entrée | aller au message qui le porte |
| `f` | télécharger une image ou un PDF, puis l'ouvrir dans l'application de votre ordinateur |
| `s` | télécharger le fichier dans Téléchargements ; un fichier du même nom n'est jamais remplacé, le nouveau s'appelle « rapport (1).pdf » |
| `p` | chercher plus loin dans le passé |
| Échap | fermer |

Alpaga cherche dans l'historique lu par votre appareil, car le serveur ne lit pas les canaux chiffrés. En haut, une phrase dit jusqu'à quelle date il a cherché.

L'antivirus de Tchap passe avant tout téléchargement. Sous chaque fichier, une ligne dit s'il est bloqué, pas encore analysé, ou si l'analyse a échoué ; sans rien d'écrit, il est sain. Un fichier bloqué ne se télécharge pas.

`f` ouvre les images PNG, JPEG, GIF et WebP, et les PDF, si leur contenu est bien celui que leur nom annonce. Les autres fichiers sont seulement enregistrés, documents de bureautique, textes, sons et vidéos compris : une phrase dit pourquoi, et où est le fichier.

### Messages épinglés

Ctrl+E, dans un canal, montre ses messages épinglés, les plus récents d'abord. Leur nombre est dans le titre du canal, et « épinglé » suit le nom de l'auteur dans la conversation.

| Touche | Effet |
|---|---|
| ↑ ↓ | choisir un message |
| Entrée | aller au message |
| `p` | le retirer des épinglés, si vous en avez le droit ; il reste dans le canal |
| Échap | fermer |

Sur Tchap, seuls les administrateurs d'un canal peuvent épingler, sauf réglage contraire. Tous les membres voient les messages épinglés.

### Qui a lu

Sur la ligne de l'auteur d'un message, « lu par … » nomme les personnes qui ont lu jusque-là. Chacune figure sur le dernier message qu'elle a lu : elle a donc lu aussi ceux d'avant. S'il y a trop de noms pour la place, les autres sont comptés (« +4 ») ; choisissez le message avec ↑ ↓ pour les voir. Au-delà de douze personnes, les autres sont seulement comptées.

### La mise en forme

Le gras, l'italique, les titres, les listes, les citations, le code et les tableaux d'un message s'affichent mis en forme. Un lien posé sur un mot est souligné : `o` montre son adresse avant de l'ouvrir. Un passage masqué par son auteur s'écrit « [masqué] », avec sa raison s'il en a donné une ; choisissez le message avec ↑ ↓ pour le lire.

### Être prévenu d'une mention

Une mention fait sonner le terminal, et le titre de la fenêtre compte celles que vous n'avez pas lues. iTerm2, WezTerm, Ghostty, kitty et foot affichent aussi une notification du système : qui vous mentionne et dans quel canal, jamais le texte du message. Le terminal doit avoir le droit d'en afficher, dans les réglages du système. Les autres, dont le Terminal du Mac, sonnent seulement ; tmux et screen aussi.

« Ne pas déranger » (`z`) et un canal en sourdine (`a`) coupent la sonnerie et la notification.

### Nouvelles réponses dans un fil

Dans un canal, « ↳ 2 réponses dans le fil » s'affiche sous le message qui a lancé le fil, suivi de « Nouvelles réponses » tant que vous ne les avez pas lues, ici ou sur un autre appareil. Choisissez le message avec ↑ ↓, puis Entrée ouvre le fil.

### Un message venu d'un appareil non vérifié

« Chiffré par un appareil non vérifié par son propriétaire. », sous un message, veut dire que son auteur n'a pas confirmé que cet appareil est bien à lui. C'est le plus souvent un nouvel appareil, mais ce peut être quelqu'un d'autre, connecté à son compte : avant de donner suite à une demande sensible, assurez-vous auprès de lui, de vive voix par exemple. La mention disparaît dès qu'il vérifie son appareil. « Chiffré par un appareil inconnu ou supprimé. » appelle la même prudence. En rouge, « L’auteur affiché n’est pas le propriétaire de l’appareil qui a chiffré ce message. » est plus grave : ne vous fiez pas à ce message.

### Si la connexion est coupée

Au bout de quinze secondes sans synchronisation, une phrase s'affiche en bas de l'écran : les nouveaux messages n'arrivent plus. Elle dit si c'est votre appareil qui n'a pas de réseau, ou le serveur Tchap qui ne répond pas, et s'en va au retour. Alpaga réessaie de lui-même. Après une veille ou un changement de réseau, « mise à jour des messages… » s'affiche le temps de rattraper.

### Si un message est refusé

Le serveur peut refuser un message après son départ : droit d'écrire retiré, message trop long. « Échec de l'envoi » s'affiche alors sous le message, et une phrase en rouge, en bas de l'écran, nomme le canal, même si vous en avez ouvert un autre. Elle reste au moins cinq secondes, puis s'en va à la touche suivante. Choisi avec ↑, le message se renvoie par `r`, ou se retire par Suppr (fn+⌫ sur Mac). Au lancement, Alpaga vous prévient s'il reste des messages de plus d'un jour dans ce cas. Une modification ou une suppression refusée se dit aussi, mais sans nommer le canal, et le message est rétabli.

### Message choisi avec ↑ ↓, saisie vide

| Touche | Effet |
|---|---|
| Entrée | ouvrir son fil |
| `1` à `6` | réagir : 👍 ❤️ 😂 🎉 👀 ✅ |
| `+` | réagir avec un autre emoji : se joindre à une réaction du message, retirer la sienne, ou taper un nom en français |
| `a` | répondre en citant le message ; Échap retire la citation |
| `o` | ouvrir son lien dans le navigateur ; s'il en a plusieurs, ou si l'adresse n'est pas écrite dans le message, une fenêtre montre d'abord les adresses |
| `c` | copier son texte |
| `l` | copier le lien vers ce message, à coller dans un document |
| `t` | transférer le message : taper le nom du canal ou de la personne, Entrée, puis `o` pour confirmer |
| `e` | modifier son propre message |
| Suppr (fn+⌫ sur Mac) | supprimer son propre message, après confirmation ; s'il n'est pas parti, il disparaît seulement de votre ordinateur |
| `p` | épingler le message au canal, ou le retirer des épinglés, si vous en avez le droit |
| `v` | voter à un sondage |
| `c` | clore son propre sondage, après confirmation |
| `f` | télécharger une image ou un PDF, puis l'ouvrir dans l'application de votre ordinateur |
| `s` | télécharger la pièce jointe dans Téléchargements |
| `g` | enregistrer le message |
| `r` | se le faire rappeler plus tard ; s'il n'est pas parti (« Échec de l'envoi »), le renvoyer |
| Échap | ne plus choisir de message |

Seules les adresses `http` et `https` s'ouvrent. Sur un Mac, la copie passe par le système. Sous Linux, ou à travers SSH, c'est votre terminal qui copie (séquence OSC 52) : certains la refusent sans le dire, et tmux demande `set -g set-clipboard on`.

### Partout

| Touche | Effet |
|---|---|
| Ctrl+K | aller à un canal par son nom, dans toutes les équipes |
| Ctrl+G | ouvrir le canal non lu suivant, de toutes les équipes : ceux où l'on vous mentionne d'abord |
| Ctrl+T | rouvrir le canal d'avant ; de nouveau : revenir |
| Ctrl+R | ouvrir le message d'un rappel arrivé à son heure |
| Ctrl+Q | quitter ; depuis un canal, le lancement suivant le rouvre |

## Rapports d'erreur

**Aujourd'hui, aucune version n'en envoie** : il faut l'adresse du serveur à la construction (`ALPAGA_RAPPORTS_ADRESSE`), et aucune ne la donne. La TUI n'en montre alors rien.

Dans une version qui l'aurait :

- rien n'est relevé tant que l'agent n'a pas accepté, par `r` dans la liste des canaux. La même fenêtre dit ce qui part, montre le dernier rapport envoyé (`v`) et coupe l'envoi ;
- `alpaga-tui --sans-rapports` les éteint pour un lancement, sans changer ce choix ;
- un plantage rend d'abord le terminal, puis écrit le rapport, qui part au lancement suivant.

Le moteur relève, filtre et envoie : `src-tauri/src/rapports.rs`. `docs/sentry.md` dit où arrivent les rapports.

## Où sont ses données

- Le dossier `alpaga-tui` : `~/Library/Application Support/alpaga-tui` sur Mac, `~/.local/share/alpaga-tui` sous Linux. Il contient :
  - la base locale, chiffrée ;
  - le journal `alpaga-tui.log`, refait à chaque lancement ;
  - la socket `lien.sock` ;
  - `endroit.json` : l'équipe et le canal à rouvrir au prochain lancement, avec leurs identifiants et celui du compte ; lisible par votre seule session ;
  - `version-publiee.json` : le dernier numéro publié, et quand il a été demandé ;
  - deux fichiers vides, présents quand leur réglage est actif : `ne-pas-deranger` et `signaler-la-saisie` ;
  - dans une version qui peut envoyer des rapports d'erreur : `rapports-choix.txt` (votre choix), `rapports/` (ceux qui attendent et le dernier parti) et `rapports-annonces` (l'information a été donnée).
- La session, dans le trousseau du système : service `fr.gouv.social.alpaga`, compte `session-terminal`. Elle est à part de celle de l'app de bureau.
- La déconnexion (`d`, puis `o`) efface la session, la base locale et `endroit.json`.

## Pour les développeurs

- `app/` : le binaire `alpaga-tui` (ratatui, crossterm).
  - L'écran est un état (`etat.rs`), dessiné par `vue.rs`.
  - Le moteur envoie du JSON, que la TUI lit dans ses propres structures. Des essais sérialisent le vrai modèle du moteur pour vérifier qu'elle le lit toujours.
- `moteur/` : la crate `alpaga-moteur`. Elle compile les fichiers du moteur là où ils sont, dans `src-tauri/src`, depuis `src-tauri/src/moteur.rs`. Son `build.rs` pose `sans_tauri`, qui retire ce qui touche Tauri.
- `tauri-tokio/` : `tauri::async_runtime` sur tokio, renommée `tauri` pour le seul moteur.
- `numero.rs` : le numéro affiché est celui de l'app, lu dans `src-tauri/tauri.conf.json` à la compilation. Celui des `Cargo.toml` de ce dossier ne sert pas.
- `Cargo.lock` suit les versions de `src-tauri/Cargo.lock`. Pour le réaligner : `./aligner-versions.sh`.
- La vérification est le workflow `TUI` (`.github/workflows/tui.yml`). Les essais tournent sur le faux serveur Matrix de matrix-sdk, jamais sur un compte réel.

Si une PR du moteur casse la compilation de la TUI, le correctif est un `#[cfg(not(sans_tauri))]` sur ce qui touche Tauri.
