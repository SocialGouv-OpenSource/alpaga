# 0001. Consigner les décisions d'architecture dans le dépôt

- **Date** : 2026-12-24
- **Statut** : accepté
- **Équipe** : toutes
- **Équipes engagées** : toutes
- **Tickets et PR** : #1314, #1313

## Contexte

Plusieurs équipes travaillent dans ce dépôt : le chat, la maintenance, les onglets, les appels, la synthèse. Une décision d'architecture se prend dans un ticket, dans une PR ou dans une discussion entre équipes.

Le ticket se ferme, la discussion défile, et la décision ne se retrouve plus. Une équipe qui arrive ne sait ni ce qui a été tranché, ni pourquoi. Les autres documents de `docs/` décrivent l'état du code, pas les choix qui y ont mené.

Le 24 décembre 2026, une règle de travail sur une licence a été donnée dans une discussion entre équipes. Rien dans le dépôt n'en gardait la trace.

## Décision

Une décision d'architecture s'écrit dans un ADR : un fichier Markdown de `docs/adr/`, un par décision, numéroté dans l'ordre, au format de `0000-modele.md`.

Un ADR entre par une PR. Une fois accepté, il ne se réécrit pas : un nouvel ADR le remplace.

On en écrit un quand le choix engage plusieurs équipes, ou coûterait cher à défaire. La liste des cas est dans `docs/adr/README.md`.

Le ticket garde le travail à faire. L'ADR garde la décision et sa raison.

## Conséquences

- Une décision coûte une PR de plus. En échange, sa relecture donne aux autres équipes un moment pour s'y opposer avant que le code existe.
- La liste de `docs/adr/README.md` devient l'endroit où une équipe qui arrive lit ce qui est tranché.
- Les décisions déjà prises se consignent après coup, avec leur vraie date.
- Le risque est qu'une décision change sans que son ADR soit remplacé. La relecture d'une PR qui contredit un ADR doit le demander.

## Options écartées

- **Laisser les décisions dans les tickets.** Un ticket se ferme et sort des vues du board. Rien n'en donne la liste.
- **Un wiki ou un outil hors du dépôt.** Il ne se relit pas par PR et ne suit pas les versions du code.
- **Un seul fichier pour toutes les décisions.** Deux équipes qui écrivent en même temps se gênent, et une décision n'a pas d'adresse à citer.
