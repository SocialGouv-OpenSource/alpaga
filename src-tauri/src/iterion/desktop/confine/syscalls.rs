//! Ce qu'iterion peut demander au noyau (#1316) : une liste, et rien d'autre.
//!
//! Landlock borne les fichiers et les ports TCP. Il ne voit pas le reste : les
//! prises Unix avant Linux 7.1 (le trousseau et le bus de session s'atteignent
//! ainsi), les cousins de TCP comme MPTCP, qui joignent un port qu'il refuse,
//! les droits et les dates des fichiers, la mémoire partagée et les files d'un
//! autre programme, le trousseau du noyau, un programme écrit en mémoire. Une
//! liste de ce qui est refusé en oublierait : ce filtre (seccomp) dit ce qui est
//! permis.
//!
//! La liste vient des appels du moteur d'exécution de Go et de ceux relevés
//! pendant une synthèse d'iterion. Un appel refusé répond `ENOSYS`, comme un
//! noyau qui ne le connaît pas : les programmes savent s'en passer, ou le disent.
//! À chaque nouvelle version d'iterion, les essais `vrai_iterion_*` disent si la
//! liste lui suffit encore.
//!
//! Les appels par l'interface « x32 » portent d'autres numéros : hors de la
//! liste, ils sont refusés. Un appel par l'interface 32 bits arrête le
//! programme, seccompiler l'ajoute à tout filtre.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use seccompiler::{
    BackendError, BpfProgram, SeccompAction,
    SeccompCmpArgLen::Dword,
    SeccompCmpOp::{self, Eq, Ge, Le, MaskedEq},
    SeccompCondition, SeccompFilter, SeccompRule, TargetArch, apply_filter,
};

/// Permis sans condition. Landlock juge les chemins qu'ils lisent ou écrivent et
/// les ports TCP qu'ils joignent ; pas les chemins de ceux qui ne disent que
/// l'état d'un fichier (`stat`, `readlink`).
const ALLOWED: &[libc::c_long] = &[
    // Fichiers.
    libc::SYS_openat,
    libc::SYS_close,
    libc::SYS_close_range,
    libc::SYS_read,
    libc::SYS_write,
    libc::SYS_readv,
    libc::SYS_writev,
    libc::SYS_pread64,
    libc::SYS_pwrite64,
    libc::SYS_lseek,
    libc::SYS_copy_file_range,
    libc::SYS_sendfile,
    libc::SYS_splice,
    libc::SYS_fstat,
    libc::SYS_newfstatat,
    libc::SYS_statx,
    libc::SYS_statfs,
    libc::SYS_fstatfs,
    libc::SYS_faccessat,
    libc::SYS_faccessat2,
    libc::SYS_getdents64,
    libc::SYS_readlinkat,
    libc::SYS_getcwd,
    libc::SYS_chdir,
    libc::SYS_fchdir,
    libc::SYS_mkdirat,
    libc::SYS_unlinkat,
    libc::SYS_renameat,
    libc::SYS_renameat2,
    libc::SYS_linkat,
    libc::SYS_symlinkat,
    libc::SYS_truncate,
    libc::SYS_ftruncate,
    libc::SYS_fallocate,
    libc::SYS_fsync,
    libc::SYS_fdatasync,
    libc::SYS_flock,
    libc::SYS_umask,
    libc::SYS_dup,
    libc::SYS_dup3,
    libc::SYS_pipe2,
    // Mémoire.
    libc::SYS_brk,
    libc::SYS_mmap,
    libc::SYS_munmap,
    libc::SYS_mremap,
    libc::SYS_mprotect,
    libc::SYS_madvise,
    // Fils, heure et signaux reçus.
    libc::SYS_futex,
    libc::SYS_nanosleep,
    libc::SYS_clock_nanosleep,
    libc::SYS_clock_gettime,
    libc::SYS_clock_getres,
    libc::SYS_gettimeofday,
    libc::SYS_sched_yield,
    libc::SYS_sched_getaffinity,
    libc::SYS_getcpu,
    libc::SYS_membarrier,
    libc::SYS_rseq,
    libc::SYS_set_robust_list,
    libc::SYS_set_tid_address,
    libc::SYS_prctl,
    libc::SYS_rt_sigaction,
    libc::SYS_rt_sigprocmask,
    libc::SYS_rt_sigreturn,
    libc::SYS_rt_sigsuspend,
    libc::SYS_sigaltstack,
    libc::SYS_restart_syscall,
    // Le programme et ses enfants.
    libc::SYS_execve,
    libc::SYS_exit,
    libc::SYS_exit_group,
    libc::SYS_wait4,
    libc::SYS_waitid,
    libc::SYS_getpid,
    libc::SYS_gettid,
    libc::SYS_getppid,
    libc::SYS_getuid,
    libc::SYS_geteuid,
    libc::SYS_getgid,
    libc::SYS_getegid,
    libc::SYS_getgroups,
    libc::SYS_getrusage,
    libc::SYS_uname,
    libc::SYS_sysinfo,
    libc::SYS_getrandom,
    // Attentes.
    libc::SYS_epoll_create1,
    libc::SYS_epoll_ctl,
    libc::SYS_epoll_pwait,
    libc::SYS_epoll_pwait2,
    libc::SYS_ppoll,
    libc::SYS_pselect6,
    libc::SYS_eventfd2,
    // Réseau, une fois la prise ouverte.
    libc::SYS_connect,
    libc::SYS_shutdown,
    libc::SYS_getsockname,
    libc::SYS_getpeername,
    libc::SYS_getsockopt,
    libc::SYS_setsockopt,
    libc::SYS_recvfrom,
    libc::SYS_recvmsg,
    libc::SYS_recvmmsg,
];

