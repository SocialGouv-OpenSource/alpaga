# Copie de ruma-events

`ruma-events` décrit les événements Matrix. Le SDK Matrix et Alpaga passent tous les deux par lui. Cette copie change une règle des appels de groupe : une durée hors limites compte comme terminée. `[patch.crates-io]` la fait prendre à l'app (`src-tauri/Cargo.toml`) et à la version terminal (`tui/Cargo.toml`).

- **Origine** : [ruma-events 0.36.0](https://crates.io/crates/ruma-events/0.36.0), dépôt [ruma/ruma](https://github.com/ruma/ruma), commit `94200a9f6db48a55a235259c3de455942c2f9a5f`, dossier `crates/ruma-events`.
- **Licence** : MIT, dans `LICENSE`, reprise du même commit.

## Ce qui change

- `src/call/member/member_data.rs`, et lui seul : `expires_ts` calcule la fin en millisecondes et rend `None` au-delà des limites ; `is_expired` répond alors que c'est terminé. Ces lignes portent le mot « Alpaga ».
- `Cargo.toml` : sans les essais du dossier `tests`, la mesure de vitesse, ni leurs dépendances.

Une durée ordinaire donne le même résultat qu'avec l'original.

La copie est provisoire : elle part dès que l'original traite ce cas.

## Mettre à jour matrix-sdk ou ruma

Si la nouvelle version demande un autre `ruma-events`, cargo laisse cette copie de côté avec un simple avertissement. Deux essais échouent alors : `expired_calls_tests.rs` (app) et `duree_des_appels.rs` (version terminal). Il faut :

1. reprendre ici la source de la nouvelle version, avec son commit et sa licence ;
2. y remettre le changement ci-dessus, ou retirer la copie et les deux `[patch.crates-io]` si l'original traite ce cas ;
3. lancer `tui/aligner-versions.sh`.

`cargo audit` ne suit pas une copie : regarder aussi les alertes de ruma-events.
