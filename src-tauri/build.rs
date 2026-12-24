fn main() {
    // `sans_tauri` : posé par `tui/moteur`, qui compile le moteur sans Tauri
    // pour la TUI (#635). Jamais dans l'app.
    println!("cargo::rustc-check-cfg=cfg(sans_tauri)");
    println!("cargo::rustc-env=ALPAGA_IDENTIFIANT={}", identifiant());
    tauri_build::build()
}

/// L'identifiant de l'app (`src/identite.rs`), lu comme Tauri le lit : la
/// configuration donnée au build (`tauri build --config`, que l'outil de Tauri
/// met dans `TAURI_CONFIG`), sinon `tauri.conf.json`. `tauri_build` fait
/// recompiler quand l'une ou l'autre change.
fn identifiant() -> String {
    let lu = |texte: &str| {
        let configuration: serde_json::Value = serde_json::from_str(texte).expect("configuration de Tauri lisible");
        configuration["identifier"].as_str().map(str::to_owned)
    };
    std::env::var("TAURI_CONFIG").ok().and_then(|texte| lu(&texte)).unwrap_or_else(|| {
        let fichier = std::fs::read_to_string("tauri.conf.json").expect("tauri.conf.json");
        lu(&fichier).expect("« identifier » dans tauri.conf.json")
    })
}
