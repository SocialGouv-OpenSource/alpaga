//! iPhone : les bases locales restent hors des sauvegardes (iCloud et
//! ordinateur). Restaurées sur un autre appareil, elles n'y serviraient à rien,
//! puisque la session du trousseau est réservée à cet iPhone (`storage.rs`).
//! Elles emporteraient pourtant l'historique déchiffré et les clés de
//! chiffrement de la session.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use anyhow::{Result, ensure};
use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    static NSURLIsExcludedFromBackupKey: *const AnyObject;
}

/// Exclut le dossier des sauvegardes, avec tout ce qu'il contient et
/// contiendra.
pub fn exclude(dir: &Path) -> Result<()> {
    let path = CString::new(dir.as_os_str().as_bytes())?;
    let excluded = autoreleasepool(|_| {
        // SAFETY : messages de Foundation, permis depuis n'importe quel fil. Les
        // objets rendus vivent jusqu'à la fin du bloc ; chacun est vérifié.
        unsafe {
            let path: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: path.as_ptr()];
            if path.is_null() {
                return false;
            }
            let url: *mut AnyObject = msg_send![class!(NSURL), fileURLWithPath: path, isDirectory: Bool::YES];
            if url.is_null() {
                return false;
            }
            let yes: *mut AnyObject = msg_send![class!(NSNumber), numberWithBool: Bool::YES];
            let no_error: *mut *mut AnyObject = std::ptr::null_mut();
            let done: Bool =
                msg_send![url, setResourceValue: yes, forKey: NSURLIsExcludedFromBackupKey, error: no_error];
            done.as_bool()
        }
    });
    ensure!(excluded, "dossier toujours inclus dans les sauvegardes");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    /// Sur Mac, la même clé pose la marque d'exclusion que lit Time Machine.
    #[test]
    fn folder_leaves_backups() {
        let dir = std::env::temp_dir().join(format!("alpaga-sauvegarde-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        super::exclude(&dir).unwrap();
        let mark = Command::new("/usr/bin/xattr")
            .args(["-p", "com.apple.metadata:com_apple_backup_excludeItem"])
            .arg(&dir)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(mark.status.success(), "dossier sans marque d'exclusion");
        assert!(String::from_utf8_lossy(&mark.stdout).contains("com.apple.backupd"));
    }
}
