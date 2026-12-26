# 0009. Les commits suivent Conventional Commits, la version se propose depuis eux, et un Taskfile sert d'index

- **Date** : 2026-12-26
- **Statut** : proposé
- **Équipe** : synthèse
- **Équipes engagées** : toutes. La principale pour la CI et les versions.
- **Tickets et PR** : #1381

## Contexte

- **Les titres.** Ils s'écrivent « Zone : phrase (#N) », en français. C'est un usage : aucun texte ne l'écrit, aucun contrôle ne le vérifie, et aucun outil ne peut en lire la nature (correctif, fonction, rupture). La file de fusion fusionne en squash : le titre de la PR devient celui du commit, et le corps reprend les messages des commits.
- **La version.** `outils/preparer-version.sh` change le numéro dans les fichiers de Tauri et d'iOS. Il monte les notes en français pour les utilisateurs, à partir de la ligne « Pour les agents » des descriptions de PR (`latest.json`, bouton « Nouveautés »), puis ouvre la PR de version. Le numéro est choisi à la main.
- **Les commandes.** La CI lance le même script qu'en local (`outils/verifier.sh`). En revanche, les contrôles de la TUI, les essais de `outils/`, l'audit et la couverture ne se trouvent qu'en lisant les workflows.
- **iterion.** On l'a comparé à Alpaga. Son Taskfile n'est presque jamais appelé par sa CI, qui recopie les commandes, et une vérification lui a ainsi échappé. Ses Conventional Commits ne sont vérifiés par rien, et une coupe de version a raté à cause de ça. Sa release passe par release-it (quatre dépendances npm) encadré par un outil maison, avec un CHANGELOG pour les développeurs.

## Décision

1. **Titres de commit et de PR** : `type(zone): phrase (#N)`.
   - Les types sont en anglais : `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`, `ci`, `chore`, `revert`.
   - La zone est libre, en minuscules, sans accent : `synthese`, `tui`, `poste`, `ci`…
   - La phrase est en français.
   - Une rupture s'écrit `type(zone)!:`, ou avec un pied de message `BREAKING CHANGE:`.
   - Un contrôle de la CI vérifie le titre de la PR : un script du dépôt, qui reçoit le titre par une variable, sans action tierce.
2. **La version se propose depuis les commits** :
   - `outils/preparer-version.sh` lit les types des commits fusionnés depuis la dernière étiquette : une rupture donne une version majeure, un `feat` une mineure, le reste une corrective ;
   - RELEASE peut forcer le numéro ;
   - le script ajoute au CHANGELOG une section technique, tirée des titres ;
   - il garde les notes pour les utilisateurs telles qu'aujourd'hui ;
   - aucun outil tiers de release.
3. **Un `Taskfile.yml` à la racine sert d'index** :
   - go-task est fourni par devbox ;
   - chaque tâche appelle un script qui existe (`outils/verifier.sh` et ses parties, les essais de `outils/`, la TUI, l'audit, la couverture, la version) ;
   - `task` seul les liste toutes ;
   - la CI continue d'appeler `outils/verifier.sh`, et le Taskfile n'en recopie aucune commande.

## Conséquences

- **Ce qui devient possible.** Un outil sait si une PR corrige, ajoute ou casse. La version se propose seule. On trouve toutes les commandes en une ligne.
- **Les textes à changer** : CONTRIBUTING, CLAUDE.md, AGENTS.md et la carte du code. L'historique sera mixte, avec l'ancien format avant la date d'acceptation.
- **Le coût.**
  - Une dépendance nouvelle, go-task, mais facultative : seul qui utilise devbox l'installe, et la CI n'en a pas besoin.
  - `outils/preparer-version.sh` grossit.
  - Une PR au titre mal formé devient rouge.
- **Ce qu'il faut surveiller.**
  - Le Taskfile ne doit jamais porter une commande que la CI ne lance pas. Sinon, la dérive d'iterion revient.
  - Le suffixe `(#N)`, que le script de version lit, doit rester en fin de titre.

## Options écartées

- **Garder « Zone : phrase »** : aucun outil ne lit la nature d'un changement, et le numéro reste choisi à la main.
- **Tout en anglais** : contraire à la règle du dépôt, qui écrit commits et PR en français.
- **release-it**, comme iterion : quatre dépendances, des numéros Tauri et iOS qu'il ne connaît pas, et un CHANGELOG pour les développeurs. Il faudrait garder le script à côté.
- **release-please** : une action tierce et un jeton d'application, car une PR ouverte avec le jeton par défaut ne déclenche pas la CI. Les notes pour les utilisateurs et les fichiers iOS resteraient à brancher à part : on aurait deux outils.
- **Un Taskfile appelé par la CI** : go-task serait à installer sur chaque runner, et la vérification locale ne serait plus le même script que la CI.
- **commitlint** : une dépendance npm, là où un script de quelques lignes suffit.
