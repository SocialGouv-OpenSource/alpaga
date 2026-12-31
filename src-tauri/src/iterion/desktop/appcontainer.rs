//! Lancer iterion confiné par le système (#1310, ADR 0003). Windows : un
//! AppContainer, que tout compte sait créer, sans droit d'administrateur.
//!
//! Windows refuse au conteneur les fichiers, les programmes et les services du
//! poste qui ne lui sont pas ouverts ; ce qu'iterion lance y reste avec lui. Il
//! n'y a pas de repli sans confinement : sans conteneur, rien n'est lancé.
//!
//! Un conteneur seul lirait encore une partie du registre de l'agent, ses variables
//! d'environnement comprises, son presse-papiers et son écran. D'où deux gardes de
//! plus : le compte de l'agent n'ouvre rien à iterion ([`Nobody`]), et Windows lui
//! refuse tout appel graphique ([`SILENT`]).
//!
//! `std::process::Command` ne sait pas lancer dans un conteneur. Le lancement passe
//! donc par `CreateProcessAsUserW`, et [`Running`] y prend la place de `Child`.
//!
//! Ce qui reste ouvert :
//! - l'adresse et le port joints, dont ceux du réseau interne : Windows ne le
//!   sépare d'internet que sur un poste d'entreprise réglé pour cela ;
//! - ce que tout conteneur peut lire : `C:\Windows`, `C:\Program Files`, et les
//!   réglages du poste dans le registre ;
//! - un disque sans droits d'accès (FAT, exFAT) : une clé USB, le plus souvent.

