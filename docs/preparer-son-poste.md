# Préparer son poste

devbox installe les outils du dépôt aux versions de la CI, et direnv les charge dès qu'on entre dans le dossier du dépôt, une fois leur liste validée sur le poste. C'est facultatif : la CI ne s'en sert pas, et un poste qui a déjà ces outils peut s'en passer.

## Ce que devbox fournit

| Outil | Version | Pour |
| --- | --- | --- |
| Node.js | 22, comme la CI | l'interface et `npm run verifier` |
| rustup | 1.29.4, avec Rust stable | le moteur et la TUI, rustfmt et clippy compris |
| gitleaks | 8.30.1, comme la CI | le contrôle « Contenu interdit » avant un commit |
| cargo-audit | 0.23.0 | l'audit des dépendances Rust |

Les versions exactes sont dans `devbox.lock`, et la liste dans `devbox.json`.

`devbox.json` range Rust dans `~/.rustup` (`RUSTUP_HOME`), comme une installation habituelle : la chaîne est partagée entre les worktrees. Sans ce réglage, le plugin rustup de devbox en poserait une par copie de devbox, soit 1,6 Go par worktree. S'il n'y a pas encore de chaîne par défaut, le premier chargement pose Rust stable.

## Installer, une fois par poste

1. devbox : https://www.jetify.com/docs/devbox/installing-devbox. Il installe Nix s'il manque ; sur Mac, cette installation demande les droits d'administrateur. Sous Windows, devbox ne tourne que dans WSL2, qui demande lui aussi ces droits.
2. direnv : le paquet `direnv` du système, ou `brew install direnv` sur Mac, puis son crochet dans le shell (`eval "$(direnv hook bash)"` dans `~/.bashrc`, ou `zsh` à la place de `bash`).
3. Dans le dossier du dépôt : `direnv allow`, puis valider `devbox.json` et `devbox.lock` comme le dit le message de `.envrc` (voir plus bas). Le premier chargement installe les paquets ; les suivants sont immédiats. direnv autorise un dossier à la fois : une nouvelle worktree demande aussi son `direnv allow` et sa validation. Sur une branche qu'on n'a pas écrite, `direnv allow` approuverait le `.envrc` de la branche : ne l'autoriser que s'il est celui de main, par `git fetch origin +refs/heads/main:refs/remotes/origin/main && m=$(git show-ref --verify --hash refs/remotes/origin/main) && cmp -s .envrc <(git show "$m:.envrc") && direnv allow`. Un `git diff` ne suffit pas : il applique les `.gitattributes` de la branche, qui peuvent masquer une ligne.
4. Le crochet avant commit, depuis `main` : `devbox run crochet`. Il pose une copie de `outils/crochet-contenu.sh` (aussi sous `<dossier commun de git>/hooks/alpaga-contenu`, chemin absolu que l'installateur affiche, à appeler depuis un crochet existant) et des règles de gitleaks dans les crochets du dépôt, pour toutes ses worktrees : sur une branche qu'on n'a pas écrite, ce n'est pas le script de la branche qui tourne au commit. Il ne lit ses règles et son `.gitleaksignore` de référence que dans les copies posées avec lui, jamais dans une référence au moment du commit ; il ignore les `.gitattributes` de la branche (git 2.40 ou plus) et refuse un `.gitleaksignore` de branche différent du sien. Le reposer après une mise à jour du script ou des règles ; `.envrc` signale un ancien crochet qui lancerait le script de la branche. Lancé sur la branche d'une PR, l'installateur poserait le script et les règles de cette branche : hors de main, ne le lancer qu'après les avoir comparés à ceux de main, par `git fetch origin +refs/heads/main:refs/remotes/origin/main && m=$(git show-ref --verify --hash refs/remotes/origin/main) && cmp -s outils/crochet-contenu.sh <(git show "$m:outils/crochet-contenu.sh") && cmp -s .gitleaks.toml <(git show "$m:.gitleaks.toml") && cmp -s <(cat .gitleaksignore 2>/dev/null) <(git show "$m:.gitleaksignore" 2>/dev/null) && outils/crochet-contenu.sh installer`.

`devbox run verifier` lance `npm run verifier` avec ces outils, sans direnv. `devbox run` et `devbox shell` lisent le `devbox.json` de l'arbre de travail : ils se lancent exprès, sur une branche dont on connaît les outils.

## La garde de direnv

direnv ne redemande `direnv allow` que pour un contenu de `.envrc` qu'il n'a jamais autorisé : un contenu autorisé une fois le reste, même après un changement, et une branche qui ramène un ancien `.envrc` autorisé se charge sans question. Il ne redemande rien non plus quand une branche change ce que devbox lit au chargement : `devbox.json` et `devbox.lock` (les commandes de `init_hook`, les paquets mis dans le `PATH`), et son dossier `.devbox/` (son état, son cache, le profil d'où vient le `PATH`). Une branche peut fournir tout cela, même les fichiers que git ignore : elle les commite de force, et un checkout écrase sans rien dire ceux du poste.

`.envrc` porte donc une garde, activée par défaut. D'abord, dès qu'il se charge, `.envrc` retire les autres contenus de `.envrc` que direnv autorise pour ce dossier (les fichiers de `${XDG_DATA_HOME:-~/.local/share}/direnv/allow` dont le contenu est son chemin) : une branche qui ramène un ancien `.envrc` est ensuite bloquée, et direnv redemande `direnv allow`. Pour reconnaître sa propre autorisation, la garde a besoin de `sha256sum` ou de `shasum`. S'il reste d'autres autorisations, rien ne se charge : `.envrc` le dit, et donne la commande qui vérifie que ce `.envrc` est celui de main avant de l'autoriser ; la garde retire alors les autres au chargement suivant. La garde pose aussi `core.symlinks=false` dans la configuration git du dépôt : un `.envrc` de branche qui est un lien symbolique ferait hacher à direnv un fichier et en exécuter un autre, et git écrit désormais les liens de toute branche en fichiers ordinaires (le dépôt n'en suit aucun). Cette protection passe par git : un outil qui écrit l'arbre de travail sans lui n'est pas couvert. Une branche qui change `.envrc`, une fois autorisée, retire de même l'autorisation de celui de main : au retour sur main, refaire la vérification de l'étape 3. Résiduel : un dossier où ce `.envrc` ne s'est jamais chargé reste exposé ; quiconque a autorisé le `.envrc` sans garde le révoque avec `direnv deny`, dans ce dossier, tant que ce contenu y est. Deux réglages de direnv mettent aussi la garde hors jeu : un dossier mis dans la `[whitelist]` de sa configuration, qui charge tout `.envrc` sans autorisation, et un `XDG_DATA_HOME` qui passe par un lien suivi de `..`, où direnv et la garde ne lisent pas le même dossier. Ensuite : devbox ne tourne jamais sur l'arbre de travail, mais sur une copie validée de `devbox.json` et `devbox.lock`, rangée dans le dossier de git, où une branche n'écrit rien. La configuration, l'état et le cache de devbox vivent là. Une branche ne lance donc rien de neuf tant qu'on n'a pas validé ses fichiers.

- Sans copie validée, rien ne se charge, et `.envrc` donne la même commande de validation, qui refuse des fichiers différents de ceux de main (avec `mkdir -p <copie>` en plus). L'environnement se charge au retour à l'invite.
- Quand la branche déclare un autre `devbox.json` ou `devbox.lock`, c'est la copie validée qui se charge, et `.envrc` le signale : voir ce qui change, `diff -u <copie>/devbox.json devbox.json | cat -v` (`cat -v` montre les caractères de contrôle qu'un fichier pourrait cacher) ; adopter ceux de main, par une commande qui récupère main et refuse des fichiers différents : `cd <racine> && git fetch origin +refs/heads/main:refs/remotes/origin/main && m=$(git show-ref --verify --hash refs/remotes/origin/main) && cmp -s devbox.json <(git show "$m:devbox.json") && cmp -s devbox.lock <(git show "$m:devbox.lock") && cp devbox.json devbox.lock <copie>/`. `git show-ref --verify` ne prend que cette référence exacte, ni tag ni branche du même nom, et `git fetch` la remet à l'état du dépôt distant.
- On n'adopte donc que les fichiers de main. Ces commandes demandent bash ou zsh (`<(…)`), et un remote `origin` qui suit main : sinon, les adapter, ou copier à la main. Pour essayer un `devbox.json` qui n'y est pas encore, le copier à la main, en connaissance de cause. Dans `devbox.lock`, un `resolved` d'allure officielle ne prouve rien : GitHub sert sous `github:NixOS/nixpkgs/<sha>` un commit qui n'existe que dans un fork.
- L'`init_hook` tourne depuis `/` : il ne lit aucun fichier de la branche, comme un `rust-toolchain.toml`.

