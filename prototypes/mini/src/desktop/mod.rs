#[cfg_attr(target_os = "macos", path = "../../../../src-tauri/src/iterion/desktop/seatbelt.rs")]
#[cfg_attr(windows, path = "../../../../src-tauri/src/iterion/desktop/appcontainer.rs")]
mod confine;
#[cfg(target_os = "macos")]
#[path = "../../../../src-tauri/src/iterion/desktop/leftovers.rs"]
mod leftovers;

/// Les aides d'essai du moteur dont les bacs se servent, telles quelles.
mod workflow {
    /// Celui du moteur, sans ses contrôles.
    #[cfg(target_os = "macos")]
    pub fn sweep(parent: &std::path::Path) -> anyhow::Result<()> {
        loop {
            let found: Vec<_> = std::fs::read_dir(parent)?.map(|entry| entry.unwrap().path()).collect();
            if found.is_empty() {
                return Ok(());
            }
            super::leftovers::erase(&found)?;
        }
    }

    #[cfg(test)]
    pub mod tests {
        use std::{fs, path::PathBuf, sync::atomic::AtomicU32};

        pub(crate) struct Dir(pub(crate) PathBuf);

        impl Dir {
            pub(crate) fn new() -> Self {
                static NEXT: AtomicU32 = AtomicU32::new(0);
                let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let dir = std::env::temp_dir().join(format!("alpaga-essai-workflow-{:08x}{next:08x}", std::process::id()));
                fs::create_dir(&dir).unwrap();
                Self(dir)
            }
        }

        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[cfg(unix)]
        pub(crate) fn fake_engine(dir: &std::path::Path, script: &str) -> PathBuf {
            use std::io::Write;
            let engine = dir.join("faux-iterion");
            let mut writer = std::process::Command::new("/bin/sh")
                .args(["-c", r#"umask 077 && cat > "$1" && chmod 700 "$1""#, "sh"])
                .arg(&engine)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            writer.stdin.take().unwrap().write_all(format!("#!/bin/sh\n{script}").as_bytes()).unwrap();
            assert!(writer.wait().unwrap().success());
            engine
        }
    }
}