use std::{
    ffi::{OsStr, OsString, c_void},
    fs::{self, File},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::ExitStatusExt,
    },
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    ptr,
    sync::{Mutex, MutexGuard, PoisonError, TryLockError},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{
            GENERIC_ALL, HANDLE, HANDLE_FLAG_INHERIT, HLOCAL, LocalFree, SetHandleInformation, WAIT_FAILED,
            WAIT_OBJECT_0,
        },
        Security::{
            ACL,
            Authorization::{
                ConvertSidToStringSidW, EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, SE_FILE_OBJECT,
                SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
            },
            CreateRestrictedToken, CreateWellKnownSid, DACL_SECURITY_INFORMATION, DISABLE_MAX_PRIVILEGE, FreeSid,
            GetTokenInformation,
            Isolation::{CreateAppContainerProfile, DeleteAppContainerProfile},
            PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES,
            SUB_CONTAINERS_AND_OBJECTS_INHERIT, SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY,
            TOKEN_DEFAULT_DACL, TOKEN_DUPLICATE, TOKEN_GROUPS, TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TOKEN_USER,
            TokenDefaultDacl, TokenLogonSid, TokenUser, WELL_KNOWN_SID_TYPE, WinBuiltinAdministratorsSid,
            WinBuiltinAnyPackageSid, WinCapabilityInternetClientSid, WinWorldSid,
        },
        Storage::FileSystem::{
            DDD_EXACT_MATCH_ON_REMOVE, DDD_NO_BROADCAST_SYSTEM, DDD_RAW_TARGET_PATH, DDD_REMOVE_DEFINITION, DELETE,
            DefineDosDeviceW, FILE_DELETE_CHILD, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
            QueryDosDeviceW,
        },
        System::{
            JobObjects::{
                CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
                JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
                TerminateJobObject,
            },
            Pipes::CreatePipe,
            Threading::{
                CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, DeleteProcThreadAttributeList,
                EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, GetExitCodeProcess, INFINITE,
                InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, OpenProcessToken,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
                PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute,
                WaitForSingleObject,
            },
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

/// Le début du nom des conteneurs d'iterion. Chaque lancement a le sien : Windows finit
/// d'en effacer un après avoir répondu, et emporterait celui qui reprendrait son nom.
const NAMES: &str = "alpaga.iterion.";
/// Le délai laissé aux processus arrêtés pour disparaître, puis à leur conteneur.
const ENDING: Duration = Duration::from_secs(5);
/// Aucun appel graphique, ni pour iterion ni pour ce qu'il lance : pas d'écran, de
/// fenêtres ni de presse-papiers. Un programme qui en a besoin ne démarre pas.
/// `PROCESS_CREATION_MITIGATION_POLICY_WIN32K_SYSTEM_CALL_DISABLE_ALWAYS_ON`.
const SILENT: u64 = 1 << 28;

/// Un seul lancement à la fois : tout autre conteneur est alors un reste.
static ALONE: Mutex<()> = Mutex::new(());
/// Une seule lettre se choisit à la fois.
static LETTERS: Mutex<()> = Mutex::new(());

fn alone(lock: &'static Mutex<()>) -> MutexGuard<'static, ()> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ce qu'un lancement d'iterion peut toucher.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Bounds {
    /// Le dossier d'iterion : tout s'y lit et s'y lance, rien ne s'y écrit.
    engine: PathBuf,
    /// Le dossier d'exécution : tout s'y lit et s'y écrit, rien ne s'y lance.
    work: Option<PathBuf>,
}

impl Bounds {
    /// iterion dit sa version : il lit son dossier, n'écrit rien, ne joint rien.
    pub(super) fn version(engine: &Path) -> Self {
        Self { engine: engine.to_owned(), work: None }
    }

    /// iterion exécute un workflow dans `work`, et joint internet : Windows ne filtre
    /// ni l'adresse ni le port. Les certificats sont ceux du système.
    pub(super) fn workflow(engine: &Path, work: &Path, _service: &str, _envs: &[(OsString, OsString)]) -> Result<Self> {
        Ok(Self { engine: engine.to_owned(), work: Some(work.to_owned()) })
    }

    pub(super) fn program(&self) -> Command {
        Command::new(&self.engine)
    }
}

/// Rien n'est exigé de ce système : tout Windows où Alpaga tourne a des conteneurs.
/// Une stratégie qui les interdirait fait échouer le lancement.
pub(super) fn refusal() -> Option<&'static str> {
    None
}

/// Efface les conteneurs que des lancements interrompus ont laissés, avec ce qu'iterion y
/// a écrit. Un lancement en cours efface le sien à sa fin.
pub(super) fn forget() -> Result<()> {
    match ALONE.try_lock() {
        Err(TryLockError::WouldBlock) => Ok(()),
        _alone => forget_left(),
    }
}

fn forget_left() -> Result<()> {
    let (names, packages) = (left()?, packages()?);
    let folders: Vec<_> = names.iter().map(|name| packages.join(name.to_os_string())).collect();
    // Les dossiers d'abord : c'est par eux que `left` retrouve un conteneur. Celui qui résiste
    // n'empêche pas d'effacer les autres.
    let mut first = super::leftovers::erase_within(&folders, ENDING).context("dossiers d'anciens conteneurs d'iterion");
    for name in &names {
        first = first.and(delete(name));
    }
    first
}

/// Un conteneur absent n'est pas une erreur, pour Windows non plus.
fn delete(name: &HSTRING) -> Result<()> {
    // SAFETY : une chaîne qui vit jusqu'au retour.
    unsafe { DeleteAppContainerProfile(name) }.context("effacement du conteneur d'iterion")
}

/// Efface un conteneur, puis son dossier : Windows peut le laisser, et s'arrête sur un dossier
/// qu'iterion y a fermé. Un processus qui finit, ou un antivirus, peut le tenir encore un instant.
fn erase(name: &HSTRING) -> Result<()> {
    let (started, folder) = (Instant::now(), packages()?.join(name.to_os_string()));
    loop {
        let container = delete(name);
        let folder = super::leftovers::erase_within(std::slice::from_ref(&folder), ENDING)
            .context("dossier du conteneur d'iterion");
        match container.and(folder) {
            Err(_) if started.elapsed() < ENDING => std::thread::sleep(Duration::from_millis(50)),
            done => return done,
        }
    }
}

/// Là où Windows met le dossier de chaque conteneur, à son nom.
fn packages() -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").context("dossier des données locales")?;
    Ok(Path::new(&local).join("Packages"))
}

/// Les conteneurs d'iterion qui ont encore un dossier.
fn left() -> Result<Vec<HSTRING>> {
    let entries = match fs::read_dir(packages()?) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.context("dossiers des conteneurs")?,
    };
    let names = entries.flatten().map(|entry| entry.file_name());
    Ok(names.filter(|name| name.to_string_lossy().starts_with(NAMES)).map(HSTRING::from).collect())
}

/// Un conteneur neuf. Windows lui donne un dossier à lui, dans les données de l'agent, où
/// iterion écrit ses fichiers temporaires. Lâché, il s'efface, son dossier compris.
struct Container {
    name: HSTRING,
    sid: PSID,
}

