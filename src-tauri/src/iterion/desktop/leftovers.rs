//! Ce qu'iterion laisse dans son dossier de travail, lu et effacé comme venant
//! d'un inconnu.
//!
//! iterion écrit ce qu'il veut dans ce dossier, et Alpaga y revient hors du bac.
//! Il peut y trouver un lien à la place d'un fichier, un dossier fermé, une
//! arborescence sans fond, un disque rempli. Rien de cela ne doit bloquer Alpaga,
//! ni lui faire lire ou effacer autre chose. Et chaque essai doit avancer : ce
//! dossier contient des messages en clair.
//!
//! Sous Linux et sur Mac. Sous Windows, iterion n'a pas de bac : il a déjà les droits
//! de l'agent, et l'effacement est l'ordinaire.

use std::{
    fs,
    io::{ErrorKind, Read},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Result, ensure};

/// Le temps d'effacer des dossiers de travail, compté pour chacun du premier progrès, qui
/// vient au plus tard après le même temps, sauf si lire un dossier énorme en prend plus.
/// Au-delà, ce qui reste est une erreur, et le prochain essai continue. Un programme qui
/// y écrirait sans cesse ne retient pas Alpaga.
const PATIENCE: Duration = Duration::from_secs(30);

/// Le contenu de `path`, sous `folder` : un vrai fichier de `limit` octets au plus.
pub(super) fn read(folder: &Path, path: &Path, limit: u64) -> Result<Vec<u8>> {
    let below = path.strip_prefix(folder)?;
    ensure!(below.components().all(|part| matches!(part, Component::Normal(_))), "hors du dossier");
    let (_held, path) = reach(folder, below)?;
    let mut options = fs::OpenOptions::new();
    options.read(true);
    // Ni à travers un lien, ni en attendant : ouvrir un tube ou un terminal peut ne
    // jamais rendre la main.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, thorough::PLAIN);
    ensure!(fs::symlink_metadata(&path)?.is_file(), "pas un fichier");
    let file = options.open(&path)?;
    ensure!(file.metadata()?.is_file(), "pas un fichier");
    let mut content = Vec::new();
    file.take(limit + 1).read_to_end(&mut content)?;
    ensure!(content.len() as u64 <= limit, "plus long que prévu");
    Ok(content)
}

/// Efface chacun de `folders` et tout ce qu'il contient, sans suivre de lien. Un dossier
/// déjà parti n'est pas une erreur. Celui qui résiste n'empêche pas d'effacer les autres,
/// et leur laisse leur part du temps : la première erreur se rend à la fin.
pub(super) fn erase(folders: &[PathBuf]) -> Result<()> {
    let (begun, mut first) = (Instant::now(), Ok(()));
    for (done, folder) in folders.iter().enumerate() {
        let waiting = u32::try_from(folders.len() - done).unwrap_or(u32::MAX);
        first = first.and(erase_one(folder, PATIENCE.saturating_sub(begun.elapsed()) / waiting));
    }
    first
}

fn erase_one(folder: &Path, patience: Duration) -> Result<()> {
    let found = || match fs::symlink_metadata(folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        found => found.map(Some),
    };
    let Some(kind) = found()? else { return Ok(()) };
    ensure!(kind.is_dir(), "pas un dossier");
    clear(folder, patience)?;
    ensure!(found()?.is_none(), "encore là");
    Ok(())
}

#[cfg(unix)]
use thorough::{clear, reach};

/// Un iterion sans bac : l'effacement ordinaire.
#[cfg(not(unix))]
fn clear(folder: &Path, _patience: Duration) -> Result<()> {
    Ok(fs::remove_dir_all(folder)?)
}

#[cfg(not(unix))]
fn reach(folder: &Path, below: &Path) -> Result<((), PathBuf)> {
    Ok(((), folder.join(below)))
}

/// L'effacement ordinaire (`fs::remove_dir_all`), qu'une arborescence piégée n'arrête
/// pas : il rouvre un dossier fermé, continue après un refus, et rend la main. Il garde
/// en mémoire une centaine d'octets par dossier à finir : 80 Mio pour un million.
///
/// Un enfant d'iterion peut vivre encore et changer un dossier en lien sous nos pas.
/// Chaque geste se fait donc dans un dossier tenu ouvert, sur un nom qui ne se suit pas.
/// On remonte par « .. », et seulement si c'est le dossier d'où l'on vient.
#[cfg(unix)]
mod thorough {
    use std::{
        ffi::{OsStr, OsString},
        fs::{self, Permissions},
        io::{self, ErrorKind},
        os::unix::fs::{MetadataExt, PermissionsExt},
        path::{Path, PathBuf},
        time::{Duration, Instant},
    };

    use anyhow::{Context, Result, bail, ensure};

    use crate::storage::random_hex;

    pub(super) use held::{Held, PLAIN};

