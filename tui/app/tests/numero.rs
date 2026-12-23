//! alpaga-tui affiche le numéro de l'app (#1180) : le binaire lui-même, comparé
//! à `src-tauri/tauri.conf.json`.

use std::process::Command;

use alpaga_tui::{etat::Appli, vue};
use ratatui::{Terminal, backend::TestBackend};

fn numero_de_l_app() -> String {
    let configuration: serde_json::Value =
        serde_json::from_str(include_str!("../../../src-tauri/tauri.conf.json")).unwrap();
    configuration["version"].as_str().unwrap().to_owned()
}

fn reponse(argument: &str) -> String {
    let sortie = Command::new(env!("CARGO_BIN_EXE_alpaga-tui")).arg(argument).output().unwrap();
    assert!(sortie.status.success(), "{argument} : {sortie:?}");
    String::from_utf8(sortie.stdout).unwrap()
}

#[test]
fn le_binaire_repond_le_numero_de_l_app() {
    let numero = numero_de_l_app();
    for argument in ["--version", "-V"] {
        assert_eq!(reponse(argument), format!("alpaga-tui {numero}\n"));
    }
    let aide = reponse("--help");
    assert!(aide.starts_with(&format!("alpaga-tui {numero} : ")), "{aide}");
}

/// Dans la fenêtre « ? », même dans un petit terminal.
#[test]
fn l_aide_montre_le_numero_de_l_app() {
    let mut appli = Appli::new();
    appli.aide = true;
    let mut terminal = Terminal::new(TestBackend::new(60, 24)).unwrap();
    terminal.draw(|frame| vue::dessiner(frame, &appli)).unwrap();
    let ecran: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
    assert!(ecran.contains(&format!("Touches · alpaga-tui {} ", numero_de_l_app())), "{ecran}");
}
