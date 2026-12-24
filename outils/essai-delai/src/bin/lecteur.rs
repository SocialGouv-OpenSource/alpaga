//! Lit des phrases à la demande, pour l'essai de justesse (`outils/essai-justesse`) : une demande
//! JSON par ligne sur l'entrée, une réponse par ligne sur la sortie. Ni micro ni réseau.
//!
//! Usage : lecteur <dossier du modèle>

use std::{io::Write, path::Path, time::Instant};

use anyhow::{Context, Result};
use serde_json::{Value, json};

#[path = "../../../../src-tauri/src/parc/voix/moteur.rs"]
mod moteur;
#[allow(dead_code)] // les relevés de temps ne servent qu'au banc
#[path = "../relais.rs"]
mod relais;

extern crate self as ct2rs_sys;
pub use relais::{ComputeType, Config, Device, StorageView, Whisper, WhisperOptions};

fn main() -> Result<()> {
    let modele = std::env::args().nth(1).context("usage : lecteur <dossier du modèle>")?;
    // Le choix de l'app (`run` dans voix.rs).
    let fils = std::thread::available_parallelism().map_or(4, usize::from).min(6);
    let moteur = moteur::Engine::load(Path::new(&modele), fils)?;
    for ligne in std::io::stdin().lines() {
        let demande: Value = serde_json::from_str(&ligne?)?;
        let nombre = |cle: &str| demande[cle].as_u64().map(|n| n as usize);
        // Des échantillons bruts, 16 kHz, 16 bits, déjà découpés par `phrases.js`.
        let octets = std::fs::read(demande["son"].as_str().context("son absent")?)?;
        let son: Vec<i16> = octets.as_chunks::<2>().0.iter().map(|paire| i16::from_le_bytes(*paire)).collect();
        *relais::REGLAGE.lock().unwrap() = relais::Reglage {
            faisceau: nombre("faisceau"),
            candidats: nombre("candidats"),
            images: nombre("images"),
            separe: false,
        };
        let depart = Instant::now();
        let texte = moteur.transcribe(&son, demande["indices"].as_str().unwrap_or_default())?;
        println!("{}", json!({ "texte": texte, "secondes": depart.elapsed().as_secs_f64() }));
        std::io::stdout().flush()?;
    }
    Ok(())
}