impl Container {
    fn new() -> Result<Self> {
        let name = HSTRING::from(format!("{NAMES}{}", crate::storage::random_hex(8)?));
        // SAFETY : une chaîne qui vit jusqu'au retour ; `Drop` rend l'identifiant.
        let sid = unsafe { CreateAppContainerProfile(&name, &name, &name, None) }.context("conteneur d'iterion")?;
        Ok(Self { name, sid })
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        // SAFETY : rendu par `CreateAppContainerProfile`, une seule fois.
        unsafe { FreeSid(self.sid) };
        if let Err(e) = erase(&self.name) {
            tracing::warn!("iterion : son conteneur reste : {e:#}");
        }
    }
}

/// Le jeton d'iterion : une copie du nôtre, où ni le compte de l'agent ni les
/// administrateurs n'ouvrent plus rien. Windows exige alors deux droits sur ce qu'il
/// touche : celui de son conteneur, et celui d'un groupe qui compte encore.
struct Nobody {
    token: OwnedHandle,
    /// L'identifiant de la session de l'agent, un de ces groupes.
    logon: Vec<usize>,
}

impl Nobody {
    fn new() -> windows::core::Result<Self> {
        let (mut own, mut token) = (HANDLE::default(), HANDLE::default());
        let access = TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT;
        // SAFETY : le jeton vient d'être ouvert pour nous.
        let own = unsafe {
            OpenProcessToken(GetCurrentProcess(), access, &mut own)?;
            OwnedHandle::from_raw_handle(own.0)
        };
        let (user, mut admins) = (told(&own, TokenUser)?, known(WinBuiltinAdministratorsSid)?);
        // SAFETY : `TokenUser` rend un `TOKEN_USER`, dont l'identifiant vit dans `user`.
        let user = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let refused =
            [user, PSID(admins.as_mut_ptr().cast())].map(|sid| SID_AND_ATTRIBUTES { Sid: sid, Attributes: 0 });
        // SAFETY : ces identifiants vivent jusqu'au retour ; la copie du jeton est pour nous.
        let token = unsafe {
            CreateRestrictedToken(handle(&own), DISABLE_MAX_PRIVILEGE, Some(&refused), None, None, &mut token)?;
            OwnedHandle::from_raw_handle(token.0)
        };
        let nobody = Self { logon: told(&own, TokenLogonSid)?, token };
        nobody.keep_its_own()?;
        Ok(nobody)
    }

    fn logon(&self) -> PSID {
        // SAFETY : `TokenLogonSid` rend un `TOKEN_GROUPS` d'un groupe, qui vit dans `logon`.
        unsafe { (*self.logon.as_ptr().cast::<TOKEN_GROUPS>()).Groups[0].Sid }
    }

    /// Ce qu'iterion crée sans en dire les droits s'ouvre à sa session : le compte seul ne
    /// le lui rouvrirait pas.
    fn keep_its_own(&self) -> windows::core::Result<()> {
        let old = told(&self.token, TokenDefaultDacl)?;
        // SAFETY : `TokenDefaultDacl` rend un `TOKEN_DEFAULT_DACL`, dont la liste vit dans `old`.
        let old = unsafe { (*old.as_ptr().cast::<TOKEN_DEFAULT_DACL>()).DefaultDacl };
        let mut new = ptr::null_mut();
        // SAFETY : `new` est rendue après son dernier usage.
        unsafe {
            SetEntriesInAclW(Some(&[allow(self.logon(), GENERIC_ALL.0)]), Some(old), &mut new).ok()?;
            let default = TOKEN_DEFAULT_DACL { DefaultDacl: new };
            let done =
                SetTokenInformation(handle(&self.token), TokenDefaultDacl, (&raw const default).cast(), size(&default));
            LocalFree(Some(HLOCAL(new.cast())));
            done
        }
    }
}

/// L'identifiant du compte de l'agent, comme Windows l'écrit.
pub(super) fn account() -> windows::core::Result<String> {
    let (mut own, mut text) = (HANDLE::default(), PWSTR::null());
    // SAFETY : le jeton vient d'être ouvert pour nous ; `TokenUser` rend un `TOKEN_USER`, dont
    // l'identifiant vit dans `user` ; `text` est rendu après son dernier usage.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut own)?;
        let user = told(&OwnedHandle::from_raw_handle(own.0), TokenUser)?;
        ConvertSidToStringSidW((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text)?;
        let account = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(account?)
    }
}

