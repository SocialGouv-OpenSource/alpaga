# Copie de ruma-common

`ruma-common` porte ce que les autres bibliothèques de ruma partagent, dont les règles de notification. Le SDK Matrix et Alpaga passent tous les deux par lui. Cette copie change la lecture d'un événement pour ces règles : un événement illisible ne déclenche rien, et un long message se lit en entier. `[patch.crates-io]` la fait prendre à l'app (`src-tauri/Cargo.toml`) et à la version terminal (`tui/Cargo.toml`).

- **Origine** : [ruma-common 0.21.0](https://crates.io/crates/ruma-common/0.21.0), dépôt [ruma/ruma](https://github.com/ruma/ruma), commit `dac7be206b95ee0bb103e156c490908c4354d4b9`, dossier `crates/ruma-common`.
- **Licence** : MIT, dans `LICENSE`, reprise du même commit.

## Ce qui change

Les lignes changées portent le mot « Alpaga », ou suivent une ligne qui le porte.

- `src/push/condition/flattened_json.rs` : `try_from_raw` rend `None` si l'événement est illisible, ou si le total de ses chemins dépasse `MAX_PATHS_LEN` (1 Mio). `from_raw` rend alors un résultat vide.
- `src/push.rs` : `get_match` s'arrête sur un événement illisible, sans appliquer aucune règle. Un résultat vide ne suffirait pas : la règle « tous les messages » d'un salon ne regarde que le salon.
- `src/push/condition.rs` : `matches_word`, qui cherche un mot dans un message, avance par une boucle. L'original se rappelle lui-même après chaque mot.
- `Cargo.toml` : sans les essais du dossier `tests`.

Un événement ordinaire donne le même résultat qu'avec l'original, y compris près de la taille maximale : comparé sur deux millions d'événements au hasard.

La copie est provisoire : elle part dès que l'original traite ce cas.

## Mettre à jour matrix-sdk ou ruma

Si la nouvelle version demande un autre `ruma-common`, cargo laisse cette copie de côté avec un simple avertissement. Deux essais échouent alors : `unreadable_events_tests.rs` (app) et `evenements_illisibles.rs` (version terminal). Il faut :

1. reprendre ici la source de la nouvelle version, avec son commit et sa licence ;
2. y remettre les changements ci-dessus, ou retirer la copie et les deux `[patch.crates-io]` si l'original traite ce cas ;
3. lancer `tui/aligner-versions.sh`.

`cargo audit` ne suit pas une copie : regarder aussi les alertes de ruma-common.
