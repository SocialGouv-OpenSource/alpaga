//! Quelqu'un est-il devant ce poste ? Lu quatre fois par seconde pendant une écoute, qui se coupe
//! sur une session verrouillée ou passée à une autre personne. Dans le doute, la réponse est non.

/// La session est-elle à l'écran, et ouverte ?
#[cfg(target_os = "macos")]
pub fn attended() -> bool {
    use std::os::unix::fs::MetadataExt;
    unsafe extern "C" {
        safe fn getuid() -> u32;
    }
    ours(std::fs::metadata("/dev/console").ok().map(|console| console.uid()), getuid(), shown)
}

/// La console se lit d'abord. À l'écran de connexion, elle n'est plus à nous bien avant que macOS
/// ne dise la session partie, et avant que le fil principal, qui coupe le micro, ne se bloque
/// (#1443). À un autre, ou illisible : non, sans rien demander à macOS.
///
/// Apple ne donne pas `/dev/console` comme un moyen de le savoir. S'il cessait de dire vrai :
/// - jamais à nous, toute écoute se couperait aussitôt ouverte, et cela se verrait ;
/// - toujours à nous, resterait ce que dit macOS, plus tard.
#[cfg(any(target_os = "macos", test))]
fn ours(console: Option<u32>, us: u32, shown: impl FnOnce() -> bool) -> bool {
    console == Some(us) && shown()
}

/// Ce que macOS dit de la session : à l'écran, et pas verrouillée.
#[cfg(target_os = "macos")]
fn shown() -> bool {
    use objc2::runtime::AnyObject;
    use objc2_core_graphics::CGSessionCopyCurrentDictionary;
    use objc2_foundation::{NSDictionary, NSNumber, NSString, ns_string};

    let Some(session) = CGSessionCopyCurrentDictionary() else { return false };
    // SAFETY : un `CFDictionary` est un `NSDictionary`, et celui-ci a des chaînes pour clés. Il
    // vit autant que `session`, et rien ne le modifie.
    let session = unsafe { &*std::ptr::from_ref(&*session).cast::<NSDictionary<NSString, AnyObject>>() };
    let says = |key: &NSString| Some(session.objectForKey(key)?.downcast::<NSNumber>().ok()?.as_bool());
    // Apple ne documente pas la seconde clé (voir `open`).
    open(says(ns_string!("kCGSSessionOnConsoleKey")), says(ns_string!("CGSSessionScreenIsLocked")))
}

/// macOS n'écrit la clé du verrouillage que sur un écran verrouillé : absente, elle veut dire
/// « ouvert ». Si Apple la renommait, plus rien ne couperait ici, sans que rien ne le dise.
#[cfg(any(target_os = "macos", test))]
fn open(on_screen: Option<bool>, locked: Option<bool>) -> bool {
    on_screen == Some(true) && locked != Some(true)
}

/// La session est-elle à l'écran, et ouverte ?
#[cfg(windows)]
pub fn attended() -> bool {
    use windows::{
        Win32::System::RemoteDesktop::{
            WTS_CURRENT_SESSION, WTS_SESSIONSTATE_UNLOCK, WTSActive, WTSFreeMemory, WTSINFOEXW,
            WTSQuerySessionInformationW, WTSSessionInfoEx,
        },
        core::PWSTR,
    };

    let (mut buffer, mut size) = (PWSTR::null(), 0);
    // SAFETY : les deux adresses valent le temps de l'appel. `None` : ce poste.
    let asked = unsafe {
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &raw mut buffer, &raw mut size)
    };
    if asked.is_err() || buffer.is_null() {
        return false;
    }
    // SAFETY : Windows rend un `WTSINFOEXW`, dont la taille est vérifiée avant de le copier. La
    // mémoire est à nous, et rendue une fois.
    let info = unsafe {
        let info = (size as usize >= size_of::<WTSINFOEXW>()).then(|| buffer.0.cast::<WTSINFOEXW>().read_unaligned());
        WTSFreeMemory(buffer.0.cast());
        info
    };
    info.filter(|info| info.Level == 1).is_some_and(|info| {
        // SAFETY : au niveau 1, c'est ce champ que Windows a rempli.
        let session = unsafe { info.Data.WTSInfoExLevel1 };
        // 0 : verrouillée, 1 : ouverte, −1 : inconnue. Seul Windows 7 les inverse.
        session.SessionState == WTSActive && session.SessionFlags as u32 == WTS_SESSIONSTATE_UNLOCK
    })
}

/// Aucune vue d'onglet ici.
#[cfg(not(any(target_os = "macos", windows)))]
pub fn attended() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La console à un autre, ou illisible : non, sans interroger macOS, qui répond tard. À nous,
    /// c'est lui qui dit si l'écran est verrouillé.
    #[test]
    fn la_console_a_un_autre_suffit() {
        for console in [Some(0), Some(502), None] {
            assert!(!ours(console, 501, || panic!("macOS interrogé, console à {console:?}")));
        }
        assert!(ours(Some(501), 501, || true) && !ours(Some(501), 501, || false));
    }

    /// À l'écran et pas verrouillée ; une clé de verrouillage absente veut dire ouverte.
    #[test]
    fn une_session_ouverte_se_reconnait() {
        assert!(open(Some(true), None) && open(Some(true), Some(false)));
        for (on_screen, locked) in [(Some(true), Some(true)), (Some(false), None), (None, None), (None, Some(false))] {
            assert!(!open(on_screen, locked), "{on_screen:?} {locked:?}");
        }
    }
}
