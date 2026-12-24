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
    check_confirm_page();
}

/// L'app livrée (sans `dev`) sur le bureau embarque la page de la fenêtre de
/// confirmation : sans elle, Tauri servirait `index.html` à sa place, l'app
/// principale sous l'étiquette qui décide. `npm run build` la produit
/// (`vite.config.ts`).
fn check_confirm_page() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if matches!(os.as_str(), "ios" | "android") || tauri_build::is_dev() {
        return;
    }
    let page = std::path::Path::new("../dist/confirmer-adresse.html");
    println!("cargo::rerun-if-changed={}", page.display());
    if !page.is_file() {
        println!(
            "cargo::error={} absent : la fenêtre de confirmation de l'adresse de la synthèse n'aurait pas sa page. Lancer `npm run build` d'abord.",
            page.display()
        );
    }
}
