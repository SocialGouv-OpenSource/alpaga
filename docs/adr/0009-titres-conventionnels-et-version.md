# 0009. Les titres suivent Conventional Commits, et la version se propose depuis eux

- **Date** : 2026-12-26
- **Statut** : proposé
- **Équipe** : synthèse
- **Équipes engagées** : toutes. La principale pour la CI et les versions.
- **Tickets et PR** : #1381, #1384 ; l'index des commandes est dans [0010](0010-taskfile-en-index.md)

## Contexte

- **Les titres.** Ils s'écrivent « Zone : phrase (#N) », en français. C'est un usage : aucun texte ne l'écrit, aucun contrôle ne le vérifie, et aucun outil ne peut en lire la nature (correctif, fonction, rupture). La file fusionne en squash : le titre de la PR devient celui du commit, et le corps reprend les messages des commits.
- **La version.** `outils/preparer-version.sh` change le numéro dans les fichiers de Tauri et d'iOS. Il monte les notes en français pour les utilisateurs, à partir de la ligne « Pour les agents » des descriptions de PR (`latest.json`, bouton « Nouveautés »), puis ouvre la PR de version. Le numéro est choisi à la main. L'app est en 0.x.
- **iterion**, comparé à Alpaga, écrit des Conventional Commits que rien ne vérifie, et une coupe de version a raté à cause de ça. Sa release passe par release-it encadré par un outil maison, avec un CHANGELOG pour les développeurs.

## Décision

1. **Titres de commit et de PR** : `type(zone): phrase (#N)`.
   - Les types : `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`, `ci`, `chore`, `revert`.
   - La zone est libre, en minuscules, sans accent.
   - La phrase est en français.
   - Une rupture s'écrit `type(zone)!:`, ou avec un pied de message `BREAKING CHANGE:`. Pour une app, une rupture veut dire : une donnée gardée sur l'appareil qui ne se relit plus, un fichier posé à la main sur le poste dont le format change (`integrations.json`, `parc.json`, `grist.json`, `voix.json`), un système qui n'est plus pris en charge, ou un réglage que l'utilisateur doit refaire.
   - Les types restent les mots de Conventional Commits malgré la règle « tout en français » : ils sont lus par les outils et connus de tous, et la phrase, qui est le texte du titre, reste en français.
2. **Le contrôle du titre** :
   - c'est un script du dépôt, sans action tierce ;
   - celui qui juge est le script de `main` (lu par `git show`), pas celui de la PR ;
   - il reçoit le titre par une variable ;
   - il se relance quand on corrige le titre (`pull_request`, type `edited`) ;
   - il signale sans être exigé, le temps que toutes les sessions changent d'habitude.
3. **La version se propose depuis les titres** :
   - `outils/preparer-version.sh` lit les types des commits fusionnés depuis la dernière étiquette ;
   - tant que l'app est en 0.x, une rupture donne une mineure, et le reste une corrective ;
   - la majeure, donc le passage à la 1.0, ne se propose jamais seule : publier la 1.0 aux agents est une décision de RELEASE ;
   - RELEASE peut toujours forcer le numéro ;
   - le script ajoute au CHANGELOG une section technique, tirée des titres, et garde telles quelles les notes pour les utilisateurs ;
   - un `feat` livré éteint (fonction Cargo ou réglage éteints) n'écrit pas de ligne « Pour les agents » : la nouveauté paraît avec la PR qui l'allume, et RELEASE y veille à la PR de version ;
   - aucun outil tiers de release.

## Conséquences

- **Ce qui devient possible.** Un outil sait si une PR corrige, ajoute ou casse, et la version se propose seule.
- **Les textes à changer** : CONTRIBUTING, CLAUDE.md, AGENTS.md. L'historique sera mixte, avec l'ancien format avant la date d'acceptation.
- **Le coût.** `outils/preparer-version.sh` grossit. Une fois le contrôle exigé, une PR au titre mal formé sera rouge.
- **Ce qu'il faut surveiller.**
  - Le type est déclaré par l'auteur, pas vérifié : le contrôle voit la forme, pas la vérité. Un `fix` qui ajoute une fonction proposerait la mauvaise version. RELEASE relit les types à la PR de version.
  - Le suffixe `(#N)`, que le script de version lit, doit rester en fin de titre.

## Options écartées

- **Garder « Zone : phrase »** : aucun outil ne lit la nature d'un changement, et le numéro reste choisi à la main.
- **Tout en anglais** : contraire à la règle du dépôt pour le texte des commits et des PR.
- **Des types en français** (`fonction`, `correctif`…) : possible, puisque c'est notre script qui les lit. Mais ils sont inconnus des outils et des habitudes, pour un gain de lecture faible sur un mot-clé.
- **release-it**, comme iterion : quatre dépendances, des numéros Tauri et iOS qu'il ne connaît pas, et un CHANGELOG pour les développeurs. Il faudrait garder le script à côté.
- **release-please** : une action tierce et un jeton d'application, car une PR ouverte avec le jeton par défaut ne déclenche pas la CI. Les notes pour les utilisateurs et les fichiers iOS resteraient à brancher à part : on aurait deux outils.
- **commitlint** : une dépendance npm, là où un script de quelques lignes suffit.
