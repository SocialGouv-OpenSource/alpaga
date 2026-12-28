# 0009. Les titres suivent Conventional Commits, et RELEASE choisit la version avec leur décompte

- **Date** : 2026-12-26
- **Statut** : accepté le 2026-12-28 (relu sans objection par la principale, les onglets, les appels de groupe et la maintenance)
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
   - il a son propre workflow, qui ne lit que le titre et se relance quand on le corrige (`pull_request`, type `edited`) : corriger un titre ne relance pas `checks.yml` ;
   - il signale sans être exigé pour fusionner : une vérification exigée qui ne tourne pas dans la file y bloque la PR ;
   - il laisse passer deux titres écrits par des outils : « Version X.Y.Z » (`outils/preparer-version.sh`) et le retour arrière de GitHub (`Revert "…"`). Ceux de Dependabot prennent la forme commune, par le préfixe réglé dans `.github/dependabot.yml`.
3. **La version se propose, et RELEASE la choisit** :
   - tant que l'app est en 0.x, `outils/preparer-version.sh` propose toujours une corrective ;
   - il affiche à côté, depuis la dernière étiquette, le nombre de `feat`, de ruptures et de lignes « Pour les agents » ;
   - RELEASE choisit une mineure si les agents gagnent vraiment une fonction. Le numéro leur est destiné, et le type d'un commit ne dit pas s'ils voient quelque chose : beaucoup de fonctions entrent éteintes ;
   - la majeure, donc le passage à la 1.0, ne se propose jamais seule : publier la 1.0 aux agents est une décision de RELEASE ;
   - la section technique, tirée des titres, va dans la page de la version sur GitHub, sous les notes. `CHANGELOG.md` ne garde que les notes pour les utilisateurs : `outils/assembler-latest-json.sh` le recopie dans `latest.json`, dans une limite de 30 000 octets, et la fenêtre « Nouveautés » l'affiche aux agents ;
   - un `feat` livré éteint (fonction Cargo ou réglage éteints) n'écrit pas de ligne « Pour les agents » : la nouveauté paraît avec la PR qui l'allume, et RELEASE y veille à la PR de version ;
   - aucun outil tiers de release.

## Conséquences

- **Ce qui devient possible.** Un outil sait si une PR corrige, ajoute ou casse. RELEASE choisit le numéro avec le décompte sous les yeux, et la page de la version liste les changements techniques.
- **Les textes à changer** : CONTRIBUTING (la forme des titres, et RELEASE qui relit les types), CLAUDE.md, AGENTS.md. L'historique sera mixte, avec l'ancien format avant la date d'acceptation. Les PR déjà ouvertes gardent leur titre.
- **Le coût.** `outils/preparer-version.sh` grossit, et la publication ajoute la section technique à la page de la version. Une PR au titre mal formé porte une vérification rouge, qui ne l'empêche pas d'entrer.
- **Ce qu'il faut surveiller.**
  - Le type est déclaré par l'auteur, pas vérifié : le contrôle voit la forme, pas la vérité. Un `fix` qui ajoute une fonction fausse le décompte. RELEASE relit les types à la PR de version.
  - Le suffixe `(#N)`, que le script de version lit, doit rester en fin de titre.

## Options écartées

- **Une mineure proposée dès qu'il y a un `feat` ou une rupture** : les fonctions livrées éteintes suffiraient à la faire proposer. Sur les 59 PR fusionnées après la 0.4.26, deux seulement annoncent un changement aux agents.
- **Une section technique dans `CHANGELOG.md`** : elle s'afficherait aux agents avant une mise à jour et prendrait la place des notes. Pour la 0.4.27, elle pèse 5,4 Ko contre 0,8 Ko pour les notes, et la fenêtre « Nouveautés » ne couvre plus que 24 versions au lieu de 27.
- **Garder « Zone : phrase »** : aucun outil ne lit la nature d'un changement, et le numéro reste choisi à la main.
- **Tout en anglais** : contraire à la règle du dépôt pour le texte des commits et des PR.
- **Des types en français** (`fonction`, `correctif`…) : possible, puisque c'est notre script qui les lit. Mais ils sont inconnus des outils et des habitudes, pour un gain de lecture faible sur un mot-clé.
- **release-it**, comme iterion : quatre dépendances, des numéros Tauri et iOS qu'il ne connaît pas, et un CHANGELOG pour les développeurs. Il faudrait garder le script à côté.
- **release-please** : une action tierce et un jeton d'application, car une PR ouverte avec le jeton par défaut ne déclenche pas la CI. Les notes pour les utilisateurs et les fichiers iOS resteraient à brancher à part : on aurait deux outils.
- **commitlint** : une dépendance npm, là où un script de quelques lignes suffit.
