//! iPhone : dossier partagé avec l'extension de notification, qui lit la base
//! locale pour déchiffrer les messages. L'app et l'extension appartiennent au
//! même groupe d'apps, déclaré dans `alpaga_iOS.entitlements`.

use std::ffi::{CStr, c_char};
use std::path::PathBuf;

use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

/// Le groupe d'apps de `alpaga_iOS.entitlements`.
const GROUP: &CStr = c"group.fr.gouv.social.alpaga";

/// Dossier du groupe d'apps ; `None` si l'app n'y a pas droit.
pub fn container() -> Option<PathBuf> {
    autoreleasepool(|_| {
        // SAFETY : messages de Foundation, permis depuis n'importe quel fil. Les
        // objets rendus vivent jusqu'à la fin du bloc ; chacun est vérifié.
        unsafe {
            let manager: *mut AnyObject = msg_send![class!(NSFileManager), defaultManager];
            let group: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: GROUP.as_ptr()];
            let url: *mut AnyObject = msg_send![manager, containerURLForSecurityApplicationGroupIdentifier: group];
            if url.is_null() {
                return None;
            }
            let path: *mut AnyObject = msg_send![url, path];
            if path.is_null() {
                return None;
            }
            let utf8: *const c_char = msg_send![path, UTF8String];
            if utf8.is_null() {
                return None;
            }
            CStr::from_ptr(utf8).to_str().ok().map(PathBuf::from)
        }
    })
}