/// Les mêmes gestes sous leurs anciens numéros, que seul x86_64 a gardés. Go ne
/// les emploie guère ; les faux iterion des essais, des scripts `sh`, si.
#[cfg(target_arch = "x86_64")]
const OLDER: &[libc::c_long] = &[
    libc::SYS_arch_prctl,
    libc::SYS_open,
    libc::SYS_stat,
    libc::SYS_lstat,
    libc::SYS_access,
    libc::SYS_readlink,
    libc::SYS_mkdir,
    libc::SYS_rmdir,
    libc::SYS_unlink,
    libc::SYS_rename,
    libc::SYS_link,
    libc::SYS_symlink,
    libc::SYS_dup2,
    libc::SYS_pipe,
    libc::SYS_poll,
    libc::SYS_select,
    libc::SYS_epoll_wait,
    libc::SYS_time,
    libc::SYS_getpgrp,
    libc::SYS_fork,
    libc::SYS_vfork,
];
#[cfg(not(target_arch = "x86_64"))]
const OLDER: &[libc::c_long] = &[];

/// Les appels qui posent les droits d'un fichier, et la place de ces droits
/// parmi leurs arguments.
const MODES: &[(libc::c_long, u8)] = &[
    (libc::SYS_fchmod, 1),
    (libc::SYS_fchmodat, 2),
    #[cfg(target_arch = "x86_64")]
    (libc::SYS_fchmodat2, 2),
    #[cfg(target_arch = "x86_64")]
    (libc::SYS_chmod, 1),
];

/// Ce qui ferait naître un enfant dans un autre espace de noms du noyau, ou le
/// donnerait à Alpaga au lieu d'iterion : personne n'y relèverait sa fin.
const ASTRAY: i32 = libc::CLONE_NEWNS
    | libc::CLONE_NEWCGROUP
    | libc::CLONE_NEWUTS
    | libc::CLONE_NEWIPC
    | libc::CLONE_NEWUSER
    | libc::CLONE_NEWPID
    | libc::CLONE_NEWNET
    | libc::CLONE_PARENT;

/// Les filtres, prêts à être posés. Le noyau suit le plus sévère des deux.
pub(super) struct Filter {
    /// Répond « fait » à ce qui ne doit rien faire.
    pretended: BpfProgram,
    /// Dit ce qui est permis.
    permitted: BpfProgram,
}

impl Filter {
    pub(super) fn new() -> Result<Self> {
        let filters = || Ok::<_, BackendError>(Self { pretended: pretended()?, permitted: permitted()? });
        filters().context("filtre des appels d'iterion")
    }

    /// Pose les filtres sur le fil qui l'appelle et sur ce qu'il lancera.
    pub(super) fn apply(&self) -> Result<()> {
        // Le second refuse `seccomp`, dont `apply_filter` se sert : il vient en dernier.
        for filter in [&self.pretended, &self.permitted] {
            apply_filter(filter).context("filtre des appels d'iterion")?;
        }
        Ok(())
    }
}

/// Une constante de `libc`, telle que le noyau la reçoit.
fn bits(constant: i32) -> u64 {
    constant.unsigned_abs().into()
}

/// Les conditions d'une règle : la place d'un argument, une comparaison, une valeur.
fn rule(conditions: &[(u8, SeccompCmpOp, u64)]) -> Result<SeccompRule, BackendError> {
    let conditions =
        conditions.iter().cloned().map(|(place, op, value)| SeccompCondition::new(place, Dword, op, value));
    SeccompRule::new(conditions.collect::<Result<_, _>>()?)
}

