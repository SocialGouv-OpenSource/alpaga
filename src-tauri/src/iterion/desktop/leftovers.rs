//! Ce qu'iterion laisse dans son dossier de travail, lu et effacé comme venant
//! d'un inconnu.
//!
//! iterion écrit ce qu'il veut dans ce dossier, et Alpaga y revient hors du bac.
//! Il peut y trouver un lien à la place d'un fichier, un dossier fermé, une
//! arborescence sans fond, un disque rempli. Rien de cela ne doit bloquer Alpaga,
//! ni lui faire lire ou effacer autre chose. Et chaque essai doit avancer : ce
//! dossier contient des messages en clair.
//!
//! Windows a son propre effacement : rien n'y vit plus dans ce dossier quand Alpaga y
//! revient, car ce qu'iterion a lancé s'arrête avec lui.

use std::{
    fs,
    io::{ErrorKind, Read},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Result, bail, ensure};

/// Le temps d'effacer des dossiers de travail, compté pour chacun du premier progrès, qui
/// vient au plus tard après le même temps, sauf si lire un dossier énorme en prend plus.
/// Au-delà, ce qui reste est une erreur, et le prochain essai continue. Un programme qui
/// y écrirait sans cesse ne retient pas Alpaga, ni des milliers de dossiers : tous ensemble,
/// ils n'ont que le double.
const PATIENCE: Duration = Duration::from_secs(30);

/// Au-delà, un dossier est trop profond : il se coupe. Sous des milliers de dossiers, macOS
/// met des millisecondes à chaque geste, et l'essai n'y suffirait pas.
#[cfg(unix)]
const DEPTH: usize = 200;

/// Le contenu de `path`, sous `folder` : un vrai fichier de `limit` octets au plus.
pub(super) fn read(folder: &Path, path: &Path, limit: u64) -> Result<Vec<u8>> {
    let below = path.strip_prefix(folder)?;
    ensure!(below.components().all(|part| matches!(part, Component::Normal(_))), "hors du dossier");
    let Some(file) = reach(folder, below)?.filter(|file| file.metadata().is_ok_and(|found| found.is_file())) else {
        bail!("pas un fichier")
    };
    let mut content = Vec::new();
    file.take(limit + 1).read_to_end(&mut content)?;
    ensure!(content.len() as u64 <= limit, "plus long que prévu");
    Ok(content)
}

/// Efface chacun de `folders` et tout ce qu'il contient, sans suivre de lien. Un dossier
/// déjà parti n'est pas une erreur. Celui qui résiste n'empêche pas d'effacer les autres,
/// et leur laisse leur part du temps : la première erreur se rend à la fin.
pub(super) fn erase(folders: &[PathBuf]) -> Result<()> {
    erase_within(folders, PATIENCE)
}