/// Ce que `token` dit de lui.
fn told(token: &OwnedHandle, class: TOKEN_INFORMATION_CLASS) -> windows::core::Result<Vec<usize>> {
    let mut length = 0;
    // SAFETY : le premier appel échoue toujours, et dit la place qu'il faut ; le second la reçoit.
    unsafe {
        let _ = GetTokenInformation(handle(token), class, None, 0, &mut length);
        let mut said = vec![0; (length as usize).div_ceil(size_of::<usize>()).max(1)];
        GetTokenInformation(handle(token), class, Some(said.as_mut_ptr().cast()), length, &mut length)?;
        Ok(said)
    }
}

/// Le dossier d'exécution, tel qu'iterion le voit : une lettre de lecteur, le temps
/// du lancement. iterion résout son chemin depuis la racine du disque, et le
/// conteneur lui ferme `C:\Users`. La lettre ne vaut que pour la session de l'agent.
pub(super) struct View {
    name: HSTRING,
    target: HSTRING,
}

impl View {
    pub(super) fn new(work: &Path) -> Result<Self> {
        let _alone = alone(&LETTERS);
        let mut free = None;
        for letter in (b'D'..=b'Z').rev() {
            let name = HSTRING::from(format!("{}:", char::from(letter)));
            match shown(&name) {
                None if free.is_none() => free = Some(name),
                // Restée d'un plantage : elle montre un dossier de travail du même compte.
                Some(target) if work.parent().is_some_and(|runs| below(&target, runs)) => {
                    let target = HSTRING::from(target);
                    let flags = DDD_REMOVE_DEFINITION | DDD_EXACT_MATCH_ON_REMOVE | DDD_RAW_TARGET_PATH;
                    // SAFETY : deux chaînes qui vivent jusqu'au retour.
                    unsafe { DefineDosDeviceW(flags | DDD_NO_BROADCAST_SYSTEM, &name, &target) }
                        .context("retrait d'une lettre de lecteur restée")?;
                    free = free.or(Some(name));
                }
                _ => {}
            }
        }
        let Some(name) = free else { bail!("aucune lettre de lecteur libre pour le dossier d'iterion") };
        let target = HSTRING::from(work);
        // SAFETY : deux chaînes qui vivent jusqu'au retour.
        unsafe { DefineDosDeviceW(DDD_NO_BROADCAST_SYSTEM, &name, &target) }
            .context("lettre de lecteur du dossier d'iterion")?;
        Ok(Self { name, target })
    }

    /// Le dossier, par sa lettre.
    pub(super) fn root(&self) -> PathBuf {
        PathBuf::from(format!("{}\\", self.name))
    }
}

impl Drop for View {
    fn drop(&mut self) {
        let flags = DDD_REMOVE_DEFINITION | DDD_EXACT_MATCH_ON_REMOVE | DDD_NO_BROADCAST_SYSTEM;
        // SAFETY : deux chaînes qui vivent jusqu'au retour.
        if let Err(e) = unsafe { DefineDosDeviceW(flags, &self.name, &self.target) } {
            tracing::warn!("iterion : la lettre de lecteur de son dossier reste : {e}");
        }
    }
}

/// Ce que montre la lettre `name`, comme Windows l'écrit (`\??\C:\…`). Rien si elle
/// est libre.
fn shown(name: &HSTRING) -> Option<OsString> {
    let mut target = vec![0; 32 * 1024];
    // SAFETY : `target` reçoit au plus sa propre longueur.
    if unsafe { QueryDosDeviceW(name, Some(&mut target)) } == 0 {
        return None;
    }
    Some(OsString::from_wide(target.split(|unit| *unit == 0).next().unwrap_or_default()))
}

