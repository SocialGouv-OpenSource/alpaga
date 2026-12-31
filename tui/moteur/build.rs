//! Les conditions de compilation du moteur hors de l'app : `sans_tauri`, et
//! `desktop` ou `mobile`, que pose d'habitude le script de build de Tauri. Et le
//! numéro de l'app, que le moteur donne aux sites dont il lit l'aperçu.
include!("../numero.rs");

fn main() {
    numero_de_l_app();
    println!("cargo::rustc-check-cfg=cfg(sans_tauri)");
    println!("cargo::rustc-check-cfg=cfg(desktop)");
    println!("cargo::rustc-check-cfg=cfg(mobile)");
    // Une fonction de l'app, que le moteur sans Tauri n'a pas (`matrix/digest.rs`).
    println!("cargo::rustc-check-cfg=cfg(feature, values(\"synthese\"))");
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
