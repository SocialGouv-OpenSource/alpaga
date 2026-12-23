//! Mémoire de l'app, pour le journal (#703).
//!
//! Sur Mac, l'empreinte (`phys_footprint`) : c'est le chiffre du Moniteur
//! d'activité, donc celui que voit l'agent, et celui du budget
//! (`docs/mesures.md`). La page, elle, tourne dans les processus de WebKit, que
//! le système rattache à Alpaga : leur mémoire s'ajoute à celle du moteur.
//!
//! Sous Linux, la taille résidente du moteur seul. Sous Windows, rien encore.

/// Mémoire du moteur, en Kio.
pub(super) fn engine_kib() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        vm_rss(&status)
    }
    #[cfg(target_os = "macos")]
    {
        mac::footprint_kib(std::process::id().cast_signed())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// Mémoire de toute l'app : « mémoire 420 Mo (moteur 180, page 200, … ) », ou
/// celle du moteur seul quand la page n'a pas pu être lue.
pub(super) fn app_label() -> String {
    #[cfg(target_os = "macos")]
    let page = mac::webkit_kib();
    #[cfg(not(target_os = "macos"))]
    let page = Vec::new();
    label(engine_kib(), &page)
}

/// Ce que fait un processus de WebKit, pour le journal.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn role(process: &str) -> Option<&'static str> {
    Some(match process.strip_prefix("com.apple.WebKit.")? {
        "WebContent" => "page",
        "GPU" => "graphismes",
        "Networking" => "réseau",
        _ => "autres",
    })
}

fn label(engine: Option<u64>, page: &[(&str, u64)]) -> String {
    let Some(engine) = engine else { return "mémoire du moteur non lue".into() };
    if page.is_empty() {
        return format!("mémoire du moteur {} Mo", engine / 1024);
    }
    let total = engine + page.iter().map(|(_, kib)| kib).sum::<u64>();
    let mut parts = vec![format!("moteur {}", engine / 1024)];
    for name in ["page", "graphismes", "réseau", "autres"] {
        let kib: u64 = page.iter().filter(|(role, _)| *role == name).map(|(_, kib)| kib).sum();
        if kib > 0 {
            parts.push(format!("{name} {}", kib / 1024));
        }
    }
    format!("mémoire {} Mo ({})", total / 1024, parts.join(", "))
}

/// La ligne `VmRSS:   12345 kB` de `/proc/self/status`.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn vm_rss(status: &str) -> Option<u64> {
    status.lines().find_map(|line| line.strip_prefix("VmRSS:")?.trim().strip_suffix("kB")?.trim().parse().ok())
}

