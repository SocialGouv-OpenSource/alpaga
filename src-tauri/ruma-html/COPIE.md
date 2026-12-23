# Copie de ruma-html

`ruma-html` lit la mise en forme (HTML) des messages. Le SDK Matrix et Alpaga passent tous les deux par lui. Cette copie ajoute des limites à cette lecture. `[patch.crates-io]` la fait prendre à l'app (`src-tauri/Cargo.toml`) et à la version terminal (`tui/Cargo.toml`).

- **Origine** : [ruma-html 0.10.0](https://crates.io/crates/ruma-html/0.10.0), dépôt [ruma/ruma](https://github.com/ruma/ruma), commit `b2cea7fbbb14f92b88c906b403a28e8a11373458`, dossier `crates/ruma-html`.
- **Licence** : MIT, dans `LICENSE`, reprise du même commit.

## Ce qui change

- `src/html/limits.rs`, nouveau : les limites, et la libération de l'arbre sans récursion.
- `src/html.rs` : `Html::parse` lit une balise à la fois et s'arrête à la limite ; `create_element` compte les éléments. Ces lignes portent le mot « Alpaga » ou appellent `limits`.
- `Cargo.toml` : sans les essais d'origine ni leurs dépendances.

Un message ordinaire donne le même résultat qu'avec l'original. Un message qui dépasse la limite garde son début.

## Changer une copie

L'app et la version terminal ne compilent pas ce dossier : elles prennent les trois copies (`ruma-html`, `ruma-events`, `ruma-common`) par git, à un commit fixe de ce dépôt. `outils/copies-ruma.sh` refuse un dossier différent de ce commit. Dans une seule PR :

1. changer le dossier, et le commiter ;
2. garder ce commit joignable par un tag, avec le numéro suivant : `git tag copies-ruma-2`, puis `git push origin copies-ruma-2` ;
3. écrire ses 40 caractères (`git rev-parse HEAD`) dans les trois lignes `rev` de `src-tauri/Cargo.toml` et de `tui/Cargo.toml` ;
4. lancer `cargo metadata --format-version 1 > /dev/null` dans `src-tauri`, puis dans `tui` : les deux `Cargo.lock` suivent. Vérifier par `outils/copies-ruma.sh`, et commiter.

Un tag ne se déplace pas et ne se supprime pas : les versions déjà publiées en ont besoin pour être reconstruites. Pour essayer un changement avant de le commiter, remettre le temps de l'essai `{ path = "…" }` à la place de `{ git = …, rev = … }`.

## Mettre à jour matrix-sdk ou ruma

Si la nouvelle version demande un autre `ruma-html`, cargo laisse cette copie de côté avec un simple avertissement. Deux essais échouent alors : `formatting_tests.rs` (app) et `mise_en_forme.rs` (version terminal). Il faut :

1. reprendre ici la source de la nouvelle version, avec son commit et sa licence ;
2. y remettre les changements ci-dessus, ou retirer la copie et les deux `[patch.crates-io]` si l'original a ses propres limites ;
3. prendre ce nouveau commit, comme dans « Changer une copie », puis lancer `tui/aligner-versions.sh`.

`cargo audit` ne suit pas une copie : regarder aussi les alertes de ruma-html.
