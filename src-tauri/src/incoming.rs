//! iPhone : ce qu'une autre app partage vers Alpaga (#962). L'extension de
//! partage (`gen/apple/ShareExtension`) le range dans le dossier du groupe
//! d'apps, après l'avoir contrôlé ; la page le lit ici, puis le fait effacer.
//! Android a la même description et les mêmes contrôles (`IncomingShares.kt`).
//!
//! Un dossier par partage : `recu/<identifiant>/`. L'extension y écrit sa
//! description, `partage.json`, en dernier et d'un coup. Sans elle, la copie est
//! en cours si `vivant` vient d'être touché ; sinon elle a été coupée. Ni l'une
//! ni l'autre ne prend de verrou : iOS arrête une app suspendue qui en tient un
//! dans un dossier de groupe.

use std::fs;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

const MANIFEST: &str = "partage.json";
const ALIVE: &str = "vivant";
const LIMIT: &str = "limite";

/// L'extension touche `vivant` toutes les deux secondes.
const SILENT: Duration = Duration::from_secs(10);

/// Fichiers retenus dans un partage, et morceau rendu à la page.
const MAX_FILES: usize = 20;
const CHUNK: u64 = 1024 * 1024;

/// Un identifiant donné par l'extension : jamais un chemin.
fn is_id(name: &str) -> bool {
    name.len() == 36 && name.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

enum State {
    /// Complet : le moment de sa réception, et sa description.
    Ready(u64, String),
    /// L'extension le copie encore.
    Receiving,
    /// Copie coupée : iOS a arrêté l'extension.
    Lost,
    /// Illisible pour l'instant : l'iPhone est verrouillé.
    Locked,
}

fn state(dir: &Path, id: &str) -> State {
    let text = match fs::read_to_string(dir.join(MANIFEST)) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let touched = fs::metadata(dir.join(ALIVE)).or_else(|_| fs::metadata(dir)).and_then(|m| m.modified());
            let now = SystemTime::now();
            // Une date à venir (horloge reculée) ne prouve pas plus qu'une date ancienne.
            let silent = touched.is_ok_and(|at| now.duration_since(at).unwrap_or_else(|e| e.duration()) > SILENT);
            return if silent { State::Lost } else { State::Receiving };
        }
        Err(e) if e.kind() == ErrorKind::InvalidData => return State::Lost,
        Err(_) => return State::Locked,
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(share) if share["id"] == id => State::Ready(share["at"].as_u64().unwrap_or(0), text),
        _ => State::Lost,
    }
}

fn erase(dir: &Path) {
    if let Err(e) = fs::remove_dir_all(dir)
        && e.kind() != ErrorKind::NotFound
    {
        tracing::warn!("copie d'un partage reçu pas effacée : {e}");
    }
}

/// Pour la page : le partage qui attend, « en cours » pendant sa copie,
/// interrompu, ou rien. Interrompu ne se dit qu'une fois : ses restes sont
/// effacés, et un partage plus ancien peut suivre.
pub fn pending(root: &Path) -> String {
    let Ok(entries) = fs::read_dir(root) else { return String::new() };
    let (mut receiving, mut lost) = (false, false);
    let mut ready: Vec<(u64, PathBuf, String)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str().filter(|name| is_id(name)) else { continue };
        let dir = entry.path();
        match state(&dir, id) {
            State::Ready(at, text) => ready.push((at, dir, text)),
            State::Receiving => receiving = true,
            State::Lost => {
                erase(&dir);
                lost = true;
            }
            State::Locked => {}
        }
    }
    if lost {
        return r#"{"interrupted":true}"#.into();
    }
    if receiving {
        return r#"{"receiving":true}"#.into();
    }
    ready.sort_by_key(|(at, ..)| *at);
    let last = ready.pop();
    // Remplacés : l'extension les efface elle-même, sauf si iOS l'a arrêtée juste avant.
    ready.iter().for_each(|(_, dir, _)| erase(dir));
    last.map(|(_, _, text)| text).unwrap_or_default()
}

