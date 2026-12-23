# Copie de ruma-html

`ruma-html` lit la mise en forme (HTML) des messages. Le SDK Matrix et Alpaga passent tous les deux par lui. Cette copie ajoute des limites à cette lecture. `[patch.crates-io]` la fait prendre à l'app (`src-tauri/Cargo.toml`) et à la version terminal (`tui/Cargo.toml`).

- **Origine** : [ruma-html 0.10.0](https://crates.io/crates/ruma-html/0.10.0), dépôt [ruma/ruma](https://github.com/ruma/ruma), commit `b2cea7fbbb14f92b88c906b403a28e8a11373458`, dossier `crates/ruma-html`.
- **Licence** : MIT, dans `LICENSE`, reprise du même commit.

## Ce qui change

- `src/html/limits.rs`, nouveau : les limites, et la libération de l'arbre sans récursion.
- `src/html.rs` : `Html::parse` lit une balise à la fois et s'arrête à la limite ; `create_element` compte les éléments. Ces lignes portent le mot « Alpaga » ou appellent `limits`.
- `Cargo.toml` : sans les essais d'origine ni leurs dépendances.

Un message ordinaire donne le même résultat qu'avec l'original. Un message qui dépasse la limite garde son début.

## Mettre à jour matrix-sdk ou ruma

Si la nouvelle version demande un autre `ruma-html`, cargo laisse cette copie de côté avec un simple avertissement. Deux essais échouent alors : `formatting_tests.rs` (app) et `mise_en_forme.rs` (version terminal). Il faut :

1. reprendre ici la source de la nouvelle version, avec son commit et sa licence ;
2. y remettre les changements ci-dessus, ou retirer la copie et les deux `[patch.crates-io]` si l'original a ses propres limites ;
3. lancer `tui/aligner-versions.sh`.

`cargo audit` ne suit pas une copie : regarder aussi les alertes de ruma-html.