/// `target`, écrit par Windows, est un dossier de `runs`.
fn below(target: &OsStr, runs: &Path) -> bool {
    let target = target.to_string_lossy().to_lowercase();
    let runs = format!(r"\??\{}\", runs.to_string_lossy().to_lowercase());
    target.starts_with(&runs)
}

/// iterion dans son conteneur, avec tout ce qu'il a lancé. Les mêmes gestes que
/// `std::process::Child` ; lâché, il s'arrête, et le conteneur s'efface.
pub(super) struct Running {
    pub(super) stdout: Option<File>,
    pub(super) stderr: Option<File>,
    process: OwnedHandle,
    job: OwnedHandle,
    /// Effacé une fois ses processus finis, avant de laisser la place.
    _container: Container,
    _alone: MutexGuard<'static, ()>,
}

impl Running {
    /// A-t-il fini ? `patience` en millisecondes.
    fn ended(&self, patience: u32) -> io::Result<bool> {
        // SAFETY : `process` est ouvert tant que `self` vit.
        match unsafe { WaitForSingleObject(handle(&self.process), patience) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_FAILED => Err(io::Error::last_os_error()),
            _ => Ok(false),
        }
    }

    pub(super) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.ended(0)?.then(|| self.status()).transpose()
    }

    pub(super) fn wait(&mut self) -> io::Result<ExitStatus> {
        self.ended(INFINITE)?;
        self.status()
    }

    fn status(&self) -> io::Result<ExitStatus> {
        let mut code = 0;
        // SAFETY : `process` est ouvert tant que `self` vit.
        unsafe { GetExitCodeProcess(handle(&self.process), &mut code) }?;
        Ok(ExitStatus::from_raw(code))
    }

    /// Arrête iterion et tout ce qu'il a lancé.
    pub(super) fn kill(&mut self) -> io::Result<()> {
        // SAFETY : `job` est ouvert tant que `self` vit.
        Ok(unsafe { TerminateJobObject(handle(&self.job), 1) }?)
    }

    /// Combien de ses processus tournent encore.
    fn left(&self) -> u32 {
        let mut count = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY : `count` reçoit la structure que cette question rend, et sa taille est dite.
        let asked = unsafe {
            QueryInformationJobObject(
                Some(handle(&self.job)),
                JobObjectBasicAccountingInformation,
                (&raw mut count).cast(),
                size(&count),
                None,
            )
        };
        if asked.is_ok() { count.ActiveProcesses } else { 0 }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.kill();
        let started = Instant::now();
        while self.left() > 0 && started.elapsed() < ENDING {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Lance `command` dans un conteneur neuf, aux bornes de `bounds`. Son entrée est
/// vide : le conteneur ne peut pas ouvrir `NUL`.
pub(super) fn spawn(command: Command, bounds: &Bounds) -> Result<Running> {
    let alone = alone(&ALONE);
    if let Err(e) = forget_left() {
        tracing::warn!("iterion : un ancien conteneur reste : {e:#}");
    }
    let container = Container::new()?;
    let nobody = Nobody::new().context("jeton d'iterion")?;
    // Le même droit pour tout conteneur et tout compte : iterion est public, et celui d'un
    // lancement s'ajouterait aux précédents.
    let home = bounds.engine.parent().context("dossier d'iterion")?;
    let (mut package, mut world) = (known(WinBuiltinAnyPackageSid)?, known(WinWorldSid)?);
    let any = [&mut package, &mut world].map(|sid| PSID(sid.as_mut_ptr().cast()));
    grant(home, any, FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0).context("dossier d'iterion")?;
    // Ni lancer, ni changer les droits de ces deux dossiers. Ceux qu'iterion y crée, il peut les
    // fermer : l'effacement les rouvre.
    let access = (FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE | FILE_DELETE_CHILD).0;
    let own = [container.sid, nobody.logon()];
    grant(&packages()?.join(container.name.to_os_string()), own, access).context("dossier du conteneur d'iterion")?;
    let mut internet = known(WinCapabilityInternetClientSid)?;
    let mut capabilities = Vec::new();
    if let Some(work) = &bounds.work {
        grant(work, own, access).context("dossier d'exécution d'iterion")?;
        const SE_GROUP_ENABLED: u32 = 4;
        let internet = PSID(internet.as_mut_ptr().cast());
        capabilities.push(SID_AND_ATTRIBUTES { Sid: internet, Attributes: SE_GROUP_ENABLED });
    }
    let security = [SECURITY_CAPABILITIES {
        AppContainerSid: container.sid,
        // Sans capacité, Windows refuse un pointeur non nul.
        Capabilities: if capabilities.is_empty() { ptr::null_mut() } else { capabilities.as_mut_ptr() },
        CapabilityCount: u32::try_from(capabilities.len())?,
        Reserved: 0,
    }];
    let ((stdout, stdout_end), (stderr, stderr_end)) = (pipe()?, pipe()?);
    let (job, inherited) = (job()?, [handle(&stdout_end), handle(&stderr_end)]);
    let jobs = [handle(&job)];
    let silent = [if needs_screen(&bounds.engine) { 0 } else { SILENT }];
    let mut attributes = Attributes::new(4)?;
    // SAFETY : ce que ces attributs montrent vit jusqu'à la fin de cette fonction.
    unsafe {
        attributes.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &security)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, &silent)?;
    }
    let mut startup = STARTUPINFOEXW { lpAttributeList: attributes.list(), ..Default::default() };
    startup.StartupInfo.cb = size(&startup);
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdOutput = inherited[0];
    startup.StartupInfo.hStdError = inherited[1];
    let program = HSTRING::from(command.get_program());
    let (mut line, envs) = (line(&command), block(&command));
    let cwd = HSTRING::from(command.get_current_dir().context("dossier de lancement d'iterion")?);
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY : chaque pointeur montre une valeur de cette fonction ; `line` et `envs`
    // finissent par un zéro, `envs` par deux.
    unsafe {
        CreateProcessAsUserW(
            Some(handle(&nobody.token)),
            &program,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
            Some(envs.as_ptr().cast()),
            &cwd,
            (&raw const startup).cast(),
            &mut process,
        )
    }
    .context("lancement d'iterion")?;
    // SAFETY : les deux viennent d'être ouverts pour nous.
    let (process, _thread) =
        unsafe { (OwnedHandle::from_raw_handle(process.hProcess.0), OwnedHandle::from_raw_handle(process.hThread.0)) };
    Ok(Running { stdout: Some(stdout), stderr: Some(stderr), process, job, _container: container, _alone: alone })
}

/// Le binaire d'essai, copié sous ce nom, ne démarre pas sans fenêtres. Rien ne change
/// pour iterion.
fn needs_screen(engine: &Path) -> bool {
    cfg!(test) && engine.file_name() == Some(OsStr::new("sonde.exe"))
}

fn handle(owned: &OwnedHandle) -> HANDLE {
    HANDLE(owned.as_raw_handle())
}

fn size<T: ?Sized>(value: &T) -> u32 {
    u32::try_from(size_of_val(value)).expect("une petite structure")
}

/// Un identifiant que Windows connaît d'avance.
fn known(kind: WELL_KNOWN_SID_TYPE) -> windows::core::Result<[u32; 17]> {
    let mut sid = [0; 17];
    let mut length = size(&sid);
    // SAFETY : `sid` a la place du plus long des identifiants (68 octets), et sa taille est dite.
    unsafe { CreateWellKnownSid(kind, None, Some(PSID(sid.as_mut_ptr().cast())), &mut length) }?;
    Ok(sid)
}

/// `access`, à `sid`, pour un dossier et tout ce qu'il contient.
fn allow(sid: PSID, access: u32) -> EXPLICIT_ACCESS_W {
    EXPLICIT_ACCESS_W {
        grfAccessPermissions: access,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
            ptstrName: PWSTR(sid.0.cast()),
            ..Default::default()
        },
    }
}

