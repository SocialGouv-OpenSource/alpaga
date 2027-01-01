//! Lancer iterion sur un système dont le bac de processus n'est pas encore en
//! place (ADR 0003) : Windows (#1310) et Mac (#1315). Rien n'y confine iterion.
//! Sous Linux, `confine.rs` prend la place de ce fichier.

use std::{
    ffi::OsString,
    path::Path,
    process::{Child, Command},
};

use anyhow::{Context, Result};

/// Ce qu'un lancement d'iterion peut toucher : tout, ici.
pub(super) struct Bounds;

impl Bounds {
    pub(super) fn version(_engine: &Path) -> Self {
        Self
    }

    pub(super) fn workflow(
        _engine: &Path,
        _work: &Path,
        _service: &str,
        _envs: &[(OsString, OsString)],
    ) -> Result<Self> {
        Ok(Self)
    }
}

/// Rien n'est exigé de ce système.
pub(super) fn refusal() -> Option<&'static str> {
    None
}

pub(super) fn spawn(mut command: Command, _bounds: &Bounds) -> Result<Child> {
    command.spawn().context("lancement d'iterion")
}
