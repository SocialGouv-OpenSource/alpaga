use std::{
    ffi::{OsStr, OsString, c_void},
    fs::File,
    io::Read,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{
            ERROR_ALREADY_EXISTS, GENERIC_ALL, HANDLE, HANDLE_FLAG_INHERIT, HLOCAL, LocalFree, SetHandleInformation,
            WAIT_OBJECT_0,
        },
        Security::{
            ACL,
            Authorization::{
                ConvertSidToStringSidW, EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, SE_FILE_OBJECT,
                SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
            },
            CreateRestrictedToken, CreateWellKnownSid, DACL_SECURITY_INFORMATION, DISABLE_MAX_PRIVILEGE,
            DeriveCapabilitySidsFromName, FreeSid, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation,
            Isolation::{
                CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
            },
            NO_INHERITANCE, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES,
            SUB_CONTAINERS_AND_OBJECTS_INHERIT, SetTokenInformation, TOKEN_ADJUST_DEFAULT,
            TOKEN_APPCONTAINER_INFORMATION, TOKEN_ASSIGN_PRIMARY, TOKEN_DEFAULT_DACL, TOKEN_DUPLICATE, TOKEN_GROUPS,
            TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER, TokenAppContainerSid,
            TokenDefaultDacl, TokenElevationType, TokenIntegrityLevel, TokenIsAppContainer,
            TokenIsLessPrivilegedAppContainer, TokenLogonSid, TokenUser, WinBuiltinAdministratorsSid,
        },
        Storage::FileSystem::{
            DDD_EXACT_MATCH_ON_REMOVE, DDD_NO_BROADCAST_SYSTEM, DDD_REMOVE_DEFINITION, DefineDosDeviceW,
            FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ,
        },
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOB_OBJECT_UILIMIT, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_BASIC_UI_RESTRICTIONS,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
                JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, QueryInformationJobObject,
                SetInformationJobObject, TerminateJobObject,
            },
            Pipes::CreatePipe,
            Threading::{
                CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, DeleteProcThreadAttributeList,
                EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, GetExitCodeProcess, InitializeProcThreadAttributeList,
                LPPROC_THREAD_ATTRIBUTE_LIST, OpenProcessToken, PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
                PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                PROC_THREAD_ATTRIBUTE_JOB_LIST, PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY,
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
                UpdateProcThreadAttribute, WaitForSingleObject,
            },
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, Result},
};

pub fn main() -> i32 {
    let mut args = std::env::args_os().skip(1);
    match args.next().and_then(|verb| verb.into_string().ok()).as_deref() {
        Some("lancer") => launch(args.collect()),
        Some("effacer") => {
            let name = HSTRING::from(args.next().expect("nom").as_os_str());
            let done = unsafe { DeleteAppContainerProfile(&name) };
            println!("profil effacé : {done:?}");
            i32::from(done.is_err())
        }
        _ => {
            eprintln!("bac lancer | sonde | effacer | service | avec-service");
            2
        }
    }
}

// ---------------------------------------------------------------- lancer

struct Order {
    name: OsString,
    caps: Vec<OsString>,
    lpac: bool,
    /// Les interdictions d'interface du travail.
    interface: bool,
    /// Aucun appel graphique (win32k).
    silent: bool,
    /// Aucun processus enfant.
    childless: bool,
    /// Le compte de la personne n'ouvre plus rien.
    nobody: bool,
    /// Le lanceur est lui-même dans un travail.
    nested: bool,
    write: Vec<OsString>,
    /// Un nom de périphérique, `Q:` ou un mot, et le dossier où il mène.
    names: Vec<(OsString, OsString)>,
    read: Vec<OsString>,
    envs: Vec<(OsString, OsString)>,
    limit: Duration,
    cwd: OsString,
    command: Vec<OsString>,
}

