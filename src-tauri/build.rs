fn main() {
    // `sans_tauri` : posé par `tui/moteur`, qui compile le moteur sans Tauri
    // pour la TUI (#635). Jamais dans l'app.
    println!("cargo::rustc-check-cfg=cfg(sans_tauri)");
    tauri_build::build()
}