/// Un morceau d'un fichier du partage ; vide à la fin, `None` s'il manque.
pub fn read(root: &Path, id: &str, index: usize, offset: u64) -> Option<Vec<u8>> {
    if !is_id(id) || index >= MAX_FILES {
        return None;
    }
    let mut file = fs::File::open(root.join(id).join(index.to_string())).ok()?;
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::new();
    file.take(CHUNK).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Placé dans une zone de saisie, ou abandonné : il n'en reste rien.
pub fn discard(root: &Path, id: &str) {
    if is_id(id) {
        erase(&root.join(id));
    }
}

/// Limite du serveur, rangée pour l'extension : elle refuse un fichier trop
/// lourd avant de le copier.
pub fn set_limit(root: &Path, bytes: u64) -> std::io::Result<()> {
    fs::create_dir_all(root)?;
    let draft = root.join("limite.tmp");
    fs::write(&draft, bytes.to_string())?;
    fs::rename(draft, root.join(LIMIT))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "0b8c2f1e-1111-4222-8333-444455556666";
    const B: &str = "0b8c2f1e-7777-4222-8333-444455556666";

    /// Dossier à part pour chaque essai, effacé à la fin.
    struct Root(PathBuf);
    impl Root {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("alpaga-recu-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn share(&self, id: &str, at: u64) {
            fs::create_dir_all(self.0.join(id)).unwrap();
            fs::write(self.0.join(id).join(MANIFEST), format!(r#"{{"id":"{id}","at":{at}}}"#)).unwrap();
            fs::write(self.0.join(id).join("0"), "bonjour").unwrap();
        }
        /// Copie commencée, dont l'extension n'a plus donné signe depuis `silence`.
        fn copying(&self, id: &str, silence: Duration) {
            fs::create_dir_all(self.0.join(id)).unwrap();
            fs::write(self.0.join(id).join("0"), "bon").unwrap();
            let alive = fs::File::create(self.0.join(id).join(ALIVE)).unwrap();
            alive.set_modified(SystemTime::now() - silence).unwrap();
        }
        fn has(&self, id: &str) -> bool {
            self.0.join(id).exists()
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn nothing_waits() {
        let root = Root::new("rien");
        assert_eq!(pending(&root.0.join("absent")), "");
        set_limit(&root.0, 42).unwrap();
        assert_eq!(pending(&root.0), "");
        assert_eq!(fs::read_to_string(root.0.join(LIMIT)).unwrap(), "42");
    }

    #[test]
    fn last_share_is_offered_until_discarded() {
        let root = Root::new("dernier");
        root.share(A, 1);
        root.share(B, 2);
        assert!(pending(&root.0).contains(B));
        assert!(!root.has(A), "le partage remplacé est effacé");
        assert!(pending(&root.0).contains(B), "il attend tant qu'il n'est pas placé");
        discard(&root.0, B);
        assert_eq!(pending(&root.0), "");
        assert!(!root.has(B));
    }

    #[test]
    fn copy_in_progress_then_cut() {
        let root = Root::new("copie");
        root.share(A, 1);
        root.copying(B, Duration::ZERO);
        assert_eq!(pending(&root.0), r#"{"receiving":true}"#);
        assert!(root.has(A) && root.has(B));
        root.copying(B, Duration::from_secs(60));
        assert_eq!(pending(&root.0), r#"{"interrupted":true}"#);
        assert!(!root.has(B), "les restes de la copie s'en vont");
        assert!(pending(&root.0).contains(A), "l'ancien partage est encore proposé");
    }

    #[test]
    fn unreadable_description_is_a_lost_share() {
        let root = Root::new("abime");
        root.share(A, 1);
        fs::write(root.0.join(A).join(MANIFEST), "{").unwrap();
        assert_eq!(pending(&root.0), r#"{"interrupted":true}"#);
        assert_eq!(pending(&root.0), "");
    }

    #[test]
    fn page_names_a_share_never_a_path() {
        let root = Root::new("chemin");
        root.share(A, 1);
        fs::write(root.0.join("0"), "secret").unwrap();
        assert_eq!(read(&root.0, A, 0, 0).unwrap(), b"bonjour");
        assert_eq!(read(&root.0, A, 0, 3).unwrap(), b"jour");
        assert_eq!(read(&root.0, A, 0, 7).unwrap(), b"");
        assert!(read(&root.0, A, 1, 0).is_none());
        for id in ["", ".", "..", "../recu", &format!("{A}/.")] {
            assert!(read(&root.0, id, 0, 0).is_none(), "{id}");
            discard(&root.0, id);
        }
        assert!(root.has(A) && root.has("0"));
    }
}