fn order(args: Vec<OsString>) -> Order {
    let mut args = args.into_iter();
    let mut order = Order {
        name: args.next().expect("nom du conteneur"),
        caps: vec![],
        lpac: false,
        interface: false,
        silent: false,
        childless: false,
        nobody: false,
        nested: false,
        write: vec![],
        names: vec![],
        read: vec![],
        envs: vec![],
        limit: Duration::from_secs(60),
        cwd: OsString::new(),
        command: vec![],
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().expect("valeur");
        match arg.to_str().expect("option lisible") {
            "--cap" => order.caps.push(value()),
            "--lpac" => order.lpac = true,
            "--interface" => order.interface = true,
            "--sans-graphique" => order.silent = true,
            "--sans-enfant" => order.childless = true,
            "--sans-compte" => order.nobody = true,
            "--dans-un-travail" => order.nested = true,
            "--ecrire" => order.write.push(value()),
            "--nom" => {
                let pair = value().into_string().expect("nom lisible");
                let (name, folder) = pair.split_once('=').expect("NOM=DOSSIER");
                order.names.push((name.into(), folder.into()));
            }
            "--lire" => order.read.push(value()),
            "--cwd" => order.cwd = value(),
            "--delai" => order.limit = Duration::from_secs(value().to_str().unwrap().parse().unwrap()),
            "--env" => {
                let pair = value().into_string().expect("variable lisible");
                let (name, value) = pair.split_once('=').expect("NOM=VALEUR");
                order.envs.push((name.into(), value.into()));
            }
            "--commande" => {
                order.command = args.collect();
                break;
            }
            other => panic!("option inconnue : {other}"),
        }
    }
    order
}

fn launch(args: Vec<OsString>) -> i32 {
    let order = order(args);
    println!("== lanceur : {}", token());
    let started = Instant::now();
    let named: Result<Vec<Named>> = order.names.iter().map(|(name, folder)| Named::new(name, folder)).collect();
    let named = match named {
        Ok(named) => named,
        Err(refused) => {
            println!("== REFUS du nom : {refused}");
            return 3;
        }
    };
    let done = unsafe { confined(&order) };
    drop(named);
    match done {
        Ok((code, stdout, stderr)) => {
            println!("== code={code:#x} en {} ms", started.elapsed().as_millis());
            print!("{}", String::from_utf8_lossy(&stdout));
            if !stderr.is_empty() {
                println!("== erreurs\n{}", String::from_utf8_lossy(&stderr));
            }
            i32::from(code != 0)
        }
        Err(refused) => {
            println!("== REFUS : {refused}");
            3
        }
    }
}

/// Un nom provisoire pour un dossier (`DefineDosDevice`), retiré ensuite. Il vaut pour la
/// session de l'agent, et le bureau n'en est pas prévenu.
struct Named(HSTRING, HSTRING);

impl Named {
    fn new(name: &OsStr, folder: &OsStr) -> Result<Self> {
        let named = Self(HSTRING::from(name), HSTRING::from(folder));
        unsafe { DefineDosDeviceW(DDD_NO_BROADCAST_SYSTEM, &named.0, &named.1)? };
        Ok(named)
    }
}

impl Drop for Named {
    fn drop(&mut self) {
        let flags = DDD_REMOVE_DEFINITION | DDD_EXACT_MATCH_ON_REMOVE | DDD_NO_BROADCAST_SYSTEM;
        println!("== nom retiré : {:?}", unsafe { DefineDosDeviceW(flags, &self.0, &self.1) });
    }
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Le profil, créé s'il manque. Rend son SID.
unsafe fn container(name: &OsStr) -> Result<PSID> {
    let name = HSTRING::from(name);
    let made = unsafe { CreateAppContainerProfile(&name, &name, &name, None) };
    match made {
        Ok(sid) => {
            println!("== profil créé");
            Ok(sid)
        }
        Err(e) if e.code() == ERROR_ALREADY_EXISTS.to_hresult() => {
            println!("== profil déjà là");
            unsafe { DeriveAppContainerSidFromAppContainerName(&name) }
        }
        Err(e) => Err(e),
    }
}

/// Ajoute au droits de `path` ceux de `sid`.
unsafe fn grant(path: &OsStr, sid: PSID, access: u32, inherit: bool) -> Result<()> {
    let path = HSTRING::from(path);
    let (mut old, mut new, mut descriptor) =
        (ptr::null_mut::<ACL>(), ptr::null_mut::<ACL>(), PSECURITY_DESCRIPTOR::default());
    unsafe {
        GetNamedSecurityInfoW(
            &path,
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(&mut old),
            None,
            &mut descriptor,
        )
        .ok()?;
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: access,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: if inherit { SUB_CONTAINERS_AND_OBJECTS_INHERIT } else { NO_INHERITANCE },
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                ptstrName: PWSTR(sid.0.cast()),
                ..Default::default()
            },
        };
        let built = SetEntriesInAclW(Some(&[entry]), Some(old), &mut new).ok();
        let set = built.and_then(|()| {
            SetNamedSecurityInfoW(&path, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(new), None).ok()
        });
        LocalFree(Some(HLOCAL(new.cast())));
        LocalFree(Some(HLOCAL(descriptor.0)));
        set
    }
}

