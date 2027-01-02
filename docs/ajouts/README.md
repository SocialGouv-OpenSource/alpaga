# Lignes à ajouter au guide et à la recette

Une PR qui ajoute une ligne à [guide.md](../guide.md) ou à [recette.md](../recette.md) ne touche pas ces deux fichiers : elle pose ici le sien, qui porte le numéro du ticket, comme `1933.md`. Deux PR ne se croisent alors plus.

À chaque version, `outils/preparer-version.sh` range les lignes dans leur section et efface les fichiers.

## La forme

```markdown
# guide : Écrire et lire des messages
- **Citer un canal.** Tapez « # » et le début de son nom.

# recette : Messages
après : Mention d’une personne invitée
- [ ] Citer un canal (#1812) : « # » puis un nom ouvre la liste.
```

- **Le titre** dit le document, puis la section, écrite comme dans le document.
- **« après : »** est facultatif. Il donne le début de la ligne à suivre, sans sa mise en forme. Sans lui, les lignes vont à la fin de la liste de la section.
- **Une ligne en retrait** (`  - …`) complète une autre ligne : « après : » dit laquelle.

Pour voir si tout se rangerait, sans rien écrire :

```bash
node outils/ranger-ajouts.mjs --verifier
```

La vérification « Ajouts au guide et à la recette » fait de même sur la PR.

## Ce qui ne passe pas par ici

Une phrase à corriger se corrige sur place, dans le document. Une nouvelle section aussi.