pub(super) fn erase_within(folders: &[PathBuf], patience: Duration) -> Result<()> {
    let (begun, mut first) = (Instant::now(), Ok(()));
    for (done, folder) in folders.iter().enumerate() {
        if done > 0 && begun.elapsed() > 2 * patience {
            return first.and_then(|()| bail!("trop long à effacer"));
        }
        let waiting = u32::try_from(folders.len() - done).unwrap_or(u32::MAX);
        first = first.and(erase_one(folder, patience.saturating_sub(begun.elapsed()) / waiting));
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

use thorough::{clear, reach};

/// Refait `act` tant qu'il échoue, un court moment : sous Windows, un processus qui finit, ou un
/// antivirus, peut tenir un fichier encore un instant.
#[cfg(windows)]
pub(super) fn insist(mut act: impl FnMut() -> Result<()>) -> Result<()> {
    let started = Instant::now();
    loop {
        match act() {
            Err(_) if started.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(50)),
            done => return done,
        }
    }
}

/// L'effacement ordinaire (`fs::remove_dir_all`) ne suit aucun lien sous Windows, mais il n'a
/// pas de limite de temps, et un dossier fermé l'arrête. iterion peut en fermer un ; il est à
/// l'agent, qui le rouvre. iterion et ce qu'il a lancé sont alors arrêtés : rien ne change sous
/// nos pas.
///
/// iterion peut aussi fermer un dossier à son propriétaire. Celui-là reste, avec ce qu'il
/// contient, et c'est une erreur ; ce qui est à côté part.
#[cfg(windows)]
mod thorough {
    use std::{
        ffi::OsString,
        fs::{self, File},
        io::{self, ErrorKind},
        os::windows::fs::FileTypeExt,
        path::{Component, Path, PathBuf, Prefix, absolute},
        time::{Duration, Instant},
    };

    use anyhow::{Result, ensure};
    use windows::{
        Win32::{
            Foundation::{HLOCAL, LocalFree},
            Security::{
                Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
                DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SetFileSecurityW,
            },
            Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, SetFileAttributesW},
        },
        core::HSTRING,
    };

    use super::super::confine;
    use crate::storage::random_hex;

    /// Ce qu'un dossier peut ajouter au chemin de `folder` : au-delà, il est trop profond. Windows
    /// relit tout le chemin à chaque geste.
    const LONG: usize = 500;

    /// Vide `folder`, puis le retire. Le temps se compte du début.
    pub(super) fn clear(folder: &Path, patience: Duration) -> Result<()> {
        // Une seconde au moins, pour que chaque essai avance.
        clear_until(folder, Instant::now() + patience.max(Duration::from_secs(1)))
    }

    pub(super) fn clear_until(folder: &Path, until: Instant) -> Result<()> {
        // Au compte de l'agent, et au propriétaire si ce n'est pas lui.
        let rights = HSTRING::from(format!("D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;{})", confine::account()?));
        let mut clearing = Clearing { until, rights, first: None };
        // Certains disques virtuels ne savent pas résoudre un chemin.
        let top = match fs::canonicalize(folder) {
            Ok(top) => top,
            Err(_) => verbatim(absolute(folder)?),
        };
        let (mut here, prefix, mut raised) = (top.clone(), random_hex(8)?, 0_u64);
        // La profondeur d'un dossier qui refuse de remonter : rien dessous ne remonterait non plus.
        let mut refused = None;
        // Pour chaque dossier commencé, ceux qui restent à vider.
        let mut levels = vec![clearing.read(&here)?];
        while let Some(level) = levels.last_mut() {
            clearing.on_time()?;
            let Some(name) = level.pop() else {
                clearing.after(fs::remove_dir(&here));
                here.pop();
                levels.pop();
                refused = refused.filter(|&depth| levels.len() > depth);
                continue;
            };
            here.push(name);
            if refused.is_none() && here.as_os_str().len() > top.as_os_str().len() + LONG {
                // Il remonte tout en haut, où il se videra à son tour. Fermé, il refuserait : ne pas
                // pouvoir le rouvrir se verra au geste suivant.
                let _ = open(&here, &clearing.rights);
                let new = OsString::from(format!("{prefix}-{raised}"));
                if fs::rename(&here, top.join(&new)).is_ok() {
                    raised += 1;
                    here.pop();
                    levels[0].push(new);
                    continue;
                }
                refused = Some(levels.len());
            }
            levels.push(clearing.read(&here)?);
        }
        match fs::symlink_metadata(&top) {
            // Un autre effacement a tout ôté : ce qui résistait aussi.
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            _ => Ok(clearing.first.map_or(Ok(()), Err)?),
        }
    }

    /// `path` lu tel quel, comme un chemin résolu : ni limité à 260 caractères, ni privé des points
    /// et des espaces qui finissent un nom.
    pub(super) fn verbatim(path: PathBuf) -> PathBuf {
        match path.components().next() {
            Some(Component::Prefix(found)) if matches!(found.kind(), Prefix::Disk(_)) => {
                let mut whole = OsString::from(r"\\?\");
                whole.push(path);
                whole.into()
            }
            _ => path,
        }
    }

    struct Clearing {
        /// La fin de l'essai.
        until: Instant,
        /// Ceux que reçoit un dossier rouvert.
        rights: HSTRING,
        /// La première entrée qui résiste. Elle n'arrête pas les autres.
        first: Option<io::Error>,
    }

    impl Clearing {
        fn on_time(&self) -> Result<()> {
            ensure!(Instant::now() < self.until, "trop long à effacer");
            Ok(())
        }

        /// Après avoir voulu ôter ou lire une entrée. Déjà partie, elle ne résiste pas.
        fn after<T>(&mut self, done: io::Result<T>) -> Option<T> {
            match done {
                Ok(done) => return Some(done),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => self.first = self.first.take().or(Some(e)),
            }
            None
        }

        /// Rouvre `here`, ôte ses fichiers et ses liens, et rend les noms de ses dossiers.
        fn read(&mut self, here: &Path) -> Result<Vec<OsString>> {
            self.after(open(here, &self.rights));
            let mut folders = Vec::new();
            for entry in self.after(fs::read_dir(here)).into_iter().flatten() {
                self.on_time()?;
                let known = entry.and_then(|entry| Ok((entry.file_type()?, entry)));
                let Some((kind, entry)) = self.after(known) else { continue };
                if kind.is_dir() {
                    folders.push(entry.file_name());
                } else if kind.is_symlink_dir() {
                    // Un lien vers un dossier s'ôte comme un dossier.
                    self.after(fs::remove_dir(entry.path()));
                } else {
                    self.after(fs::remove_file(entry.path()));
                }
            }
            Ok(folders)
        }
    }

    /// Remplace les droits de `folder` par `rights`, et lève la lecture seule, qui le garderait.
    /// Rien ne change pour ce qu'il contient : qui peut tout faire dans un dossier peut l'en ôter.
    fn open(folder: &Path, rights: &HSTRING) -> io::Result<()> {
        let mut read = PSECURITY_DESCRIPTOR::default();
        // SAFETY : deux chaînes qui vivent jusqu'au retour ; `read` est rendu après son dernier usage.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(rights, SDDL_REVISION_1, &mut read, None)?;
            let folder = HSTRING::from(folder);
            let done = SetFileSecurityW(&folder, DACL_SECURITY_INFORMATION, read).ok();
            LocalFree(Some(HLOCAL(read.0)));
            done?;
            Ok(SetFileAttributesW(&folder, FILE_ATTRIBUTE_NORMAL)?)
        }
    }

    /// Le fichier `below`, sous `folder`, sans passer par un lien. Rien si ce n'est pas un
    /// fichier.
    pub(super) fn reach(folder: &Path, below: &Path) -> Result<Option<File>> {
        let mut path = folder.to_owned();
        for name in below.parent().into_iter().flatten() {
            path.push(name);
            ensure!(fs::symlink_metadata(&path)?.is_dir(), "pas un dossier");
        }
        path.push(below.file_name().unwrap_or_default());
        Ok(if fs::symlink_metadata(&path)?.is_file() { Some(File::open(path)?) } else { None })
    }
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
        fs::{self, File},
        io::{self, ErrorKind},
        os::unix::fs::MetadataExt,
        path::Path,
        time::{Duration, Instant},
    };

    use anyhow::{Context, Result, bail, ensure};

    use super::DEPTH;
    use crate::storage::random_hex;

    /// Vide `folder`, puis le retire. Chaque essai avance.
    pub(super) fn clear(folder: &Path, patience: Duration) -> Result<()> {
        let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else { bail!("dossier sans parent") };
        let (prefix, last) = (random_hex(8)?, Instant::now());
        let tops = vec![name.to_owned()];
        Clearing { parent, tops, prefix, patience, last, until: None, progress: 0, left: None }.run()
    }

    /// Le fichier `below`, sous `folder`, sans passer par un lien. Rien si ce n'est pas un
    /// fichier.
    pub(super) fn reach(folder: &Path, below: &Path) -> Result<Option<File>> {
        let mut held = Held::hold(folder)?;
        for name in below.parent().into_iter().flatten() {
            held = held.enter(name)?;
        }
        Ok(held.file(below.file_name().unwrap_or_default())?)
    }

    /// Un dossier tenu ouvert : le renommer ou mettre un lien à sa place ne change
    /// pas celui où l'on travaille. Chaque geste y prend le nom d'une entrée, jamais un
    /// chemin.
    pub(super) struct Held(File);

    impl Held {
        /// Le dossier du dessus, si c'est toujours `id`, celui d'où l'on est venu : un
        /// programme qui déplacerait celui-ci nous ferait remonter ailleurs.
        pub(super) fn above(&self, id: (u64, u64)) -> io::Result<Option<Self>> {
            let above = self.enter("..".as_ref())?;
            Ok((above.id()? == id).then_some(above))
        }

        pub(super) fn id(&self) -> io::Result<(u64, u64)> {
            self.0.metadata().map(|found| (found.dev(), found.ino()))
        }
    }

    /// Linux nomme un dossier ouvert : `/proc/self/fd/<numéro>`. Il l'ouvre aussi sans
    /// droit de le lire (`O_PATH`), car iterion peut l'avoir fermé à l'agent lui-même.
    #[cfg(target_os = "linux")]
    mod system {
        use std::{
            ffi::{OsStr, OsString},
            fs::{self, File, OpenOptions, Permissions},
            io,
            os::{
                fd::AsRawFd,
                unix::fs::{OpenOptionsExt, PermissionsExt},
            },
            path::{Path, PathBuf},
        };

        use super::Held;

        fn folder(path: &Path, flags: i32) -> io::Result<Held> {
            OpenOptions::new().read(true).custom_flags(libc::O_PATH | libc::O_DIRECTORY | flags).open(path).map(Held)
        }

        impl Held {
            /// Le dossier à `path`.
            pub(in super::super) fn hold(path: &Path) -> io::Result<Self> {
                folder(path, 0)
            }

            fn path(&self) -> PathBuf {
                Path::new("/proc/self/fd").join(self.0.as_raw_fd().to_string())
            }

            fn at(&self, name: &OsStr) -> PathBuf {
                self.path().join(name)
            }

            /// Le dossier `name`, jamais à travers un lien.
            pub(super) fn enter(&self, name: &OsStr) -> io::Result<Self> {
                folder(&self.at(name), libc::O_NOFOLLOW)
            }

            /// Le même, rouvert à l'agent.
            pub(in super::super) fn open(&self, name: &OsStr) -> io::Result<Self> {
                let held = self.enter(name)?;
                fs::set_permissions(held.path(), Permissions::from_mode(0o700))?;
                Ok(held)
            }

            /// Le fichier `name`, ni à travers un lien, ni en attendant : ouvrir un tube ou un
            /// terminal peut ne jamais rendre la main.
            pub(super) fn file(&self, name: &OsStr) -> io::Result<Option<File>> {
                if !fs::symlink_metadata(self.at(name))?.is_file() {
                    return Ok(None);
                }
                let mut options = OpenOptions::new();
                options.read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
                options.open(self.at(name)).map(Some)
            }

            /// Ses entrées, et si chacune est un dossier.
            pub(super) fn entries(&self) -> io::Result<impl Iterator<Item = io::Result<(OsString, bool)>>> {
                let kind = |entry: fs::DirEntry| Ok((entry.file_name(), entry.file_type()?.is_dir()));
                Ok(fs::read_dir(self.path())?.map(move |entry| entry.and_then(kind)))
            }

            pub(super) fn remove_file(&self, name: &OsStr) -> io::Result<()> {
                fs::remove_file(self.at(name))
            }

            pub(super) fn remove_dir(&self, name: &OsStr) -> io::Result<()> {
                fs::remove_dir(self.at(name))
            }

            pub(super) fn rename(&self, name: &OsStr, place: &Path) -> io::Result<()> {
                fs::rename(self.at(name), place)
            }
        }
    }

    /// macOS ne nomme pas un dossier ouvert : `/.vol/<disque>/<numéro>` redevient un chemin,
    /// qu'un lien peut détourner. Les gestes passent donc par les appels POSIX qui
    /// partent d'un dossier ouvert.
    #[cfg(target_os = "macos")]
    mod system {
        use std::{
            ffi::{CString, OsStr, OsString, c_char, c_int, c_void},
            fs::{File, OpenOptions},
            io::{self, ErrorKind},
            os::{
                fd::{AsRawFd, FromRawFd, IntoRawFd},
                unix::{
                    ffi::{OsStrExt, OsStringExt},
                    fs::OpenOptionsExt,
                },
            },
            path::Path,
        };

        use super::Held;

        /// `O_DIRECTORY`, `O_NOFOLLOW`, `O_NONBLOCK` et `O_CLOEXEC`.
        const FOLDER: c_int = 0x0010_0000;
        const NO_LINK: c_int = 0x0100;
        const NO_WAIT: c_int = 0x0004;
        const OURS: c_int = 0x0100_0000;
        /// `AT_FDCWD`, `AT_SYMLINK_NOFOLLOW` et `AT_REMOVEDIR`.
        const ANYWHERE: c_int = -2;
        const LINK_ITSELF: c_int = 0x0020;
        const REMOVE_FOLDER: c_int = 0x0080;
        /// `ELOOP` : un lien, là où l'on n'en suit pas. `ENOTDIR`, que Linux rend alors.
        const LINK: i32 = 62;
        const NOT_A_FOLDER: i32 = 20;

        /// `struct dirent`, dont le nom ne tient que `length` octets.
        #[repr(C)]
        struct Entry {
            number: u64,
            position: u64,
            size: u16,
            length: u16,
            kind: u8,
            name: [u8; 1024],
        }

        unsafe extern "C" {
            fn openat(folder: c_int, name: *const c_char, flags: c_int, ...) -> c_int;
            fn unlinkat(folder: c_int, name: *const c_char, flags: c_int) -> c_int;
            fn renameat(from: c_int, name: *const c_char, to: c_int, place: *const c_char) -> c_int;
            fn fchmodat(folder: c_int, name: *const c_char, mode: u16, flags: c_int) -> c_int;
            fn setattrlistat(
                folder: c_int,
                name: *const c_char,
                what: *const c_void,
                value: *const c_void,
                size: usize,
                options: u32,
            ) -> c_int;
            #[cfg_attr(target_arch = "x86_64", link_name = "fdopendir$INODE64")]
            fn fdopendir(folder: c_int) -> *mut c_void;
            #[cfg_attr(target_arch = "x86_64", link_name = "readdir$INODE64")]
            fn readdir(reading: *mut c_void) -> *const Entry;
            fn closedir(reading: *mut c_void) -> c_int;
        }

        /// Ce qu'un appel a rendu : un nombre, ou moins un et l'erreur du système.
        fn done(result: c_int) -> io::Result<c_int> {
            if result < 0 { Err(io::Error::last_os_error()) } else { Ok(result) }
        }

        impl Held {
            /// Le dossier à `path`.
            pub(in super::super) fn hold(path: &Path) -> io::Result<Self> {
                OpenOptions::new().read(true).custom_flags(FOLDER).open(path).map(Self)
            }

            fn call(&self, name: &OsStr, call: impl FnOnce(c_int, *const c_char) -> c_int) -> io::Result<c_int> {
                let name = CString::new(name.as_bytes())?;
                done(call(self.0.as_raw_fd(), name.as_ptr()))
            }

            fn openat(&self, name: &OsStr, flags: c_int) -> io::Result<File> {
                // SAFETY : une chaîne qui vit jusqu'au retour, lue seulement.
                let opened = self.call(name, |folder, name| unsafe { openat(folder, name, flags | NO_LINK | OURS) })?;
                // SAFETY : il vient d'être ouvert pour nous.
                Ok(unsafe { File::from_raw_fd(opened) })
            }

            /// Le dossier `name`, jamais à travers un lien.
            pub(super) fn enter(&self, name: &OsStr) -> io::Result<Self> {
                match self.openat(name, FOLDER) {
                    Err(e) if e.raw_os_error() == Some(LINK) => Err(io::Error::from_raw_os_error(NOT_A_FOLDER)),
                    folder => folder.map(Self),
                }
            }

            /// Le même, rouvert à l'agent. Un refus de le rouvrir se verra au geste suivant.
            pub(in super::super) fn open(&self, name: &OsStr) -> io::Result<Self> {
                let _ = self.unlist(name);
                // SAFETY : une chaîne qui vit jusqu'au retour, lue seulement.
                let _ = self.call(name, |folder, name| unsafe { fchmodat(folder, name, 0o700, LINK_ITSELF) });
                self.enter(name)
            }

            /// Retire à `name` sa liste d'accès. iterion ne peut pas en poser, sauf en créant un
            /// fichier, et elle interdirait à l'agent lui-même de l'ôter.
            fn unlist(&self, name: &OsStr) -> io::Result<()> {
                /// `struct attrlist` : `ATTR_BIT_MAP_COUNT`, puis `ATTR_CMN_EXTENDED_SECURITY`.
                const WHAT: [u32; 6] = [5, 0x0040_0000, 0, 0, 0, 0];
                /// Où commence la liste et sa taille, puis `struct kauth_filesec` : sa marque, deux
                /// identifiants vides, et `KAUTH_FILESEC_NOACL`.
                const NONE: [u32; 13] = [8, 44, 0x012c_c16d, 0, 0, 0, 0, 0, 0, 0, 0, u32::MAX, 0];
                const NO_FOLLOW: u32 = 1;
                let (what, none) = (WHAT.as_ptr().cast(), NONE.as_ptr().cast());
                // SAFETY : une chaîne et deux constantes, lues seulement, dont la taille est dite.
                let done =
                    |folder, name| unsafe { setattrlistat(folder, name, what, none, size_of_val(&NONE), NO_FOLLOW) };
                self.call(name, done).map(drop)
            }

            /// Le fichier `name`, ni à travers un lien, ni en attendant : ouvrir un tube ou un
            /// terminal peut ne jamais rendre la main.
            pub(super) fn file(&self, name: &OsStr) -> io::Result<Option<File>> {
                match self.openat(name, NO_WAIT) {
                    Err(e) if e.raw_os_error() == Some(LINK) => Ok(None),
                    file => file.map(Some),
                }
            }

            /// Ses entrées, et si chacune est un dossier.
            pub(super) fn entries(&self) -> io::Result<Entries> {
                // Rouvert : la lecture a sa propre position.
                let folder = self.openat(".".as_ref(), FOLDER)?.into_raw_fd();
                // SAFETY : la lecture prend ce dossier, ouvert pour elle.
                let reading = unsafe { fdopendir(folder) };
                if reading.is_null() {
                    let refused = io::Error::last_os_error();
                    // SAFETY : la lecture ne l'a pas pris.
                    drop(unsafe { File::from_raw_fd(folder) });
                    return Err(refused);
                }
                Ok(Entries(reading))
            }

            pub(super) fn remove_file(&self, name: &OsStr) -> io::Result<()> {
                // SAFETY : une chaîne qui vit jusqu'au retour, lue seulement.
                let remove = || self.call(name, |folder, name| unsafe { unlinkat(folder, name, 0) }).map(drop);
                match remove() {
                    Err(e) if e.kind() == ErrorKind::PermissionDenied && self.unlist(name).is_ok() => remove(),
                    done => done,
                }
            }

            pub(super) fn remove_dir(&self, name: &OsStr) -> io::Result<()> {
                // SAFETY : une chaîne qui vit jusqu'au retour, lue seulement.
                self.call(name, |folder, name| unsafe { unlinkat(folder, name, REMOVE_FOLDER) }).map(drop)
            }

            pub(super) fn rename(&self, name: &OsStr, place: &Path) -> io::Result<()> {
                let place = CString::new(place.as_os_str().as_bytes())?;
                // SAFETY : deux chaînes qui vivent jusqu'au retour, lues seulement.
                self.call(name, |folder, name| unsafe { renameat(folder, name, ANYWHERE, place.as_ptr()) }).map(drop)
            }
        }

        /// Une lecture en cours. Une erreur au milieu la finit : le dossier, pas vide, résiste
        /// alors à son retrait.
        pub(super) struct Entries(*mut c_void);

        impl Iterator for Entries {
            type Item = io::Result<(OsString, bool)>;

            fn next(&mut self) -> Option<Self::Item> {
                loop {
                    // SAFETY : la lecture est ouverte ; une entrée vaut jusqu'à la suivante, et son
                    // nom a la longueur qu'elle dit.
                    let (name, kind) = unsafe {
                        let entry = readdir(self.0);
                        if entry.is_null() {
                            return None;
                        }
                        let name = (&raw const (*entry).name).cast::<u8>();
                        (std::slice::from_raw_parts(name, usize::from((*entry).length)), (*entry).kind)
                    };
                    if name == b"." || name == b".." {
                        continue;
                    }
                    // `DT_DIR`, ou `DT_UNKNOWN`, qu'un disque réseau peut rendre : l'ouvrir le dira.
                    return Some(Ok((OsString::from_vec(name.to_vec()), matches!(kind, 4 | 0))));
                }
            }
        }

        impl Drop for Entries {
            fn drop(&mut self) {
                // SAFETY : ouverte par `entries`, fermée une seule fois.
                unsafe { closedir(self.0) };
            }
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
            let Some((mut here, id)) = self.runs()? else { return Ok(()) };
            let mut levels = vec![Level { name: OsString::new(), id, folders: self.tops.clone() }];
            while let Some(level) = levels.last_mut() {
                if let Some(name) = level.folders.pop() {
                    self.on_time()?;
                    // Sur Mac, un dossier ôté à l'instant où il s'ouvre peut n'avoir plus de numéro.
                    let (id, inside) = match here.open(&name).and_then(|inside| Ok((inside.id()?, inside))) {
                        Ok(found) => found,
                        // Changé en fichier ou en lien depuis sa lecture.
                        Err(e) if e.kind() == ErrorKind::NotADirectory => {
                            self.after(here.remove_file(&name));
                            continue;
                        }
                        Err(e) => {
                            self.after(Err(e));
                            continue;
                        }
                    };
                    // Trop profond, ou trop long à descendre : coupé là, ce qui est au-dessus
                    // peut partir.
                    let late = levels.len() > 1 && self.last.elapsed() >= self.patience;
                    if late || levels.len() > DEPTH {
                        match self.cut(&here, &name) {
                            Ok(piece) => {
                                levels[0].folders.push(piece);
                                continue;
                            }
                            // Un autre effacement l'a pris.
                            Err(e) if e.kind() == ErrorKind::NotFound => continue,
                            // Le système refuse : il se vide sur place.
                            Err(_) => {}
                        }
                    }
                    here = inside;
                    let folders = self.read(&here)?;
                    levels.push(Level { name, id, folders });
                    continue;
                }
                let name = std::mem::take(&mut level.name);
                levels.pop();
                let Some(above) = levels.last() else { break };
                self.on_time()?;
                let up = match here.above(above.id) {
                    // Sur Mac, il peut aussi n'avoir plus de dossier du dessus : un autre effacement
                    // avance, et le tour suivant prend ce qu'il laisse.
                    Err(e) if e.kind() == ErrorKind::NotFound => {
                        self.after(Ok(()));
                        None
                    }
                    Err(e) => {
                        self.after(Err(e));
                        None
                    }
                    Ok(up) => up,
                };
                if let Some(up) = up {
                    here = up;
                    self.after(here.remove_dir(&name));
                } else {
                    self.after(Err(io::Error::other("déplacé sous nos pas")));
                    let Some((runs, _)) = self.runs()? else { return Ok(()) };
                    here = runs;
                    levels.truncate(1);
                }
            }
            Ok(())
        }

        /// Le dossier des lancements. Il ne part que vide, avec la base du compte : alors,
        /// plus rien ne reste.
        fn runs(&mut self) -> Result<Option<(Held, (u64, u64))>> {
            match Held::hold(self.parent).and_then(|runs| Ok((runs.id()?, runs))) {
                Ok((id, runs)) => Ok(Some((runs, id))),
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    self.left = None;
                    Ok(None)
                }
                Err(e) => Err(e).context("dossier des lancements illisible"),
            }
        }

        fn on_time(&self) -> Result<()> {
            ensure!(self.until.is_none_or(|until| Instant::now() < until), "trop long à effacer");
            Ok(())
        }

        /// Ôte les fichiers et les liens de `here`, et relève ses dossiers.
        fn read(&mut self, here: &Held) -> Result<Vec<OsString>> {
            let mut folders = Vec::new();
            let entries = match here.entries() {
                Ok(entries) => entries,
                Err(e) => {
                    self.after(Err(e));
                    return Ok(folders);
                }
            };
            for entry in entries {
                match entry {
                    Ok((name, true)) => folders.push(name),
                    Ok((name, false)) => {
                        self.after(here.remove_file(&name));
                        self.on_time()?;
                    }
                    Err(e) => self.after(Err(e)),
                }
            }
            Ok(folders)
        }

        /// Met le dossier `name` de `here` dans celui des lancements, où un prochain ménage le
        /// trouve aussi, et rend son nouveau nom.
        fn cut(&mut self, here: &Held, name: &OsStr) -> io::Result<OsString> {
            let new = OsString::from(format!("{}-{}", self.prefix, self.progress));
            let place = self.parent.join(&new);
            here.rename(name, &place)?;
            self.after(Ok(()));
            // Changé en fichier au dernier moment, un prochain ménage ne le verrait pas.
            if !fs::symlink_metadata(&place).is_ok_and(|found| found.is_dir()) {
                self.after(fs::remove_file(place));
            }
            self.tops.push(new.clone());
            Ok(new)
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

#[cfg(all(test, windows))]
#[path = "leftovers_windows_tests.rs"]
pub(super) mod tests;