`<copie>` est le dossier `alpaga-devbox` du dossier de git (`git rev-parse --absolute-git-dir`) : `.git/` pour le clone, `.git/worktrees/<nom>/` pour une worktree. Chaque worktree a donc sa copie. `.envrc` affiche les commandes avec le chemin complet ; elles y sont écrites. Une branche ne peut pas les changer sans que direnv redemande `direnv allow` : un nouveau contenu de `.envrc` n'est pas autorisé, un ancien ne l'est plus une fois que la garde s'est chargée dans ce dossier, et un `.envrc` en lien symbolique arrive en fichier ordinaire.

Pour se passer de la garde, mettre `export ALPAGA_DEVBOX_SANS_VALIDATION=1` dans son shell (`~/.bashrc`, `~/.zshrc`). devbox tourne alors sur l'arbre de travail, sans question, y compris pour une branche qu'on n'a pas écrite soi-même : une telle branche se relit dans un autre clone : avec direnv 2.32, `direnv deny` ne révoque que le contenu courant de `.envrc` (direnv 2.38 bloque aussi les autres contenus déjà autorisés, mais le prochain `direnv allow` dans ce dossier les rend tous).

`devbox generate direnv` écrirait un `.envrc` sans la garde : ne pas le relancer sur ce dépôt.

## Ce que devbox ne fournit pas

- Les bibliothèques système de Tauri : sous Linux, `outils/bibliotheques-tauri.sh` ; sur Mac, les outils en ligne de commande de Xcode ; sous Windows, les prérequis de Tauri pour Windows.
- Les navigateurs des essais : `npx playwright install`. `npm run verifier` dit lesquels manquent.
- Les téléphones : le JDK, le SDK et le NDK d'Android, Xcode pour l'iPhone, et les cibles Rust de chacun (`rustup target add`).

## Changer la version d'un outil

Changer sa version dans `devbox.json`, lancer `devbox install`, puis commiter `devbox.json` et `devbox.lock` ensemble. Node et gitleaks restent alignés sur la CI : `node-version` dans les workflows, `GITLEAKS_VERSION` dans `.github/workflows/contenu-interdit.yml`. Pour gitleaks, `outils/contenu-interdit.essai.sh` le vérifie à chaque PR : il échoue si les deux versions diffèrent.
