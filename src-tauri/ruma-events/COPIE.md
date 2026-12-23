# Copie de ruma-events

`ruma-events` décrit les événements Matrix. Le SDK Matrix et Alpaga passent tous les deux par lui. Cette copie change une règle des appels de groupe : une durée hors limites compte comme terminée. `[patch.crates-io]` la fait prendre à l'app (`src-tauri/Cargo.toml`) et à la version terminal (`tui/Cargo.toml`).

- **Origine** : [ruma-events 0.36.0](https://crates.io/crates/ruma-events/0.36.0), dépôt [ruma/ruma](https://github.com/ruma/ruma), commit `94200a9f6db48a55a235259c3de455942c2f9a5f`, dossier `crates/ruma-events`.
- **Licence** : MIT, dans `LICENSE`, reprise du même commit.

## Ce qui change

- `src/call/member/member_data.rs`, et lui seul : `expires_ts` calcule la fin en millisecondes et rend `None` au-delà des limites ; `is_expired` répond alors que c'est terminé. Ces lignes portent le mot « Alpaga ».
- `Cargo.toml` : sans les essais du dossier `tests`, la mesure de vitesse, ni leurs dépendances.

Une durée ordinaire donne le même résultat qu'avec l'original.

La copie est provisoire : elle part dès que l'original traite ce cas.

## Changer une copie

L'app et la version terminal ne compilent pas ce dossier : elles prennent les trois copies (`ruma-html`, `ruma-events`, `ruma-common`) par git, à un commit fixe de ce dépôt. `outils/copies-ruma.sh` refuse un dossier différent de ce commit. Dans une seule PR :

1. changer le dossier, et le commiter ;
2. garder ce commit joignable par un tag, avec le numéro suivant : `git tag copies-ruma-2`, puis `git push origin copies-ruma-2` ;
3. écrire ses 40 caractères (`git rev-parse HEAD`) dans les trois lignes `rev` de `src-tauri/Cargo.toml` et de `tui/Cargo.toml` ;
4. lancer `cargo metadata --format-version 1 > /dev/null` dans `src-tauri`, puis dans `tui` : les deux `Cargo.lock` suivent. Vérifier par `outils/copies-ruma.sh`, et commiter.

Un tag ne se déplace pas et ne se supprime pas : les versions déjà publiées en ont besoin pour être reconstruites. Pour essayer un changement avant de le commiter, remettre le temps de l'essai `{ path = "…" }` à la place de `{ git = …, rev = … }`.

## Mettre à jour matrix-sdk ou ruma

Si la nouvelle version demande un autre `ruma-events`, cargo laisse cette copie de côté avec un simple avertissement. Deux essais échouent alors : `expired_calls_tests.rs` (app) et `duree_des_appels.rs` (version terminal). Il faut :

1. reprendre ici la source de la nouvelle version, avec son commit et sa licence ;
2. y remettre le changement ci-dessus, ou retirer la copie et les deux `[patch.crates-io]` si l'original traite ce cas ;
3. prendre ce nouveau commit, comme dans « Changer une copie », puis lancer `tui/aligner-versions.sh`.

`cargo audit` ne suit pas une copie : regarder aussi les alertes de ruma-events.
