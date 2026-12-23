//! Les conditions de compilation du moteur hors de l'app : `sans_tauri`, et
//! `desktop` ou `mobile`, que pose d'habitude le script de build de Tauri.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(sans_tauri)");
    println!("cargo::rustc-check-cfg=cfg(desktop)");
    println!("cargo::rustc-check-cfg=cfg(mobile)");
    // La version d'essai des appels est une feature de l'app, jamais de la TUI.
    println!("cargo::rustc-check-cfg=cfg(feature, values(\"essai-appel\"))");
    println!("cargo::rustc-cfg=sans_tauri");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if matches!(os.as_str(), "ios" | "android") {
        println!("cargo::rustc-cfg=mobile");
    } else {
        println!("cargo::rustc-cfg=desktop");
    }
    // La racine de la crate est dans `src-tauri/src`.
    println!("cargo::rerun-if-changed=build.rs");
}
