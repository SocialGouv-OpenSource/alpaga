//! Lancer un workflow d'iterion (#1021) : la commande construite, le dossier
//! de travail, l'arrêt par la poignée et au délai dur, la lecture de l'issue,
//! la liste des modèles. Sans réseau ni vrai iterion : un faux iterion est un
//! script `sh`, un faux service un serveur sur la boucle locale.
//!
//! Les aides de ce fichier servent aussi aux essais de la synthèse
//! (`matrix/digest`), qui lancent les mêmes faux iterion. Un faux iterion
//! n'existe que sur Mac et Linux : ce qui s'en sert est sous `cfg(unix)`.

// squelette #1021 : à retirer par le lot A, une fois les corps écrits
#![allow(unused_variables, dead_code)]

#[cfg(unix)]
use std::path::{Path, PathBuf};

/// Ce qu'un service écrirait dans son erreur, et que [`failing`] fait dire à
/// iterion sur sa sortie : rien du moteur ne doit le répéter.
#[cfg(unix)]
pub(crate) const SAID_ON_STDOUT: &str = "texte-factice-du-service-sur-la-sortie";
/// La même chose sur la sortie d'erreur du faux iterion.
#[cfg(unix)]
pub(crate) const SAID_ON_STDERR: &str = "texte-factice-du-service-sur-la-sortie-d-erreur";

/// Un faux iterion : un script `sh` exécutable posé dans `dir`, qui reçoit les
/// arguments et l'environnement d'un vrai lancement. Rend son chemin.
#[cfg(unix)]
pub(crate) fn fake_engine(dir: &Path, script: &str) -> PathBuf {
    todo!()
}

/// Le script d'un faux iterion qui réussit : il range `output` comme sortie
/// du nœud `node` dans le `run.json` de son `--store-dir`, puis dit
/// `finished` sur sa sortie.
#[cfg(unix)]
pub(crate) fn finishing(node: &str, output: &serde_json::Value) -> String {
    todo!()
}

/// Le même, qui copie d'abord dans `to` la recette reçue (`--recipe`) : ce
/// que le moteur a donné à iterion, et la preuve qu'il a été lancé.
#[cfg(unix)]
pub(crate) fn keeping_recipe(to: &Path, node: &str, output: &serde_json::Value) -> String {
    todo!()
}

/// Le script d'un faux iterion qui échoue : deux documents sur sa sortie, le
/// premier `failed` avec [`SAID_ON_STDOUT`] dans son champ `error`,
/// [`SAID_ON_STDERR`] sur sa sortie d'erreur, et le code de retour 1.
#[cfg(unix)]
pub(crate) fn failing() -> String {
    todo!()
}

/// Le script d'un faux iterion qui ne finit pas : il écrit son numéro de
/// processus dans `pid`, puis dort.
#[cfg(unix)]
pub(crate) fn sleeping(pid: &Path) -> String {
    todo!()
}

/// Le processus dont `pid` garde le numéro (voir [`sleeping`]) tourne encore.
/// Un processus fini mais pas encore relevé ne compte pas ; sans fichier, il
/// n'a pas été lancé.
#[cfg(unix)]
pub(crate) fn running(pid: &Path) -> bool {
    todo!()
}

/// Le vrai binaire épinglé de ce poste, téléchargé depuis GitHub et vérifié
/// comme à l'installation, pour les essais `vrai_iterion_*`.
#[cfg(unix)]
pub(crate) async fn real_engine() -> PathBuf {
    todo!()
}
