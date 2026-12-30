//! Les prises qu'iterion peut ouvrir (#1316) : IPv4 et IPv6, rien d'autre.
//!
//! Avant Linux 7.1, Landlock laisse joindre une prise Unix posée dans un
//! dossier : le trousseau et le bus de session s'atteignent ainsi. Ce filtre
//! d'appels système (seccomp) les refuse toutes, sur tous les noyaux. iterion
//! n'en ouvre aucune.
//!
//! Il refuse aussi ce qui en donnerait une par un autre chemin :
//! - `socketpair` : une paire Unix écrit à une prise d'un dossier (`sendto`) ;
//! - `io_uring`, qui ouvre des prises hors de la vue du filtre ;
//! - les mêmes appels par l'interface « x32 », sous leurs autres numéros.
//!
//! Un appel par l'interface 32 bits arrête le programme : seccompiler l'ajoute
//! à tout filtre.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use seccompiler::{
    BackendError, BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule, TargetArch, apply_filter,
};

/// Ce qui distingue le numéro d'un appel « x32 » du même appel en 64 bits.
#[cfg(target_arch = "x86_64")]
const X32: i64 = 0x4000_0000;

/// Le filtre, prêt à être posé.
pub(super) struct Filter(BpfProgram);

impl Filter {
    pub(super) fn new() -> Result<Self> {
        program().map(Self).context("filtre des prises d'iterion")
    }

    /// Pose le filtre sur le fil qui l'appelle et sur ce qu'il lancera.
    pub(super) fn apply(&self) -> Result<()> {
        apply_filter(&self.0).context("filtre des prises d'iterion")
    }
}

fn program() -> Result<BpfProgram, BackendError> {
    let other = |family: i32| {
        SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Ne, u64::from(family.unsigned_abs()))
    };
    // Refusé si la famille n'est ni l'une ni l'autre.
    let family = SeccompRule::new(vec![other(libc::AF_INET)?, other(libc::AF_INET6)?])?;
    // Sans règle, un appel est toujours refusé.
    let mut refused = BTreeMap::from([
        (libc::SYS_socket, vec![family]),
        (libc::SYS_socketpair, vec![]),
        (libc::SYS_io_uring_setup, vec![]),
    ]);
    #[cfg(target_arch = "x86_64")]
    refused.extend([libc::SYS_socket, libc::SYS_socketpair, libc::SYS_io_uring_setup].map(|call| (X32 | call, vec![])));
    let refusal = SeccompAction::Errno(libc::EPERM.unsigned_abs());
    let arch = TargetArch::try_from(std::env::consts::ARCH)?;
    SeccompFilter::new(refused, SeccompAction::Allow, refusal, arch)?.try_into()
}
