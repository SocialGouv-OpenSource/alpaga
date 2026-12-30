//! Lancer iterion sur un système dont le bac de processus n'est pas encore en
//! place (ADR 0003) : Windows (#1310). Rien n'y confine iterion. Sous Linux,
//! `confine.rs` prend la place de ce fichier, et `seatbelt.rs` sur Mac.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Child, Command},
};

use anyhow::{Context, Result};

/// Ce qu'un lancement d'iterion peut toucher : tout, ici.
pub(super) struct Bounds {
    engine: PathBuf,
}

impl Bounds {
    pub(super) fn version(engine: &Path) -> Self {
        Self { engine: engine.to_owned() }
    }

    pub(super) fn workflow(
        engine: &Path,
        _work: &Path,
        _service: &str,
        _envs: &[(OsString, OsString)],
    ) -> Result<Self> {
        Ok(Self::version(engine))
    }

    pub(super) fn program(&self) -> Result<Command> {
        Ok(Command::new(&self.engine))
    }
}

/// Rien n'est exigé de ce système.
pub(super) fn refusal() -> Option<&'static str> {
    None
}

pub(super) fn spawn(mut command: Command, _bounds: &Bounds) -> Result<Child> {
    command.spawn().context("lancement d'iterion")
}
