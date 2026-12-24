//! Un relais entre `moteur.rs` et `ct2rs-sys` : il compte les jetons, sépare au besoin les deux
//! temps du calcul, et permet d'essayer un réglage sans copier ni modifier `moteur.rs`.
//! Avec le réglage par défaut, tout passe tel quel : c'est la mesure de l'app.

use std::{
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::Result;
pub use ct2::{ComputeType, Config, Device, StorageView, WhisperOptions};

#[derive(Clone, Copy, Default)]
pub struct Reglage {
    /// Largeur du faisceau, au lieu de celle de `moteur.rs`.
    pub faisceau: Option<usize>,
    /// Textes candidats rendus, au lieu d'un seul.
    pub candidats: Option<usize>,
    /// Calcule l'écoute à part, pour la chronométrer.
    pub separe: bool,
}

/// Ce que le dernier calcul a coûté.
#[derive(Clone, Copy, Default)]
pub struct Releve {
    pub jetons: usize,
    /// Textes candidats rendus.
    pub candidats: usize,
    pub ecoute: Duration,
    pub ecriture: Duration,
}

pub static REGLAGE: Mutex<Reglage> = Mutex::new(Reglage { faisceau: None, candidats: None, separe: false });
pub static RELEVE: Mutex<Releve> =
    Mutex::new(Releve { jetons: 0, candidats: 0, ecoute: Duration::ZERO, ecriture: Duration::ZERO });

pub struct Whisper(ct2::Whisper);

impl Whisper {
    pub fn new(dossier: &Path, config: Config) -> Result<Self> {
        Ok(Self(ct2::Whisper::new(dossier, config)?))
    }

    pub fn generate(
        &self,
        son: &StorageView,
        debut: &[Vec<String>],
        options: &WhisperOptions,
    ) -> Result<Vec<ct2::WhisperGenerationResult>> {
        let reglage = *REGLAGE.lock().unwrap();
        let mut options = options.clone();
        if let Some(faisceau) = reglage.faisceau {
            options.beam_size = faisceau;
        }
        if let Some(candidats) = reglage.candidats {
            options.num_hypotheses = candidats;
        }
        let depart = Instant::now();
        let ecoute = if reglage.separe { Some(self.0.encode(son, false)?) } else { None };
        let ecoutee = depart.elapsed();
        let resultats = self.0.generate(ecoute.as_ref().unwrap_or(son), debut, &options)?;
        *RELEVE.lock().unwrap() = Releve {
            jetons: resultats.first().and_then(|r| r.sequences.first()).map_or(0, Vec::len),
            candidats: resultats.first().map_or(0, |r| r.sequences.len()),
            ecoute: ecoutee,
            ecriture: depart.elapsed() - ecoutee,
        };
        Ok(resultats)
    }
}