    /// Vide `folder`, puis le retire. Chaque essai avance.
    pub(super) fn clear(folder: &Path, patience: Duration) -> Result<()> {
        let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else { bail!("dossier sans parent") };
        let (prefix, last) = (random_hex(8)?, Instant::now());
        let tops = vec![name.to_owned()];
        Clearing { parent, tops, prefix, patience, last, until: None, progress: 0, left: None }.run()
    }

    /// Un chemin vers `below`, sous `folder`, où aucun dossier n'est un lien. Il vaut
    /// tant que le dossier rendu avec lui est tenu ouvert.
    pub(super) fn reach(folder: &Path, below: &Path) -> Result<(Held, PathBuf)> {
        let mut held = Held::hold(folder, true)?;
        for name in below.parent().into_iter().flatten() {
            held = Held::hold(&held.at(name), false)?;
        }
        let path = held.at(below.file_name().unwrap_or_default());
        Ok((held, path))
    }

    /// Un dossier que rien ne remplace : le renommer ou mettre un lien à sa place ne
    /// change pas celui où l'on travaille. `hold` le prend sans droit de le lire : il
    /// peut avoir été fermé à l'agent lui-même.
    #[cfg(target_os = "linux")]
    mod held {
        use std::{
            fs::{File, OpenOptions},
            io,
            os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
            path::{Path, PathBuf},
        };

        /// Ouvrir un fichier ni à travers un lien, ni en attendant.
        pub(in super::super) const PLAIN: i32 = libc::O_NOFOLLOW | libc::O_NONBLOCK;

        /// Tenu ouvert, et nommé par son descripteur.
        pub(in super::super) struct Held(File);

        impl Held {
            pub(super) fn hold(path: &Path, follow: bool) -> io::Result<Self> {
                let flags = libc::O_PATH | libc::O_DIRECTORY | if follow { 0 } else { libc::O_NOFOLLOW };
                OpenOptions::new().read(true).custom_flags(flags).open(path).map(Self)
            }

            pub(super) fn path(&self) -> PathBuf {
                Path::new("/proc/self/fd").join(self.0.as_raw_fd().to_string())
            }
        }
    }

    /// Le même, sur Mac, qui n'a ni `/proc` ni `O_PATH`.
    #[cfg(target_os = "macos")]
    mod held {
        use std::{
            fs,
            io::{self, ErrorKind},
            os::unix::fs::MetadataExt,
            path::{Path, PathBuf},
        };

        /// `O_NOFOLLOW | O_NONBLOCK` : ouvrir un fichier ni à travers un lien, ni en attendant.
        pub(in super::super) const PLAIN: i32 = 0x100 | 0x4;

        /// Nommé par son disque et son numéro : `/.vol/<disque>/<numéro>` mène à lui, où
        /// qu'il soit. APFS ne redonne jamais un numéro.
        pub(in super::super) struct Held(u64, u64);

        impl Held {
            pub(super) fn hold(path: &Path, follow: bool) -> io::Result<Self> {
                let found = if follow { fs::metadata(path) } else { fs::symlink_metadata(path) }?;
                if !found.is_dir() {
                    return Err(ErrorKind::NotADirectory.into());
                }
                Ok(Self(found.dev(), found.ino()))
            }

            pub(super) fn path(&self) -> PathBuf {
                PathBuf::from(format!("/.vol/{}/{}", self.0, self.1))
            }
        }
    }

    impl Held {
        /// Le dossier à `path`, jamais à travers un dernier lien, rouvert à l'agent.
        pub(super) fn open(path: &Path) -> io::Result<Self> {
            let held = Self::hold(path, false)?;
            fs::set_permissions(held.path(), Permissions::from_mode(0o700))?;
            Ok(held)
        }

        fn at(&self, name: impl AsRef<OsStr>) -> PathBuf {
            self.path().join(name.as_ref())
        }

        /// Le dossier du dessus, si c'est toujours `id`, celui d'où l'on est venu : un
        /// programme qui déplacerait celui-ci nous ferait remonter ailleurs.
        pub(super) fn above(&self, id: (u64, u64)) -> io::Result<Option<Self>> {
            let above = Self::hold(&self.at(".."), false)?;
            Ok((above.id()? == id).then_some(above))
        }

        pub(super) fn id(&self) -> io::Result<(u64, u64)> {
            fs::metadata(self.path()).map(|found| (found.dev(), found.ino()))
        }
    }

    /// Un dossier commencé.
    struct Level {
        /// Son nom dans le dossier du dessus.
        name: OsString,
        id: (u64, u64),
        /// Ceux de ses dossiers qui restent à vider.
        folders: Vec<OsString>,
    }

