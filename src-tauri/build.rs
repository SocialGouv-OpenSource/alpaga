fn main() {
    // `sans_tauri` : posé par `tui/moteur`, qui compile le moteur sans Tauri
    // pour la TUI (#635). Jamais dans l'app.
    println!("cargo::rustc-check-cfg=cfg(sans_tauri)");
    println!("cargo::rustc-env=ALPAGA_IDENTIFIANT={}", identifiant());
    // Le greffon intégré de la fenêtre de confirmation de l'adresse de la
    // synthèse (`src/digest_confirm.rs`) : ses permissions `allow-pending` et
    // `allow-decide` sont générées ici, et seule la capacité
    // `capabilities/digest-confirm.json` les accorde.
    let attributes = tauri_build::Attributes::new()
        .plugin("digest-confirm", tauri_build::InlinedPlugin::new().commands(&["pending", "decide"]));
    check_call_page();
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

/// L'app pour Mac joint la page d'appel à ses ressources (`tauri.macos.conf.json`), que
/// `npm run build` produit (`vite.config.appel.ts`). Une app livrée sans elle n'ouvrirait aucun
/// appel : la construction s'arrête. En développement et pour les essais, un dossier vide
/// suffit, pour que cargo se passe de Node.
fn check_call_page() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let page = std::path::Path::new("../dist-appel");
    if tauri_build::is_dev() {
        // Sans le dossier, Tauri refuse ses ressources.
        if let Err(error) = std::fs::create_dir_all(page) {
            println!("cargo::warning=dossier de la page d'appel non créé : {error}");
        }
        return;
    }
    let index = page.join("index.html");
    println!("cargo::rerun-if-changed={}", index.display());
    if !index.is_file() {
        println!(
            "cargo::error={} absent : l'app n'aurait pas sa page d'appel. Lancer `npm run build` d'abord.",
            index.display()
        );
    }
    // Le fil de chiffrement est un fichier à part (`vite.config.appel.ts`) : sans lui, la page
    // n'entrerait dans aucun appel.
    let assets = page.join("assets");
    println!("cargo::rerun-if-changed={}", assets.display());
    let worker = std::fs::read_dir(&assets).into_iter().flatten().flatten().any(|file| {
        let name = file.file_name();
        let name = name.to_string_lossy();
        name.starts_with("livekit-client.e2ee.worker-") && name.ends_with(".js")
    });
    if !worker {
        println!(
            "cargo::error={} : le fil de chiffrement manque à la page d'appel. Relancer `npm run build`.",
            assets.display()
        );
    }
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

fn essai_jetable() { erreur de compilation voulue }
