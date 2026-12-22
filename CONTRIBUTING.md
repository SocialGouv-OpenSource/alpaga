# Contribuer à Alpaga

Plusieurs personnes développent Alpaga en même temps, souvent avec un agent (Claude Code ou un autre). Ces règles évitent de faire deux fois le même travail et de se gêner.

## Le board dit qui fait quoi

Tout travail part d'un ticket du board « Alpaga Board » : https://github.com/orgs/SocialGouv-OpenSource/projects/1.

- **Status** :
  - Backlog : à faire ;
  - Ready : prêt, ou arrêté en cours de route ;
  - In progress : quelqu'un y travaille ;
  - In review : une PR est ouverte, ou une validation est attendue ;
  - Done : terminé.
- **Priorité** : de P0 (urgent) à P3 (pour plus tard). On prend d'abord les P0, puis les P1.
- **Spécialité** : la session de l'équipe ALPAGA qui porte le ticket (ALPAGA, DESKTOP, MOBILE, DESIGN, QUALITE, DEVOPS ou RELEASE).
- **Date de début** et **Date de fin** : le jour où le ticket passe en In progress, puis en Done. La vue Roadmap du board les affiche.

Un ticket ouvert sans priorité est classé par la session de coordination, ALPAGA.

## Prendre un ticket

1. Vérifier que personne ne le tient : aucune personne assignée, pas de statut In progress, et aucune PR ouverte qui le ferme.
2. Se l'assigner (`gh issue edit N --add-assignee @me`) et le passer en In progress.
3. Ouvrir tout de suite une PR en brouillon, avec « Closes #N » dans sa description. Le travail en cours se voit alors sur le ticket.
4. Pour abandonner : retirer son assignation, repasser le ticket en Ready, et dire en commentaire où on en est.

Les sessions de l'équipe ALPAGA travaillent sous le compte gary-van-woerkens. Un ticket qui lui est assigné est donc pris par cette équipe.

Quand deux travaux se recoupent, le dire sur le ticket et se mettre d'accord avant de continuer.

## Une PR

- Une branche courte depuis `main`, et une PR par ticket, fusionnée en quelques heures plutôt qu'en quelques jours. Un gros ticket se découpe en plusieurs PR.
- La vérification « npm run verifier » doit être verte. La fusion passe par la file de fusion : `gh pr merge N --squash --auto`. La file refait les vérifications complètes (WebKit, Windows, Mac) sur le `main` à jour. Si elle sort la PR après un échec, il faut l'y remettre.
- Pour trouver le fichier à toucher et l'essai à lancer : `docs/carte-du-code.md`. Une PR qui renomme un fichier ou un essai y corrige sa ligne.
- La PR apporte ses essais. Si l'utilisateur voit le changement, elle ajoute aussi sa ligne dans `docs/guide.md` et dans `docs/recette.md`.
- `CHANGELOG.md` et les numéros de version sont réservés aux versions.
- Le README n'a qu'un rédacteur. Si une PR change ce qu'il doit dire, ajouter au corps du commit de fusion une ligne « Pour le README : … ».
- Aucune dépendance nouvelle sans accord : la proposer d'abord dans le ticket.
- Certains fichiers sont touchés par beaucoup de monde, comme `src/styles.css` et `src-tauri/src/matrix.rs` : les modifier par petites retouches.

## Le dépôt est public

Aucune donnée personnelle dans le code, les commits, les tickets ni les captures : ni vrai nom, ni identifiant Matrix, ni nom de salon, ni adresse e-mail. Les captures se font avec le mode démo.

## Signaler un problème

Un ticket par problème, avec la plateforme et la version, qui s'affiche dans « À propos ».