/// Ouvre `folder` au conteneur et au groupe de `sids` : iterion a besoin des deux.
fn grant(folder: &Path, sids: [PSID; 2], access: u32) -> windows::core::Result<()> {
    let folder = HSTRING::from(folder);
    let (mut old, mut new, mut descriptor) =
        (ptr::null_mut::<ACL>(), ptr::null_mut::<ACL>(), PSECURITY_DESCRIPTOR::default());
    // SAFETY : `old` vit dans `descriptor`, rendu après son dernier usage, comme `new`.
    unsafe {
        let kind = DACL_SECURITY_INFORMATION;
        GetNamedSecurityInfoW(&folder, SE_FILE_OBJECT, kind, None, None, Some(&mut old), None, &mut descriptor).ok()?;
        let done = SetEntriesInAclW(Some(&sids.map(|sid| allow(sid, access))), Some(old), &mut new)
            .ok()
            .and_then(|()| SetNamedSecurityInfoW(&folder, SE_FILE_OBJECT, kind, None, None, Some(new), None).ok());
        LocalFree(Some(HLOCAL(new.cast())));
        LocalFree(Some(HLOCAL(descriptor.0)));
        done
    }
}

/// Un tuyau : le bout qui lit reste ici, iterion hérite de celui qui écrit.
fn pipe() -> windows::core::Result<(File, OwnedHandle)> {
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    let mut attributes = SECURITY_ATTRIBUTES { bInheritHandle: true.into(), ..Default::default() };
    attributes.nLength = size(&attributes);
    // SAFETY : les deux bouts viennent d'être ouverts pour nous.
    let (read, write) = unsafe {
        CreatePipe(&mut read, &mut write, Some(&attributes), 0)?;
        (OwnedHandle::from_raw_handle(read.0), OwnedHandle::from_raw_handle(write.0))
    };
    // SAFETY : `read` est ouvert.
    unsafe { SetHandleInformation(handle(&read), HANDLE_FLAG_INHERIT.0, Default::default())? };
    Ok((read.into(), write))
}

