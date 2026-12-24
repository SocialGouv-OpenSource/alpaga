//! Le numéro qu'affiche alpaga-tui est celui de l'app.
include!("../numero.rs");

fn main() {
    numero_de_l_app();
    println!("cargo::rerun-if-changed=build.rs");
}
