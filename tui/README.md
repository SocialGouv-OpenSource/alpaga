# Alpaga dans le terminal

Une version d'Alpaga pour le terminal (#635), sur le moteur Rust de l'app, sans Tauri ni WebKit : sous Linux, elle n'exige ni GTK ni WebKit.

- `moteur/` : la crate `alpaga-moteur`. Elle compile les fichiers du moteur là où ils sont, dans `src-tauri/src`, depuis `src-tauri/src/moteur.rs`. Son `build.rs` pose `sans_tauri`, qui retire ce qui touche Tauri.
- `tauri-tokio/` : `tauri::async_runtime` sur tokio, renommée `tauri` pour le seul moteur.
- `Cargo.lock` suit les versions de `src-tauri/Cargo.lock`. Pour le réaligner : `./aligner-versions.sh`.

La vérification est le workflow `TUI` (`.github/workflows/tui.yml`).

Si une PR du moteur casse la compilation de la TUI, le correctif est un `#[cfg(not(sans_tauri))]` sur ce qui touche Tauri.