unsafe fn told(token: &OwnedHandle, class: TOKEN_INFORMATION_CLASS) -> Result<Vec<usize>> {
    let (token, mut size) = (HANDLE(token.as_raw_handle()), 0);
    unsafe {
        let _ = GetTokenInformation(token, class, None, 0, &mut size);
        let mut said = vec![0; (size as usize).div_ceil(size_of::<usize>()).max(1)];
        GetTokenInformation(token, class, Some(said.as_mut_ptr().cast()), size, &mut size)?;
        Ok(said)
    }
}

/// Une copie de notre jeton où le compte de la personne, et les administrateurs, ne comptent
/// plus que pour refuser. Avec l'identifiant de sa session, qui compte toujours.
unsafe fn nobody() -> Result<(OwnedHandle, Vec<usize>)> {
    unsafe {
        let mut own = HANDLE::default();
        let access = TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT;
        OpenProcessToken(GetCurrentProcess(), access, &mut own)?;
        let own = OwnedHandle::from_raw_handle(own.0);
        let (user, logon) = (told(&own, TokenUser)?, told(&own, TokenLogonSid)?);
        let (mut admins, mut length) = ([0_u32; 17], 68);
        let admins = PSID(admins.as_mut_ptr().cast());
        CreateWellKnownSid(WinBuiltinAdministratorsSid, None, Some(admins), &mut length)?;
        let user = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let off = [user, admins].map(|sid| SID_AND_ATTRIBUTES { Sid: sid, Attributes: 0 });
        let mut new = HANDLE::default();
        CreateRestrictedToken(HANDLE(own.as_raw_handle()), DISABLE_MAX_PRIVILEGE, Some(&off), None, None, &mut new)?;
        let new = OwnedHandle::from_raw_handle(new.0);
        // Ce qu'iterion crée sans dire de droits s'ouvre à la session, et plus au seul compte.
        let old = told(&new, TokenDefaultDacl)?;
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: GENERIC_ALL.0,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                ptstrName: PWSTR((*logon.as_ptr().cast::<TOKEN_GROUPS>()).Groups[0].Sid.0.cast()),
                ..Default::default()
            },
        };
        let mut acl = ptr::null_mut();
        let old = (*old.as_ptr().cast::<TOKEN_DEFAULT_DACL>()).DefaultDacl;
        SetEntriesInAclW(Some(&[entry]), Some(old), &mut acl).ok()?;
        let default = TOKEN_DEFAULT_DACL { DefaultDacl: acl };
        let size = size_of_val(&default) as u32;
        SetTokenInformation(HANDLE(new.as_raw_handle()), TokenDefaultDacl, (&raw const default).cast(), size)?;
        LocalFree(Some(HLOCAL(acl.cast())));
        Ok((new, logon))
    }
}

unsafe fn capability(name: &OsStr) -> Result<PSID> {
    let name = HSTRING::from(name);
    let (mut groups, mut sids) = (ptr::null_mut(), ptr::null_mut());
    let (mut group_count, mut count) = (0, 0);
    unsafe {
        DeriveCapabilitySidsFromName(&name, &mut groups, &mut group_count, &mut sids, &mut count)?;
        assert_eq!(count, 1, "une seule capacité par nom");
        Ok(*sids)
    }
}

/// Un tuyau : le bout qui lit reste ici, le bout qui écrit s'hérite.
unsafe fn pipe() -> Result<(File, OwnedHandle)> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: ptr::null_mut(),
        bInheritHandle: true.into(),
    };
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    unsafe {
        CreatePipe(&mut read, &mut write, Some(&attributes), 0)?;
        SetHandleInformation(read, HANDLE_FLAG_INHERIT.0, Default::default())?;
        Ok((File::from_raw_handle(read.0), OwnedHandle::from_raw_handle(write.0)))
    }
}

/// Un travail qui emporte tous ses processus quand on le ferme.
unsafe fn job(interface: bool) -> Result<OwnedHandle> {
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null())?;
        let owned = OwnedHandle::from_raw_handle(job.0);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )?;
        if interface {
            // Poignées, presse-papiers (lire, écrire), réglages, écran, atomes, bureau, session.
            let limits = JOBOBJECT_BASIC_UI_RESTRICTIONS { UIRestrictionsClass: JOB_OBJECT_UILIMIT(0xFF) };
            let size = size_of_val(&limits) as u32;
            SetInformationJobObject(job, JobObjectBasicUIRestrictions, (&raw const limits).cast(), size)?;
        }
        Ok(owned)
    }
}

