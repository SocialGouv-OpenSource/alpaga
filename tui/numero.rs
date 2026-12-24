/// Donne à la crate le numéro de version de l'app (#1180), lu dans
/// `src-tauri/tauri.conf.json` : `CARGO_PKG_VERSION` le porte, au lieu du 0.1.0 de son
/// Cargo.toml. Une version ne change ainsi aucun fichier de `tui/`. Inclus par le `build.rs`
/// de `app` et de `moteur`.
fn numero_de_l_app() {
    let fichier = concat!(env!("CARGO_MANIFEST_DIR"), "/../../src-tauri/tauri.conf.json");
    let configuration = std::fs::read_to_string(fichier).expect("src-tauri/tauri.conf.json");
    // La ligne que `outils/preparer-version.sh` remplace.
    let numero = configuration
        .lines()
        .find_map(|ligne| ligne.strip_prefix("  \"version\": \"")?.split('"').next())
        .expect("« version » dans src-tauri/tauri.conf.json");
    println!("cargo::rustc-env=CARGO_PKG_VERSION={numero}");
    println!("cargo::rerun-if-changed={fichier}");
    println!("cargo::rerun-if-changed=../numero.rs");
}
