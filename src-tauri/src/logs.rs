//! Journal du bureau dans un fichier (#345). Une version installée écrit sa
//! sortie standard dans le vide (sur Mac, `/dev/null`) : sans ce fichier, un
//! incident comme #253 ne laisse aucune trace.
//!
//! - **Où** : le dossier des journaux de l'app selon Tauri. Mac :
//!   `~/Library/Logs/fr.gouv.social.alpaga/`, lisible dans l'app Console ;
//!   Windows et Linux : `<données locales>/fr.gouv.social.alpaga/logs/`.
//! - **Combien** : deux fichiers au plus, `alpaga.log` et le précédent,
//!   `alpaga.1.log`. Au-delà de 5 Mo, le fichier courant devient le précédent,
//!   au lancement comme en cours de route. Restent donc toujours les 5 à 10
//!   derniers Mo, même pour une app ouverte des semaines.
//! - **Quoi** : les mêmes lignes que la sortie standard, sans couleurs. Ni
//!   jeton, ni clé, ni texte de message au niveau par défaut, mais des
//!   identifiants de salons et de personnes. Sur Tchap, celui d'une personne
//!   reprend son adresse e-mail, et chaque message indéchiffrable fait écrire
//!   son salon et son expéditeur (`docs/donnees-personnelles.md`). Avec
//!   `RUST_LOG` en `debug` ou `trace`, le fichier reçoit bien plus : noms,
//!   requêtes, voire contenus d'événements.
//! - **Droits** : sur Mac et Linux, dossier en 0700 et fichiers en 0600, même
//!   s'ils existaient déjà : seule la session de l'agent les lit. Sous
//!   Windows, le profil de l'agent les protège.
//! - **Jusqu'à quand** : effacé à la déconnexion, avec la base locale.
//!
//! Le téléphone garde ses journaux du système (journal d'iOS, logcat) : ce
//! module n'est compilé que pour le bureau.

// Hors d'un dossier `logs/`, que le .gitignore écarte.
#[path = "journal_requetes.rs"]
mod requests;

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock},
};

/// Fichier courant, et le précédent.
pub const FILE: &str = "alpaga.log";
pub const PREVIOUS: &str = "alpaga.1.log";

/// Taille au-delà de laquelle le fichier courant devient le précédent.
pub const MAX_SIZE: u64 = 5 * 1024 * 1024;

/// Le journal de l'app, pour l'effacer à la déconnexion.
static JOURNAL: OnceLock<Arc<LogFile>> = OnceLock::new();

/// Le fichier du journal : l'écriture (par `tracing`) et l'effacement passent
/// par le même verrou.
pub struct LogFile {
    inner: Mutex<Inner>,
}

struct Inner {
    dir: PathBuf,
    max_size: u64,
    /// Fermé le temps d'un renommage : sous Windows, un fichier ouvert ne se
    /// renomme pas. Sans fichier, les lignes sont perdues, sans erreur.
    file: Option<File>,
    size: u64,
}

impl LogFile {
    /// Ouvre le journal du dossier, après avoir passé en précédent un fichier
    /// courant déjà trop gros.
    pub fn open(dir: &Path, max_size: u64) -> io::Result<Self> {
        create_private_dir(dir)?;
        let mut inner = Inner { dir: dir.to_owned(), max_size, file: None, size: 0 };
        if fs::metadata(dir.join(FILE)).is_ok_and(|meta| meta.len() >= max_size) {
            inner.rotate();
        } else {
            inner.open_current()?;
        }
        if inner.file.is_none() {
            inner.open_current()?;
        }
        Ok(Self { inner: Mutex::new(inner) })
    }

    /// Efface le journal : le précédent disparaît, et le courant repart vide.
    pub fn clear(&self) -> io::Result<()> {
        let mut inner = self.lock();
        inner.file = None;
        let mut result = Ok(());
        for name in [PREVIOUS, FILE] {
            match fs::remove_file(inner.dir.join(name)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => result = Err(e),
                _ => {}
            }
        }
        // Rouvert dans tous les cas : la suite de la session s'écrit.
        inner.open_current().and(result)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // Une écriture interrompue ne doit pas couper le journal pour de bon.
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Inner {
    /// Ouvre le fichier courant, en ajout.
    fn open_current(&mut self) -> io::Result<()> {
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(self.dir.join(FILE))?;
        // Créé par une version précédente : ses droits sont resserrés.
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        self.size = file.metadata()?.len();
        self.file = Some(file);
        Ok(())
    }

    /// Le fichier courant devient le précédent, et un nouveau commence. En cas
    /// d'échec, on continue dans le même plutôt que de perdre les lignes : la
    /// prochaine ligne réessaiera.
    fn rotate(&mut self) {
        self.file = None;
        let _ = fs::rename(self.dir.join(FILE), self.dir.join(PREVIOUS));
        let _ = self.open_current();
    }

    fn write(&mut self, line: &[u8]) -> io::Result<()> {
        if self.file.is_none() {
            // Fermé par un échec : on réessaie d'ouvrir.
            let _ = self.open_current();
        } else if self.size > 0 && self.size + line.len() as u64 > self.max_size {
            self.rotate();
        }
        let Some(file) = self.file.as_mut() else { return Ok(()) };
        file.write_all(line)?;
        self.size += line.len() as u64;
        Ok(())
    }
}

/// Le dossier du journal, réservé à la session de l'agent sur Mac et Linux
/// (0700), même s'il existait déjà. Sous Windows, le profil de l'agent le protège.
pub(crate) fn create_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
    }
    #[cfg(not(unix))]
    fs::create_dir_all(dir)
}

