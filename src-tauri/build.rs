fn main() {
    // `sans_tauri` : posé par `tui/moteur`, qui compile le moteur sans Tauri
    // pour la TUI (#635). Jamais dans l'app.
    println!("cargo::rustc-check-cfg=cfg(sans_tauri)");
    // Le greffon intégré de la fenêtre de confirmation de l'adresse de la
    // synthèse (`src/digest_confirm.rs`) : ses permissions `allow-pending` et
    // `allow-decide` sont générées ici, et seule la capacité
    // `capabilities/digest-confirm.json` les accorde.
    let attributes = tauri_build::Attributes::new()
        .plugin("digest-confirm", tauri_build::InlinedPlugin::new().commands(&["pending", "decide"]));
    if let Err(error) = tauri_build::try_build(attributes) {
        println!("{error:#}");
        std::process::exit(1);
    }
}
