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

Le rustup de devbox range Rust dans `~/.rustup` et `~/.cargo`, comme une installation habituelle : la chaîne est partagée entre les worktrees. S'il n'y a pas encore de chaîne par défaut, le premier chargement pose Rust stable.

## Installer, une fois par poste

1. devbox : https://www.jetify.com/docs/devbox/installing-devbox. Il installe Nix s'il manque ; sur Mac, cette installation demande les droits d'administrateur. Sous Windows, devbox ne tourne que dans WSL2, qui demande lui aussi ces droits.
2. direnv : le paquet `direnv` du système, ou `brew install direnv` sur Mac, puis son crochet dans le shell (`eval "$(direnv hook bash)"` dans `~/.bashrc`, ou `zsh` à la place de `bash`).
3. Dans le dossier du dépôt : `direnv allow`, puis valider `devbox.json` et `devbox.lock` comme le dit le message de `.envrc` (voir plus bas). Le premier chargement installe les paquets ; les suivants sont immédiats. direnv autorise un dossier à la fois : une nouvelle worktree demande aussi son `direnv allow` et sa validation.
4. Le crochet avant commit : `devbox run crochet`. Il pose `outils/crochet-contenu.sh` dans les crochets du dépôt, pour toutes ses worktrees. Il trouve le gitleaks de devbox même quand le commit part d'un terminal sans direnv, depuis un éditeur par exemple.

`devbox run verifier` lance `npm run verifier` avec ces outils, sans direnv.

## La garde de direnv

direnv redemande `direnv allow` à chaque changement de `.envrc`, mais rien quand une branche change `devbox.json` ou `devbox.lock` sans toucher `.envrc`. Or ces deux fichiers décident de ce qui se lance au chargement : les commandes de `init_hook`, les paquets mis dans le `PATH`.

`.envrc` porte donc une garde, activée par défaut. L'environnement de devbox ne se charge que si `devbox.json` et `devbox.lock` sont ceux qu'on a validés sur ce poste. Sinon, rien ne se lance, et `.envrc` affiche deux commandes, à copier telles quelles :

- voir ce qui change : `diff -u <validation>/devbox.json devbox.json` ;
- valider : `mkdir -p <validation> && cp devbox.json devbox.lock <validation>/`. L'environnement se charge au retour à l'invite.

`<validation>` est le dossier `alpaga-devbox-valide` du dossier de git (`git rev-parse --absolute-git-dir`) : `.git/` pour le clone, `.git/worktrees/<nom>/` pour une worktree. Chaque worktree a donc sa validation. Elle n'est pas dans l'arbre de travail, où une branche pourrait apporter ses propres copies « validées » : un checkout écrase sans rien dire un fichier ignoré par celui que la branche a commité de force. Les commandes sont écrites dans `.envrc`, que direnv protège ; une branche ne peut pas les changer sans que direnv redemande `direnv allow`.

Pour se passer de la garde, mettre `export ALPAGA_DEVBOX_SANS_VALIDATION=1` dans son shell (`~/.bashrc`, `~/.zshrc`). L'environnement se charge alors sans question, y compris celui d'une branche qu'on n'a pas écrite soi-même : une telle branche se relit dans un autre clone, ou après `direnv deny` dans ce dossier.

`devbox generate direnv` écrirait un `.envrc` sans la garde : ne pas le relancer sur ce dépôt.

## Ce que devbox ne fournit pas

- Les bibliothèques système de Tauri : sous Linux, `outils/bibliotheques-tauri.sh` ; sur Mac, les outils en ligne de commande de Xcode ; sous Windows, les prérequis de Tauri pour Windows.
- Les navigateurs des essais : `npx playwright install`. `npm run verifier` dit lesquels manquent.
- Les téléphones : le JDK, le SDK et le NDK d'Android, Xcode pour l'iPhone, et les cibles Rust de chacun (`rustup target add`).

## Changer la version d'un outil

Changer sa version dans `devbox.json`, lancer `devbox install`, puis commiter `devbox.json` et `devbox.lock` ensemble. Node et gitleaks restent alignés sur la CI : `node-version` dans les workflows, `GITLEAKS_VERSION` dans `.github/workflows/contenu-interdit.yml`. Pour gitleaks, `outils/contenu-interdit.essai.sh` le vérifie à chaque PR : il échoue si les deux versions diffèrent.
