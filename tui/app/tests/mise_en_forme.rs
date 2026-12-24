//! La version terminal lit la mise en forme des messages avec les mêmes limites
//! que l'app : la copie `src-tauri/ruma-html`, prise par le `[patch]` de
//! `tui/Cargo.toml`. La conversation elle-même est essayée du côté de l'app
//! (`src-tauri/src/matrix/formatting_tests.rs`), avec le même moteur.

use matrix_sdk::ruma::{
    events::room::message::{MessageType, TextMessageEventContent},
    html::{HtmlSanitizerMode, RemoveReplyFallback},
};

/// Un message comme le SDK le prépare pour la conversation.
fn lu(html: &str) -> String {
    let mut message = MessageType::Text(TextMessageEventContent::html("texte", html));
    message.sanitize(HtmlSanitizerMode::Compat, RemoveReplyFallback::Yes);
    let MessageType::Text(texte) = message else { unreachable!() };
    texte.formatted.unwrap().body
}

#[test]
fn copie_de_ruma_html_prise() {
    let verrou = include_str!("../../Cargo.lock").replace("\r\n", "\n");
    let trouves: Vec<&str> =
        verrou.split("[[package]]\n").filter(|paquet| paquet.starts_with("name = \"ruma-html\"\n")).collect();
    assert_eq!(trouves.len(), 1, "une seule version de ruma-html attendue : {trouves:?}");
    // Prise par git dans ce dépôt ; laissée de côté, sa source serait crates.io.
    // `outils/copies-ruma.sh` vérifie que ce commit porte bien le dossier d'ici.
    assert!(
        trouves[0].contains("\nsource = \"git+https://github.com/SocialGouv-OpenSource/alpaga?rev="),
        "copie laissée de côté (src-tauri/ruma-html/COPIE.md) : {}",
        trouves[0]
    );
}

#[test]
fn mise_en_forme_limitee() {
    let long = "<p>Bonjour <b>à tous</b></p>".repeat(2_000);
    assert!(lu(&long) == long, "un long message reste entier");
    let trop = lu(&format!("<p>Début</p>{}<p>Fin</p>", "<br>".repeat(30_000)));
    assert!(trop.starts_with("<p>Début</p><br>") && !trop.contains("Fin"), "{} octets", trop.len());
}