    struct Clearing<'a> {
        /// Le dossier des lancements. iterion n'y écrit pas.
        parent: &'a Path,
        /// Ce qu'il faut en ôter : un dossier de travail, et ce qu'on en a coupé.
        tops: Vec<OsString>,
        prefix: String,
        patience: Duration,
        /// Le dernier progrès, ou le début.
        last: Instant,
        /// La fin de l'essai, connue au premier progrès : lire un dossier énorme, sur un
        /// disque lent, prend des minutes, et un essai qui s'arrêterait là n'avancerait
        /// jamais.
        until: Option<Instant>,
        /// Les entrées ôtées, et les dossiers coupés.
        progress: u64,
        /// La première entrée qui résiste. Elle n'arrête pas les autres.
        left: Option<io::Error>,
    }

    impl Clearing<'_> {
        /// Des tours, tant que quelque chose résiste et que cela avance : un dossier peut
        /// se remplir, ou se déplacer, sous nos pas.
        fn run(mut self) -> Result<()> {
            loop {
                let before = self.progress;
                self.pass()?;
                match self.left.take() {
                    Some(_) if self.progress > before => {}
                    left => return Ok(left.map_or(Ok(()), Err)?),
                }
            }
        }

        /// Descend et remonte l'arborescence, un seul dossier ouvert à la fois : ni la
        /// pile, ni les fichiers ouverts, ni la longueur des chemins ne dépendent de sa
        /// profondeur.
        fn pass(&mut self) -> Result<()> {
            let mut here = Held::hold(self.parent, true)?;
            let id = here.id().context("dossier des lancements illisible")?;
            let mut levels = vec![Level { name: OsString::new(), id, folders: self.tops.clone() }];
            while let Some(level) = levels.last_mut() {
                if let Some(name) = level.folders.pop() {
                    self.on_time()?;
                    let inside = match Held::open(&here.at(&name)) {
                        Ok(inside) => inside,
                        // Changé en fichier ou en lien depuis sa lecture.
                        Err(e) if e.kind() == ErrorKind::NotADirectory => {
                            self.after(fs::remove_file(here.at(&name)));
                            continue;
                        }
                        Err(e) => {
                            self.after(Err(e));
                            continue;
                        }
                    };
                    // Trop profond pour un essai : coupé là, ce qui est au-dessus peut partir.
                    let deep = levels.len() > 1 && self.last.elapsed() >= self.patience;
                    if let Some(piece) = deep.then(|| self.cut(&here.at(&name))).flatten() {
                        levels[0].folders.push(piece);
                    } else {
                        here = inside;
                        levels.push(self.read(&here, name)?);
                    }
                    continue;
                }
                let name = std::mem::take(&mut level.name);
                levels.pop();
                let Some(above) = levels.last() else { break };
                self.on_time()?;
                if let Some(up) = here.above(above.id)? {
                    here = up;
                    self.after(fs::remove_dir(here.at(name)));
                } else {
                    self.after(Err(io::Error::other("déplacé sous nos pas")));
                    here = Held::hold(self.parent, true)?;
                    levels.truncate(1);
                }
            }
            Ok(())
        }

        fn on_time(&self) -> Result<()> {
            ensure!(self.until.is_none_or(|until| Instant::now() < until), "trop long à effacer");
            Ok(())
        }

        /// Ôte les fichiers et les liens de `here`, et relève ses dossiers.
        fn read(&mut self, here: &Held, name: OsString) -> Result<Level> {
            let mut level = Level { name, id: here.id()?, folders: Vec::new() };
            let entries = match fs::read_dir(here.path()) {
                Ok(entries) => entries,
                Err(e) => {
                    self.after(Err(e));
                    return Ok(level);
                }
            };
            for entry in entries {
                match entry.and_then(|entry| Ok((entry.file_type()?.is_dir(), entry))) {
                    Ok((true, entry)) => level.folders.push(entry.file_name()),
                    Ok((false, entry)) => {
                        self.after(fs::remove_file(entry.path()));
                        self.on_time()?;
                    }
                    Err(e) => self.after(Err(e)),
                }
            }
            Ok(level)
        }

        /// Met le dossier `path` dans celui des lancements, où un prochain ménage le
        /// trouve aussi, et rend son nouveau nom. Rien si le système refuse.
        fn cut(&mut self, path: &Path) -> Option<OsString> {
            let name = OsString::from(format!("{}-{}", self.prefix, self.progress));
            let place = self.parent.join(&name);
            fs::rename(path, &place).ok()?;
            self.after(Ok(()));
            // Changé en fichier au dernier moment, un prochain ménage ne le verrait pas.
            if !fs::symlink_metadata(&place).is_ok_and(|found| found.is_dir()) {
                self.after(fs::remove_file(place));
            }
            self.tops.push(name.clone());
            Some(name)
        }

        /// Après avoir voulu ôter une entrée. Déjà partie, elle n'est pas une erreur : un
        /// autre effacement s'en est chargé.
        fn after(&mut self, done: io::Result<()>) {
            match done {
                Ok(()) => {
                    self.progress += 1;
                    self.last = Instant::now();
                    self.until.get_or_insert(self.last + self.patience);
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => self.left = self.left.take().or(Some(e)),
            }
        }
    }
}

#[cfg(all(test, unix))]
#[path = "leftovers_tests.rs"]
mod tests;