/// Les droits qu'iterion pose sur ses propres fichiers, réservés à l'agent : il
/// s'arrête si l'appel échoue. Landlock ne juge pas ce geste, où que soit le
/// fichier : permis, il fermerait à l'agent son propre dossier personnel (0600
/// sur un dossier). Il répond donc « fait », et rien ne change. Tout autre droit
/// est refusé ; iterion demande aussi 0644 et 0775, et s'en passe.
fn own_modes() -> Result<BTreeMap<i64, Vec<SeccompRule>>, BackendError> {
    MODES
        .iter()
        .map(|(call, place)| Ok((*call, vec![rule(&[(*place, Eq, 0o600)])?, rule(&[(*place, Eq, 0o700)])?])))
        .collect()
}

fn pretended() -> Result<BpfProgram, BackendError> {
    let arch = TargetArch::try_from(std::env::consts::ARCH)?;
    SeccompFilter::new(own_modes()?, SeccompAction::Allow, SeccompAction::Errno(0), arch)?.try_into()
}

fn permitted() -> Result<BpfProgram, BackendError> {
    // Un appel sans règle est permis ; avec des règles, il l'est si l'une tient.
    // Ceux de `own_modes` ne passent ici que pour recevoir l'autre réponse.
    let mut permitted = own_modes()?;
    permitted.extend(ALLOWED.iter().chain(OLDER).map(|call| (*call, vec![])));
    let mut allow = |call: i64, rules: &[&[(u8, SeccompCmpOp, u64)]]| -> Result<(), BackendError> {
        permitted.insert(call, rules.iter().map(|conditions| rule(conditions)).collect::<Result<_, _>>()?);
        Ok(())
    };

    // TCP et UDP, sur IPv4 et IPv6 : ni prise Unix, ni MPTCP, SMC ou SCTP, dont
    // Landlock ne lit pas le port. Le type compte aussi, ses drapeaux ôtés : sans
    // protocole, `SOCK_SEQPACKET` donne SCTP.
    let kinds = [(libc::SOCK_STREAM, libc::IPPROTO_TCP), (libc::SOCK_DGRAM, libc::IPPROTO_UDP)];
    let sockets: Vec<_> = [libc::AF_INET, libc::AF_INET6]
        .into_iter()
        .flat_map(|family| kinds.map(|(kind, protocol)| [(family, kind, 0), (family, kind, protocol)]))
        .flatten()
        .map(|(family, kind, protocol)| {
            [(0, Eq, bits(family)), (1, MaskedEq(0xf), bits(kind)), (2, Eq, bits(protocol))]
        })
        .collect();
    allow(libc::SYS_socket, &sockets.iter().map(|rule| rule.as_slice()).collect::<Vec<_>>())?;
    // Un envoi qui ouvre lui-même la connexion (TCP Fast Open) évite `connect`,
    // où Landlock lit le port.
    let connected = MaskedEq(bits(libc::MSG_FASTOPEN));
    allow(libc::SYS_sendto, &[&[(3, connected.clone(), 0)]])?;
    allow(libc::SYS_sendmsg, &[&[(2, connected.clone(), 0)]])?;
    allow(libc::SYS_sendmmsg, &[&[(3, connected, 0)]])?;
    allow(libc::SYS_clone, &[&[(0, MaskedEq(bits(ASTRAY)), 0)]])?;
    // Go interrompt ses propres fils par SIGURG, qu'un autre programme ignore.
    // Landlock ne retient ce signal qu'à partir de Linux 6.12.
    allow(libc::SYS_tgkill, &[&[(2, Eq, bits(libc::SIGURG))]])?;
    // Pas `F_SETOWN` et ses voisins : ils font envoyer un signal à un autre programme.
    allow(
        libc::SYS_fcntl,
        &[
            &[(1, Le, bits(libc::F_SETLKW))],
            &[(1, Eq, bits(libc::F_DUPFD_CLOEXEC))],
            &[(1, Ge, bits(libc::F_OFD_GETLK)), (1, Le, bits(libc::F_OFD_SETLKW))],
        ],
    )?;
    // Le lancement range iterion à la tête de son propre groupe de processus,
    // pour l'arrêter avec ses enfants : le filtre est alors déjà posé.
    allow(libc::SYS_setpgid, &[&[(0, Eq, 0), (1, Eq, 0)]])?;
    // Ses propres limites, pas celles d'un autre programme.
    allow(libc::SYS_prlimit64, &[&[(0, Eq, 0)]])?;

    let refused = SeccompAction::Errno(libc::ENOSYS.unsigned_abs());
    let arch = TargetArch::try_from(std::env::consts::ARCH)?;
    SeccompFilter::new(permitted, refused, SeccompAction::Allow, arch)?.try_into()
}