/// La ligne de commande, chaque argument entre guillemets comme
/// `CommandLineToArgvW` les relit.
fn line(command: &[OsString]) -> Vec<u16> {
    let (quote, back) = (u16::from(b'"'), u16::from(b'\\'));
    let mut line = vec![];
    for arg in command {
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

fn block(envs: &[(OsString, OsString)]) -> Vec<u16> {
    let mut envs: Vec<_> = envs.iter().collect();
    envs.sort_by_key(|(name, _)| name.to_ascii_uppercase());
    let mut block = vec![];
    for (name, value) in envs {
        block.extend(name.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

/// Les attributs d'un lancement. Ce qu'ils montrent doit vivre jusqu'au lancement.
struct Attributes(Vec<usize>);

impl Attributes {
    unsafe fn new(count: u32) -> Result<Self> {
        let mut size = 0;
        unsafe {
            // Ce premier appel échoue toujours : il dit la taille.
            let _ = InitializeProcThreadAttributeList(None, count, None, &mut size);
            let mut list = Self(vec![0; size.div_ceil(size_of::<usize>())]);
            InitializeProcThreadAttributeList(Some(list.list()), count, None, &mut size)?;
            Ok(list)
        }
    }

    fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.0.as_mut_ptr().cast())
    }

    unsafe fn set<T>(&mut self, attribute: u32, value: &[T]) -> Result<()> {
        unsafe {
            UpdateProcThreadAttribute(
                self.list(),
                0,
                attribute as usize,
                Some(value.as_ptr().cast::<c_void>()),
                size_of_val(value),
                None,
                None,
            )
        }
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.list()) }
    }
}

unsafe fn confined(order: &Order) -> Result<(u32, Vec<u8>, Vec<u8>)> {
    unsafe {
        let sid = container(&order.name)?;
        println!("== SID {}", text(sid));
        for path in &order.write {
            grant(path, sid, FILE_ALL_ACCESS.0, true)?;
        }
        for path in &order.read {
            grant(path, sid, FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0, false)?;
        }
        let nobody = if order.nobody { Some(nobody()?) } else { None };
        if let Some((_, logon)) = &nobody {
            // Le droit du conteneur ne suffit pas : il en faut un aussi au jeton. La session de la personne.
            let logon = (*logon.as_ptr().cast::<TOKEN_GROUPS>()).Groups[0].Sid;
            println!("== session {}", text(logon));
            let own = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("données locales"));
            let own = own.join("Packages").join(&order.name).into_os_string();
            for path in order.write.iter().chain([&own]) {
                grant(path, logon, FILE_ALL_ACCESS.0, true)?;
            }
            for path in &order.read {
                grant(path, logon, FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0, false)?;
            }
        }
        const SE_GROUP_ENABLED: u32 = 4;
        let mut caps = vec![];
        for name in &order.caps {
            caps.push(SID_AND_ATTRIBUTES { Sid: capability(name)?, Attributes: SE_GROUP_ENABLED });
        }
        let security = [SECURITY_CAPABILITIES {
            AppContainerSid: sid,
            // Sans capacité, un pointeur non nul est refusé.
            Capabilities: if caps.is_empty() { ptr::null_mut() } else { caps.as_mut_ptr() },
            CapabilityCount: caps.len() as u32,
            Reserved: 0,
        }];
        let ((mut stdout, stdout_write), (mut stderr, stderr_write)) = (pipe()?, pipe()?);
        let inherited = [HANDLE(stdout_write.as_raw_handle()), HANDLE(stderr_write.as_raw_handle())];
        if order.nested {
            AssignProcessToJobObject(CreateJobObjectW(None, PCWSTR::null())?, GetCurrentProcess())?;
        }
        let mut nested = false.into();
        IsProcessInJob(GetCurrentProcess(), None, &mut nested)?;
        println!("== lanceur dans un travail : {}", nested.as_bool());
        let job = job(order.interface)?;
        let jobs = [HANDLE(job.as_raw_handle())];
        // PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT
        let less = [1u32];
        // PROCESS_CREATION_MITIGATION_POLICY_WIN32K_SYSTEM_CALL_DISABLE_ALWAYS_ON
        let silent = [1u64 << 28];
        // PROCESS_CREATION_CHILD_PROCESS_RESTRICTED
        let childless = [1u32];
        let mut attributes = Attributes::new(6)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &security)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
        if order.lpac {
            attributes.set(PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY, &less)?;
        }
        if order.silent {
            attributes.set(PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, &silent)?;
        }
        if order.childless {
            attributes.set(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, &childless)?;
        }
        let mut startup = STARTUPINFOEXW { lpAttributeList: attributes.list(), ..Default::default() };
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdOutput = inherited[0];
        startup.StartupInfo.hStdError = inherited[1];
        let (program, mut command, envs) =
            (HSTRING::from(order.command[0].as_os_str()), line(&order.command), block(&order.envs));
        let cwd = wide(&order.cwd);
        let mut process = PROCESS_INFORMATION::default();
        let made = CreateProcessAsUserW(
            nobody.as_ref().map(|(token, _)| HANDLE(token.as_raw_handle())),
            &program,
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            true,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
            Some(envs.as_ptr().cast()),
            PCWSTR(cwd.as_ptr()),
            (&raw const startup).cast(),
            &mut process,
        );
        drop((stdout_write, stderr_write));
        FreeSid(sid);
        made.inspect_err(|_| println!("== refusé par CreateProcessAsUserW"))?;
        let (process, _thread) =
            (OwnedHandle::from_raw_handle(process.hProcess.0), OwnedHandle::from_raw_handle(process.hThread.0));
        let [out, err] = [&mut stdout, &mut stderr].map(|pipe| pipe.try_clone().expect("tuyau"));
        let [out, err] = [out, err].map(|mut pipe| {
            std::thread::spawn(move || {
                let mut said = vec![];
                let _ = pipe.read_to_end(&mut said);
                said
            })
        });
        let handle = HANDLE(process.as_raw_handle());
        let ended = WaitForSingleObject(handle, order.limit.as_millis() as u32) == WAIT_OBJECT_0;
        let mut count = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        QueryInformationJobObject(
            Some(jobs[0]),
            JobObjectBasicAccountingInformation,
            (&raw mut count).cast(),
            size_of_val(&count) as u32,
            None,
        )?;
        println!("== travail : {} processus en tout, {} encore là", count.TotalProcesses, count.ActiveProcesses);
        TerminateJobObject(jobs[0], 0xDEAD)?;
        if !ended {
            println!("== arrêté : trop long");
        }
        WaitForSingleObject(handle, 10_000);
        let mut code = 0;
        GetExitCodeProcess(handle, &mut code)?;
        Ok((code, out.join().unwrap(), err.join().unwrap()))
    }
}