/// Les processus du Mac, par `libproc` : sans lancer de programme. `ps`, lancé
/// avant, échouait quand l'app manquait de fichiers ouverts (#864), et le
/// relevé se perdait au moment où il servait.
#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, c_char, c_int, c_void};

    /// `rusage_info_v0` de `<sys/resource.h>`.
    #[repr(C)]
    #[derive(Default)]
    struct Usage {
        uuid: [u8; 16],
        user_time: u64,
        system_time: u64,
        pkg_idle_wkups: u64,
        interrupt_wkups: u64,
        pageins: u64,
        wired_size: u64,
        resident_size: u64,
        phys_footprint: u64,
        proc_start_abstime: u64,
        proc_exit_abstime: u64,
    }

    unsafe extern "C" {
        // `<libproc.h>`.
        fn proc_pid_rusage(pid: c_int, flavor: c_int, buffer: *mut Usage) -> c_int;
        fn proc_listallpids(buffer: *mut c_int, size: c_int) -> c_int;
        fn proc_name(pid: c_int, buffer: *mut c_char, size: u32) -> c_int;
        // `<dlfcn.h>`.
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    /// `RTLD_DEFAULT` : toutes les bibliothèques déjà chargées.
    const EVERYWHERE: *mut c_void = -2isize as *mut c_void;

    type ResponsibleFor = unsafe extern "C" fn(c_int) -> c_int;

    /// De quelle app dépend un processus : ceux de WebKit sont lancés par le
    /// système, pas par Alpaga. Apple ne documente pas cette fonction, celle du
    /// Moniteur d'activité. Elle est donc cherchée ici, et non liée à l'app : si
    /// elle disparaît, la page n'est plus comptée, et Alpaga démarre quand même.
    fn responsible_for() -> Option<ResponsibleFor> {
        // SAFETY: nom terminé par un zéro ; `dlsym` rend un pointeur nul si le nom manque.
        let found = unsafe { dlsym(EVERYWHERE, c"responsibility_get_pid_responsible_for_pid".as_ptr()) };
        // SAFETY: signature stable, un pid contre un pid ; le pointeur n'est pas nul.
        (!found.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, ResponsibleFor>(found) })
    }

    /// L'empreinte d'un processus du même compte, en Kio.
    pub fn footprint_kib(pid: c_int) -> Option<u64> {
        let mut usage = Usage::default();
        // SAFETY: `usage` a la forme que la version 0 demande, et vit pendant l'appel.
        let read = unsafe { proc_pid_rusage(pid, 0, &raw mut usage) } == 0;
        (read && usage.phys_footprint > 0).then_some(usage.phys_footprint / 1024)
    }

    /// Les processus de WebKit d'Alpaga : leur rôle et leur empreinte.
    pub fn webkit_kib() -> Vec<(&'static str, u64)> {
        let Some(responsible) = responsible_for() else { return Vec::new() };
        let own = std::process::id().cast_signed();
        // Large : quelques processus peuvent naître entre deux lectures.
        let mut pids = vec![0 as c_int; 16 * 1024];
        let size = c_int::try_from(std::mem::size_of_val(pids.as_slice())).unwrap_or(0);
        // SAFETY: le tableau a la taille annoncée, en octets.
        let count = unsafe { proc_listallpids(pids.as_mut_ptr(), size) };
        pids.truncate(usize::try_from(count).unwrap_or(0));
        pids.into_iter()
            // SAFETY: un pid quelconque ; un processus fini rend une erreur.
            .filter(|pid| *pid > 0 && *pid != own && unsafe { responsible(*pid) } == own)
            .filter_map(|pid| Some((super::role(&name(pid)?)?, footprint_kib(pid)?)))
            .collect()
    }

    fn name(pid: c_int) -> Option<String> {
        let mut buffer = [0 as c_char; 256];
        // SAFETY: le tampon a la taille annoncée.
        let len = unsafe { proc_name(pid, buffer.as_mut_ptr(), 256) };
        // SAFETY: `proc_name` termine le nom par un zéro, dans le tampon mis à zéro.
        (len > 0).then(|| unsafe { CStr::from_ptr(buffer.as_ptr()) }.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_memoire_se_lit_dans_proc() {
        let status = "Name:\talpaga\nVmPeak:\t  300000 kB\nVmRSS:\t  123456 kB\nThreads:\t12\n";
        assert_eq!(vm_rss(status), Some(123_456));
        assert_eq!(vm_rss("Name:\talpaga\n"), None);
    }

    #[test]
    fn la_memoire_du_moteur_est_lue_sur_linux_et_mac() {
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            // Un essai occupe au moins 1 Mo, et moins de 64 Go.
            assert!(engine_kib().is_some_and(|kib| (1024..64 * 1024 * 1024).contains(&kib)), "{:?}", engine_kib());
        }
    }

    /// L'empreinte suit ce que le processus occupe : 64 Mo écrits s'y voient.
    /// Une structure mal décrite rendrait un autre champ.
    #[cfg(target_os = "macos")]
    #[test]
    fn l_empreinte_suit_la_memoire_occupee() {
        let before = engine_kib().unwrap();
        let block = vec![1u8; 64 * 1024 * 1024];
        let after = engine_kib().unwrap();
        assert!(std::hint::black_box(&block).iter().step_by(4096).all(|byte| *byte == 1));
        assert!(after >= before + 48 * 1024, "{before} puis {after} Kio");
        // La recherche des processus de WebKit marche, sans rien trouver ici.
        assert!(mac::webkit_kib().is_empty());
    }

    #[test]
    fn la_page_s_ajoute_au_moteur() {
        assert_eq!(role("com.apple.WebKit.WebContent"), Some("page"));
        assert_eq!(role("com.apple.WebKit.GPU"), Some("graphismes"));
        assert_eq!(role("com.apple.audio.SandboxHelper"), None);
        let mo = |n: u64| n * 1024;
        let page = [("réseau", mo(5)), ("page", mo(120)), ("graphismes", mo(40)), ("page", mo(30))];
        assert_eq!(label(Some(mo(100)), &page), "mémoire 295 Mo (moteur 100, page 150, graphismes 40, réseau 5)");
        assert_eq!(label(Some(mo(100)), &[]), "mémoire du moteur 100 Mo");
        assert_eq!(label(None, &page), "mémoire du moteur non lue");
    }
}
