#![allow(dead_code)]
/// L'aide du moteur dont le bac Windows se sert.
#[cfg(windows)]
mod storage {
    pub fn random_hex(bytes: usize) -> anyhow::Result<String> {
        use std::hash::{BuildHasher, Hasher};
        let some = || std::collections::hash_map::RandomState::new().build_hasher().finish() as u8;
        Ok((0..bytes).map(|_| format!("{:02x}", some())).collect())
    }
}
#[cfg(any(target_os = "macos", windows))]
mod desktop;
