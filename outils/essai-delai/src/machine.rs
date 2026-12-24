//! La machine : processeur, cœurs, jeux d'instructions, mémoire du programme.
//! Rien que la bibliothèque standard : ce fichier se vérifie seul pour Windows.

use std::process::Command;

fn sortie(programme: &str, arguments: &[&str]) -> Option<String> {
    let sortie = Command::new(programme).args(arguments).output().ok().filter(|s| s.status.success())?;
    Some(String::from_utf8_lossy(&sortie.stdout).trim().to_owned()).filter(|texte| !texte.is_empty())
}

#[cfg(target_arch = "x86_64")]
pub fn processeur() -> String {
    use std::arch::x86_64::__cpuid;
    #[allow(unused_unsafe)] // selon la version de Rust
    let lire = |feuille| unsafe { __cpuid(feuille) };
    if lire(0x8000_0000).eax < 0x8000_0004 {
        return "inconnu".into();
    }
    let octets: Vec<u8> = (0x8000_0002u32..=0x8000_0004)
        .map(lire)
        .flat_map(|r| [r.eax, r.ebx, r.ecx, r.edx])
        .flat_map(u32::to_le_bytes)
        .take_while(|octet| *octet != 0)
        .collect();
    String::from_utf8_lossy(&octets).trim().to_owned()
}

#[cfg(not(target_arch = "x86_64"))]
pub fn processeur() -> String {
    sortie("sysctl", &["-n", "machdep.cpu.brand_string"]).unwrap_or_else(|| "inconnu".into())
}

/// Les jeux d'instructions qui comptent pour CTranslate2 et ruy.
#[cfg(target_arch = "x86_64")]
pub fn instructions() -> Vec<(&'static str, bool)> {
    let avx512 = is_x86_feature_detected!("avx512f")
        && is_x86_feature_detected!("avx512cd")
        && is_x86_feature_detected!("avx512vl")
        && is_x86_feature_detected!("avx512dq")
        && is_x86_feature_detected!("avx512bw");
    vec![
        ("SSE4.1", is_x86_feature_detected!("sse4.1")),
        ("AVX", is_x86_feature_detected!("avx")),
        ("AVX2", is_x86_feature_detected!("avx2")),
        ("FMA", is_x86_feature_detected!("fma")),
        ("AVX-512", avx512),
        ("AVX-512 VNNI", is_x86_feature_detected!("avx512vnni")),
    ]
}

#[cfg(target_arch = "aarch64")]
pub fn instructions() -> Vec<(&'static str, bool)> {
    vec![
        ("NEON", std::arch::is_aarch64_feature_detected!("neon")),
        ("dotprod", std::arch::is_aarch64_feature_detected!("dotprod")),
    ]
}

/// La mémoire du programme, en mégaoctets : la plus haute atteinte sous Windows, celle de
/// l'instant ailleurs.
pub fn memoire() -> Option<u64> {
    let numero = std::process::id().to_string();
    if cfg!(windows) {
        let demande = format!("(Get-Process -Id {numero}).PeakWorkingSet64");
        let octets: u64 = sortie("powershell", &["-NoProfile", "-Command", &demande])?.parse().ok()?;
        return Some(octets / 1_000_000);
    }
    let kilo: u64 = sortie("ps", &["-o", "rss=", "-p", &numero])?.parse().ok()?;
    Some(kilo * 1024 / 1_000_000)
}