/// Un travail qui emporte tous ses processus quand il se ferme : quand Alpaga
/// s'arrête, plantage compris.
fn job() -> windows::core::Result<OwnedHandle> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY : `job` vient d'être ouvert pour nous ; `limits` est la structure attendue, et sa taille est dite.
    unsafe {
        let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, PCWSTR::null())?.0);
        let kind = JobObjectExtendedLimitInformation;
        SetInformationJobObject(handle(&job), kind, (&raw const limits).cast(), size(&limits))?;
        Ok(job)
    }
}

/// La ligne de commande, chaque argument entre guillemets comme `CommandLineToArgvW`
/// les relit.
fn line(command: &Command) -> Vec<u16> {
    let (quote, back) = (u16::from(b'"'), u16::from(b'\\'));
    let mut line = vec![];
    for arg in std::iter::once(command.get_program()).chain(command.get_args()) {
        if !line.is_empty() {
            line.push(u16::from(b' '));
        }
        line.push(quote);
        let mut slashes = 0;
        for unit in arg.encode_wide() {
            if unit == quote {
                line.extend(std::iter::repeat_n(back, slashes + 1));
            }
            slashes = if unit == back { slashes + 1 } else { 0 };
            line.push(unit);
        }
        line.extend(std::iter::repeat_n(back, slashes));
        line.push(quote);
    }
    line.push(0);
    line
}

/// L'environnement d'iterion : ce que `command` pose, et rien d'Alpaga. Windows exige
/// `LOCALAPPDATA` pour un conteneur, et y met le dossier du conteneur.
fn block(command: &Command) -> Vec<u16> {
    let local = std::env::var_os("LOCALAPPDATA").unwrap_or_default();
    let mut envs: Vec<(&OsStr, &OsStr)> = command.get_envs().filter_map(|(name, value)| Some((name, value?))).collect();
    if !envs.iter().any(|(name, _)| name.eq_ignore_ascii_case("LOCALAPPDATA")) {
        envs.push((OsStr::new("LOCALAPPDATA"), &local));
    }
    envs.sort_by_key(|(name, _)| name.to_ascii_uppercase());
    let mut block = vec![];
    for (name, value) in envs {
        block.extend(name.encode_wide().chain([u16::from(b'=')]).chain(value.encode_wide()).chain([0]));
    }
    block.push(0);
    block
}

/// Les attributs d'un lancement.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> windows::core::Result<Self> {
        let mut room = 0;
        // SAFETY : le premier appel échoue toujours, et dit la place qu'il faut ; le second la reçoit.
        unsafe {
            let _ = InitializeProcThreadAttributeList(None, count, None, &mut room);
            let mut list = vec![0; room.div_ceil(size_of::<usize>())];
            let place = LPPROC_THREAD_ATTRIBUTE_LIST(list.as_mut_ptr().cast());
            InitializeProcThreadAttributeList(Some(place), count, None, &mut room)?;
            Ok(Self(list))
        }
    }

    fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.0.as_mut_ptr().cast())
    }

    /// # Safety
    /// `value` est ce que `attribute` attend, et vit jusqu'au lancement.
    unsafe fn set<T>(&mut self, attribute: u32, value: &[T]) -> windows::core::Result<()> {
        let (list, value, room) = (self.list(), value.as_ptr().cast::<c_void>(), size_of_val(value));
        // SAFETY : promis par l'appelant.
        unsafe { UpdateProcThreadAttribute(list, 0, attribute as usize, Some(value), room, None, None) }
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY : la liste a été faite par `new`.
        unsafe { DeleteProcThreadAttributeList(self.list()) }
    }
}

#[cfg(test)]
#[path = "appcontainer_tests.rs"]
mod tests;
