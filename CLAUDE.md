# Consignes pour les agents

Les règles communes valent pour tous, humains et agents :

@CONTRIBUTING.md

En plus, pour un agent :

- Avant de prendre un ticket, vérifier qu'il n'est pas déjà pris : `gh issue view N --json assignees,state`, puis les PR ouvertes qui le ferment. S'il est pris, en choisir un autre.
- Se l'assigner et ouvrir la PR en brouillon dès le début, pour que les autres le voient.
- Ne pas surveiller la CI en boucle : relire l'état de la PR au tour suivant.
- Écrire en français : commentaires du code, commits, PR et tickets. Dans le titre d'une PR, seul le type est en anglais : `type(zone): phrase (#N)`, voir « Une PR » dans `CONTRIBUTING.md`.