/// Une ligne de `tracing`, écrite d'un seul tenant sous le verrou.
impl Write for &LogFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.lock().write(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.lock().file.as_mut() {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

/// Journaux du bureau : la sortie standard, et le fichier du dossier `dir`
/// s'il s'ouvre. Les requêtes du SDK en erreur y ont une ligne courte, avec
/// leur chemin sans identifiants (#735, `journal_requetes.rs`) : celle du SDK,
/// sans chemin et avec le corps entier de la réponse, n'est plus écrite au
/// niveau par défaut.
pub fn init(mut filter: tracing_subscriber::EnvFilter, dir: Option<PathBuf>) {
    use tracing::Level;
    use tracing_subscriber::{
        filter::{FilterExt, Targets},
        fmt,
        prelude::*,
    };

    let default_level = std::env::var_os("RUST_LOG").is_none();
    if default_level && let Ok(directive) = format!("{}=off", requests::TARGET).parse() {
        filter = filter.add_directive(directive);
    }
    let request_errors = requests::RequestErrors::new(|level, line| {
        if level == Level::INFO {
            tracing::info!("{line}");
        } else {
            tracing::warn!("{line}");
        }
    })
    .with_filter(Targets::new().with_target(requests::TARGET, Level::INFO));

    let opened = dir.map(|dir| LogFile::open(&dir, MAX_SIZE).map(Arc::new).map_err(|e| (dir, e)));
    let file = match &opened {
        Some(Ok(journal)) => {
            let _ = JOURNAL.set(journal.clone());
            Some(fmt::layer().with_ansi(false).with_writer(journal.clone()))
        }
        _ => None,
    };
    // Le filtre du journal vaut pour la sortie standard et le fichier ; la
    // couche des requêtes a le sien.
    let filter = filter.and(RevokedInvites { hidden: default_level });
    tracing_subscriber::registry().with(fmt::layer().and_then(file).with_filter(filter)).with(request_errors).init();
    match opened {
        Some(Err((dir, e))) => tracing::warn!("journal impossible à ouvrir dans {} : {e}", dir.display()),
        None => tracing::warn!("dossier des journaux introuvable : journal sur la sortie standard seulement"),
        Some(Ok(_)) => {}
    }
}

/// Écarte une erreur du SDK sans conséquence (#1418), au niveau par défaut.
///
/// En cherchant le dernier message d'un salon, le SDK lit aussi ses événements
/// d'état. Une invitation par adresse e-mail annulée
/// (`m.room.third_party_invite`) reste dans le salon sans son contenu, donc
/// sans `display_name` : le SDK écrit une erreur à chaque lancement, puis passe
/// à l'événement précédent. C'est ce qu'il ferait aussi de l'événement s'il
/// savait le lire. Le même message pour une autre cause s'écrit toujours.
struct RevokedInvites {
    /// Faux avec `RUST_LOG` : qui le règle veut toutes les lignes.
    hidden: bool,
}

impl RevokedInvites {
    const TARGET: &str = "matrix_sdk::latest_events::latest_event::builder";
    const MESSAGE: &str = "Failed to deserialize the event when looking for a suitable latest event";
    const CAUSE: &str = "missing field `display_name`";
}

impl<S> tracing_subscriber::layer::Filter<S> for RevokedInvites {
    fn enabled(&self, _: &tracing::Metadata<'_>, _: &tracing_subscriber::layer::Context<'_, S>) -> bool {
        true
    }

    // Sans ces deux réponses, le niveau de l'autre filtre ne serait plus connu
    // d'avance : tout le code en `debug` et `trace` serait examiné à chaque passage.
    //
    // Pas « toujours » pour la cible : `event_enabled` peut refuser sa ligne, et
    // `tracing` n'oublie ce refus que s'il a d'abord appelé `enabled`. Sinon, la
    // ligne suivante du journal pourrait se perdre.
    fn callsite_enabled(&self, metadata: &'static tracing::Metadata<'static>) -> tracing::subscriber::Interest {
        if metadata.target() == Self::TARGET {
            tracing::subscriber::Interest::sometimes()
        } else {
            tracing::subscriber::Interest::always()
        }
    }

    fn max_level_hint(&self) -> Option<tracing::level_filters::LevelFilter> {
        Some(tracing::level_filters::LevelFilter::TRACE)
    }

    fn event_enabled(&self, event: &tracing::Event<'_>, _: &tracing_subscriber::layer::Context<'_, S>) -> bool {
        /// Le message de l'événement, et son erreur.
        #[derive(Default)]
        struct Line {
            message: String,
            error: String,
        }
        impl tracing::field::Visit for Line {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                match field.name() {
                    "message" => self.message = format!("{value:?}"),
                    "error" => self.error = format!("{value:?}"),
                    _ => {}
                }
            }
        }

        if !self.hidden || event.metadata().target() != Self::TARGET {
            return true;
        }
        let mut line = Line::default();
        event.record(&mut line);
        !(line.message == Self::MESSAGE && line.error.contains(Self::CAUSE))
    }
}

/// Efface le journal à la fin d'une session (déconnexion, ou session fermée
/// par le serveur). Sans journal en fichier (essais), rien.
pub fn clear() {
    if let Some(journal) = JOURNAL.get()
        && let Err(e) = journal.clear()
    {
        tracing::warn!("journal impossible à effacer : {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::random_hex;

    /// Un dossier neuf, supprimé à la fin de l'essai.
    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("alpaga-journal-{}", random_hex(8).unwrap())))
        }

        fn read(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.0.join(name)).ok()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn line(journal: &LogFile, text: &str) {
        (&*journal).write_all(format!("{text}\n").as_bytes()).unwrap();
    }

    /// Seule l'erreur sans conséquence disparaît du journal (#1418).
    #[test]
    fn une_invitation_annulee_ne_laisse_rien() {
        use tracing::level_filters::LevelFilter;
        use tracing_subscriber::{EnvFilter, Registry, filter::FilterExt, fmt, layer::Filter, prelude::*};

        // L'erreur que rend serde, comme dans le SDK.
        #[derive(Debug, serde::Deserialize)]
        struct Invite {
            #[allow(dead_code)]
            display_name: String,
        }
        #[derive(Debug, serde::Deserialize)]
        struct Autre {
            #[allow(dead_code)]
            url: String,
        }
        let written = |hidden: bool| {
            let dir = Dir::new();
            let journal = Arc::new(LogFile::open(&dir.0, MAX_SIZE).unwrap());
            let filter = EnvFilter::new("matrix_sdk=warn").and(RevokedInvites { hidden });
            // Le niveau reste celui du premier filtre.
            assert_eq!(Filter::<Registry>::max_level_hint(&filter), Some(LevelFilter::WARN));
            let layer = fmt::layer().with_ansi(false).with_writer(journal).with_filter(filter);
            tracing::subscriber::with_default(tracing_subscriber::registry().with(layer), || {
                let error = serde_json::from_str::<Invite>("{}").unwrap_err();
                tracing::error!(
                    target: "matrix_sdk::latest_events::latest_event::builder",
                    ?error,
                    "Failed to deserialize the event when looking for a suitable latest event"
                );
                tracing::error!(target: "matrix_sdk::latest_events::latest_event::builder", ?error, "autre message");
                let error = serde_json::from_str::<Autre>("{}").unwrap_err();
                tracing::error!(
                    target: "matrix_sdk::latest_events::latest_event::builder",
                    ?error,
                    "Failed to deserialize the event when looking for a suitable latest event"
                );
                tracing::debug!(target: "matrix_sdk::latest_events::latest_event::builder", "sous le niveau");
                // La ligne qui suit une ligne écartée n'est pas perdue, d'où qu'elle vienne.
                let error = serde_json::from_str::<Invite>("{}").unwrap_err();
                tracing::error!(
                    target: "matrix_sdk::latest_events::latest_event::builder",
                    ?error,
                    "Failed to deserialize the event when looking for a suitable latest event"
                );
                tracing::warn!(target: "matrix_sdk::client", "la suivante");
            });
            dir.read(FILE).unwrap()
        };

        let lines = written(true);
        assert_eq!(lines.lines().count(), 3, "{lines}");
        assert!(lines.contains("la suivante"), "{lines}");
        assert!(lines.contains("autre message") && lines.contains("missing field `url`"), "{lines}");
        // Avec `RUST_LOG`, toutes les lignes s'écrivent.
        assert_eq!(written(false).lines().count(), 5);
    }

    #[test]
    fn rotation_au_lancement() {
        let dir = Dir::new();
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(dir.0.join(PREVIOUS), "très ancien\n").unwrap();
        fs::write(dir.0.join(FILE), "x".repeat(120)).unwrap();

        let journal = LogFile::open(&dir.0, 100).unwrap();
        line(&journal, "nouveau lancement");
        assert_eq!(dir.read(PREVIOUS).unwrap(), "x".repeat(120), "le trop gros devient le précédent");
        assert_eq!(dir.read(FILE).unwrap(), "nouveau lancement\n");

        // Sous la limite, le fichier courant continue.
        drop(journal);
        let journal = LogFile::open(&dir.0, 100).unwrap();
        line(&journal, "relance");
        assert_eq!(dir.read(FILE).unwrap(), "nouveau lancement\nrelance\n");
        assert_eq!(dir.read(PREVIOUS).unwrap(), "x".repeat(120));
    }

    #[test]
    fn rotation_en_cours_de_route() {
        let dir = Dir::new();
        let journal = LogFile::open(&dir.0, 100).unwrap();
        for i in 0..30 {
            line(&journal, &format!("ligne {i:02} du journal"));
        }
        let current = dir.read(FILE).unwrap();
        let previous = dir.read(PREVIOUS).unwrap();
        // 30 lignes de 20 octets : jamais plus de 100 octets par fichier, et
        // les dernières lignes toujours là, dans l'ordre.
        assert!(current.len() <= 100 && previous.len() <= 100, "{current:?} {previous:?}");
        assert!(current.ends_with("ligne 29 du journal\n"), "{current:?}");
        let kept: Vec<&str> = previous.lines().chain(current.lines()).collect();
        let expected: Vec<String> = (30 - kept.len()..30).map(|i| format!("ligne {i:02} du journal")).collect();
        assert_eq!(kept, expected);
        assert!(kept.len() >= 10, "{kept:?}");
    }

    #[test]
    fn effacement() {
        let dir = Dir::new();
        let journal = LogFile::open(&dir.0, 100).unwrap();
        for i in 0..10 {
            line(&journal, &format!("ligne {i:02} du journal"));
        }
        assert!(dir.read(PREVIOUS).is_some());

        journal.clear().unwrap();
        assert_eq!(dir.read(PREVIOUS), None);
        assert_eq!(dir.read(FILE).unwrap(), "");
        line(&journal, "après la déconnexion");
        assert_eq!(dir.read(FILE).unwrap(), "après la déconnexion\n");
        // Deux fois de suite : rien à effacer, pas d'erreur.
        journal.clear().unwrap();
        journal.clear().unwrap();
    }

    /// Sur Mac et Linux, seule la session de l'agent lit le journal : dossier
    /// en 0700 et fichiers en 0600, même créés avant par une autre version,
    /// après une rotation comme après l'effacement.
    #[cfg(unix)]
    #[test]
    fn droits_reserves_a_la_session() {
        use std::os::unix::fs::PermissionsExt;

        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let dir = Dir::new();
        fs::create_dir_all(&dir.0).unwrap();
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(dir.0.join(FILE), "ancien\n").unwrap();
        fs::set_permissions(dir.0.join(FILE), fs::Permissions::from_mode(0o644)).unwrap();

        let journal = LogFile::open(&dir.0, 100).unwrap();
        assert_eq!(mode(&dir.0), 0o700);
        assert_eq!(mode(&dir.0.join(FILE)), 0o600);
        for i in 0..10 {
            line(&journal, &format!("ligne {i:02} du journal"));
        }
        assert_eq!(mode(&dir.0.join(PREVIOUS)), 0o600);
        assert_eq!(mode(&dir.0.join(FILE)), 0o600);
        journal.clear().unwrap();
        assert_eq!(mode(&dir.0.join(FILE)), 0o600);

        // Un dossier neuf naît en 0700.
        let fresh = dir.0.join("neuf");
        LogFile::open(&fresh, 100).unwrap();
        assert_eq!(mode(&fresh), 0o700);
        assert_eq!(mode(&fresh.join(FILE)), 0o600);
    }

    /// Les lignes de `tracing` arrivent dans le fichier, sans les codes de couleur.
    #[test]
    fn lignes_de_tracing() {
        use tracing_subscriber::fmt;

        let dir = Dir::new();
        let journal = Arc::new(LogFile::open(&dir.0, MAX_SIZE).unwrap());
        let subscriber = fmt().with_ansi(false).with_writer(journal.clone()).finish();
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!("synchronisation : en marche");
            tracing::warn!(salon = "!canal:exemple.test", "réglage illisible");
        });
        let written = dir.read(FILE).unwrap();
        assert_eq!(written.lines().count(), 2, "{written}");
        assert!(written.lines().next().unwrap().ends_with("synchronisation : en marche"), "{written}");
        assert!(written.contains("WARN") && written.contains("réglage illisible"), "{written}");
        assert!(!written.contains('\u{1b}'), "codes de couleur : {written:?}");
    }
}