// ----------------------------------------------------------------- sonde

unsafe fn text(sid: PSID) -> String {
    let mut text = PWSTR::null();
    unsafe {
        if ConvertSidToStringSidW(sid, &mut text).is_err() {
            return "illisible".to_owned();
        }
        let said = text.to_string().unwrap_or_default();
        LocalFree(Some(HLOCAL(text.0.cast())));
        said
    }
}

/// Ce que dit le jeton de ce processus.
pub fn token() -> String {
    unsafe {
        let mut token = HANDLE::default();
        if let Err(e) = OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) {
            return format!("jeton illisible : {e}");
        }
        let _owned = OwnedHandle::from_raw_handle(token.0);
        let read = |class: TOKEN_INFORMATION_CLASS| {
            let (mut buffer, mut size) = (vec![0u64; 64], 0);
            let room = size_of_val(&buffer[..]) as u32;
            GetTokenInformation(token, class, Some(buffer.as_mut_ptr().cast()), room, &mut size).map(|()| buffer)
        };
        let number = |class| read(class).map_or("?".to_owned(), |buffer| (buffer[0] as u32).to_string());
        let container = read(TokenAppContainerSid).map_or("?".to_owned(), |buffer| {
            let sid = (*buffer.as_ptr().cast::<TOKEN_APPCONTAINER_INFORMATION>()).TokenAppContainer;
            if sid.is_invalid() { "aucun".to_owned() } else { text(sid) }
        });
        let integrity = read(TokenIntegrityLevel).map_or("?".to_owned(), |buffer| {
            let sid = (*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
            format!("{:#x}", *GetSidSubAuthority(sid, u32::from(*GetSidSubAuthorityCount(sid)) - 1))
        });
        format!(
            "conteneur={} moindre={} intégrité={integrity} élévation={} sid={container}",
            number(TokenIsAppContainer),
            number(TokenIsLessPrivilegedAppContainer),
            number(TokenElevationType),
        )
    }
}
