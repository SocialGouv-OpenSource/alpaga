//! Parcours d'essai (branche jetable) : à la place du moteur de reconnaissance, dans la seule
//! seconde compilation sous Windows. Il se dit prêt et n'entend rien : le parcours éprouve la
//! coupure du micro, pas la reconnaissance. Ni C++ à compiler, ni modèle à télécharger.

use std::path::Path;

use anyhow::Result;

pub const RATE: usize = 16_000;
pub const MAX_SECONDS: usize = 13;

pub struct Engine;

impl Engine {
    pub fn load(_folder: &Path, _threads: usize) -> Result<Self> {
        Ok(Self)
    }

    pub fn transcribe(&self, _sound: &[i16], _hints: &str) -> Result<String> {
        Ok(String::new())
    }
}
