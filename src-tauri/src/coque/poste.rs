//! Version d'essai : le poste où joue le parcours automatique. Ce qu'il est, sans
//! aucun nom ; qui est devant ; et les touches, qui ne partent que vers notre
//! fenêtre.
//!
//! `SendInput` écrit dans la fenêtre au premier plan, quelle qu'elle soit. Sur un
//! poste qui sert, un Ctrl+W partirait chez une autre app : [`press`] regarde donc
//! qui est devant juste avant chaque envoi.

use tauri::WebviewWindow;

/// Ce que le poste est, pour lire les mesures : une chose par ligne.
pub fn describe(window: &WebviewWindow) -> Vec<String> {
    let mut told = system();
    let home = window.current_monitor().ok().flatten().map(|monitor| *monitor.position());
    let screens = window.available_monitors().unwrap_or_default();
    told.push(format!("{} écran{}", screens.len(), if screens.len() > 1 { "s" } else { "" }));
    for (rank, screen) in screens.iter().enumerate() {
        let (size, at) = (screen.size(), screen.position());
        told.push(format!(
            "écran {} : {} × {}, échelle {:.0} %, en {}, {}{}",
            rank + 1,
            size.width,
            size.height,
            screen.scale_factor() * 100.0,
            at.x,
            at.y,
            if home == Some(*at) { ", porte la fenêtre" } else { "" }
        ));
    }
    // Donnés au moteur web par les arguments de Windows (`essai.rs`) ; sur Mac, rien de tel.
    told.push(if cfg!(windows) { "micro et caméra factices" } else { "micro et caméra du poste" }.into());
    told
}

/// Le numéro de notre fenêtre pour Windows : il passe d'un fil à l'autre.
#[cfg(windows)]
pub fn handle(window: &WebviewWindow) -> isize {
    window.hwnd().map_or(0, |hwnd| hwnd.0 as isize)
}

#[cfg(windows)]
pub use native::{Key, ahead, ask, press, system, touch};
#[cfg(not(windows))]
pub use stub::{Key, ahead, ask, handle, press, system, touch};

/// Ce qu'est devenu un geste du doigt.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Touched {
    Done,
    /// Une autre fenêtre est devant : rien n'est parti, ou le geste s'est annulé.
    Elsewhere,
    /// Ce point est caché, ou hors de l'écran : rien n'est parti.
    Hidden,
    /// Windows n'en veut pas sur ce poste.
    Refused(String),
}

#[cfg(windows)]
mod native {
    use windows::{
        Win32::{
            Foundation::{HWND, POINT, RECT},
            System::Registry::{
                HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_VALUE_TYPE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
                RegGetValueW,
            },
            UI::{
                Input::{KeyboardAndMouse::*, Pointer::*},
                WindowsAndMessaging::{
                    GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId, PT_TOUCH, SetForegroundWindow,
                    TOUCH_MASK_CONTACTAREA, TOUCH_MASK_ORIENTATION, TOUCH_MASK_PRESSURE, WindowFromPoint,
                },
            },
        },
        core::{HSTRING, PCWSTR, w},
    };

    pub type Key = VIRTUAL_KEY;

    /// Notre fenêtre est-elle au premier plan ? Elle, et dans notre processus. Une
    /// session verrouillée ou un écran d'accord de Windows : personne, donc non.
    pub fn ahead(ours: isize) -> bool {
        let mut process = 0;
        // SAFETY : deux lectures, dans une variable d'ici.
        let front = unsafe {
            let front = GetForegroundWindow();
            GetWindowThreadProcessId(front, Some(&mut process));
            front.0 as isize
        };
        front != 0 && front == ours && process == std::process::id()
    }

    /// Demande le premier plan, sans insister. Pas `set_focus` de Tauri : quand
    /// Windows refuse, il simule la touche Alt, qui part dans la fenêtre devant.
    pub fn ask(ours: isize) {
        // SAFETY : Windows vérifie lui-même le numéro, et peut refuser.
        let _ = unsafe { SetForegroundWindow(HWND(ours as *mut _)) };
    }

    /// Enfonce ces touches dans l'ordre, puis les relâche à l'envers, d'un seul envoi.
    /// Avec leur place sur le clavier, comme un vrai : sans elle, la page reçoit un
    /// `code` vide. Faux, et rien n'est parti, si une autre fenêtre est devant.
    pub fn press(ours: isize, keys: &[Key]) -> bool {
        let one = |key: &Key, flags| {
            // SAFETY : une lecture de la disposition du clavier.
            let place = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16;
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *key, wScan: place, dwFlags: flags, ..Default::default() } },
            }
        };
        let mut inputs: Vec<INPUT> = keys.iter().map(|key| one(key, KEYBD_EVENT_FLAGS(0))).collect();
        inputs.extend(keys.iter().rev().map(|key| one(key, KEYEVENTF_KEYUP)));
        // Le dernier geste avant l'envoi : rien entre les deux.
        if !ahead(ours) {
            return false;
        }
        // SAFETY : une liste bien formée, copiée par Windows.
        let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        if sent as usize != inputs.len() {
            tracing::error!("auto | touches non envoyées");
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        true
    }

    /// Un doigt se pose en `from`, glisse de `by`, et se lève ; en pixels de l'écran.
    /// Un contact va à la fenêtre qui est sous lui, même si une autre est devant : il
    /// faut donc que la nôtre soit les deux. Une fois posé, il reste à elle.
    pub fn touch(ours: isize, from: (i32, i32), by: (i32, i32)) -> super::Touched {
        use super::Touched::{Done, Elsewhere, Hidden, Refused};
        static READY: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        // SAFETY : une demande à Windows, sans donnée d'ici.
        let refused = READY.get_or_init(|| {
            unsafe { InitializeTouchInjection(1, TOUCH_FEEDBACK_NONE) }.err().map(|error| error.to_string())
        });
        if let Some(why) = refused {
            return Refused(why.clone());
        }
        let contact = |(x, y): (i32, i32), flags| {
            let mut touch = POINTER_TOUCH_INFO {
                touchMask: TOUCH_MASK_CONTACTAREA | TOUCH_MASK_ORIENTATION | TOUCH_MASK_PRESSURE,
                rcContact: RECT { left: x - 2, top: y - 2, right: x + 2, bottom: y + 2 },
                orientation: 90,
                pressure: 32000,
                ..Default::default()
            };
            touch.pointerInfo.pointerType = PT_TOUCH;
            touch.pointerInfo.ptPixelLocation = POINT { x, y };
            touch.pointerInfo.pointerFlags = flags;
            // SAFETY : un contact bien formé, copié par Windows.
            unsafe { InjectTouchInput(&[touch]) }
        };
        let under = |(x, y): (i32, i32)| {
            // SAFETY : deux lectures ; un point hors de toute fenêtre rend zéro.
            let root = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
            root.0 as isize == ours
        };
        let down = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
        // Les derniers regards avant l'envoi : rien entre eux et lui.
        if !under(from) {
            return Hidden;
        }
        if !ahead(ours) {
            return Elsewhere;
        }
        if let Err(error) = contact(from, down | POINTER_FLAG_DOWN) {
            return Refused(error.to_string());
        }
        let steps = if by == (0, 0) { 2 } else { 15 };
        let mut at = from;
        for step in 1..=steps {
            std::thread::sleep(std::time::Duration::from_millis(15));
            at = (from.0 + by.0 * step / steps, from.1 + by.1 * step / steps);
            // Une autre fenêtre est passée devant : le geste s'annule là où il est.
            if !ahead(ours) {
                let _ = contact(at, POINTER_FLAG_UP | POINTER_FLAG_CANCELED);
                return Elsewhere;
            }
            if let Err(error) = contact(at, down | POINTER_FLAG_UPDATE) {
                let _ = contact(at, POINTER_FLAG_UP | POINTER_FLAG_CANCELED);
                return Refused(error.to_string());
            }
        }
        match contact(at, POINTER_FLAG_UP) {
            Ok(()) => Done,
            Err(error) => Refused(error.to_string()),
        }
    }

    fn number(root: HKEY, path: PCWSTR, name: PCWSTR) -> Option<u32> {
        let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
        // SAFETY : une lecture dans une variable d'ici, de la taille annoncée.
        unsafe {
            RegGetValueW(root, path, name, RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut size))
        }
        .is_ok()
        .then_some(value)
    }

    fn text(root: HKEY, path: PCWSTR, name: PCWSTR) -> Option<String> {
        let mut kind = REG_VALUE_TYPE::default();
        let mut value = [0u16; 128];
        let mut size = size_of_val(&value) as u32;
        // SAFETY : une lecture dans un tableau d'ici, de la taille annoncée.
        let read = unsafe {
            RegGetValueW(
                root,
                path,
                name,
                RRF_RT_REG_SZ,
                Some(&mut kind),
                Some(value.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        let end = value.iter().position(|unit| *unit == 0).unwrap_or(value.len());
        read.is_ok().then(|| String::from_utf16_lossy(&value[..end]))
    }

    /// Windows, WebView2, le clavier et la taille du texte. Ni nom de machine, ni
    /// compte, ni appareil.
    pub fn system() -> Vec<String> {
        let version = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
        let windows = |name| text(HKEY_LOCAL_MACHINE, version, name).unwrap_or_else(|| "?".into());
        let mut layout = [0u16; 9];
        // SAFETY : une lecture dans un tableau d'ici, de la taille voulue.
        let known = unsafe { GetKeyboardLayoutNameW(&mut layout) }.is_ok();
        let code = String::from_utf16_lossy(&layout[..8]);
        let keyboard = known.then(|| {
            let path = HSTRING::from(format!("SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts\\{code}"));
            let name = text(HKEY_LOCAL_MACHINE, PCWSTR(path.as_ptr()), w!("Layout Text")).unwrap_or_default();
            format!("{code} {name}")
        });
        let scale = number(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Accessibility"), w!("TextScaleFactor"));
        vec![
            format!("WebView2 {}", wry::webview_version().unwrap_or_else(|_| "inconnue".into())),
            format!(
                "Windows {}, build {}.{}",
                windows(w!("DisplayVersion")),
                windows(w!("CurrentBuildNumber")),
                number(HKEY_LOCAL_MACHINE, version, w!("UBR")).unwrap_or_default()
            ),
            format!("clavier {}", keyboard.as_deref().map_or("inconnu", str::trim)),
            format!("texte de Windows à {} %", scale.unwrap_or(100)),
        ]
    }
}

/// Ailleurs, le parcours n'a pas de clavier : seule sa compilation y sert.
#[cfg(not(windows))]
mod stub {
    pub type Key = u16;
    pub fn handle(_window: &tauri::WebviewWindow) -> isize {
        0
    }
    pub fn ahead(_ours: isize) -> bool {
        false
    }
    pub fn ask(_ours: isize) {}
    pub fn press(_ours: isize, _keys: &[Key]) -> bool {
        false
    }
    pub fn touch(_ours: isize, _from: (i32, i32), _by: (i32, i32)) -> super::Touched {
        super::Touched::Refused("pas sous Windows".into())
    }
    pub fn system() -> Vec<String> {
        Vec::new()
    }
}

/// Ce processus fait-il tourner une page web ? Dernière garde avant de l'arrêter.
pub fn is_engine(id: u32) -> bool {
    if cfg!(windows) {
        // WebView2 vient de le dire lui-même, avec le numéro (`COREWEBVIEW2_PROCESS_KIND_RENDERER`).
        return true;
    }
    let told = std::process::Command::new("/bin/ps").args(["-o", "comm=", "-p", &id.to_string()]).output();
    told.is_ok_and(|told| String::from_utf8_lossy(&told.stdout).trim_end().ends_with("/com.apple.WebKit.WebContent"))
}

/// Ce processus tourne-t-il encore ? Dans le doute, oui.
pub fn alive(id: u32) -> bool {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = std::process::Command::new("tasklist");
        command.args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {id}")]).creation_flags(CREATE_NO_WINDOW);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = std::process::Command::new("/bin/ps");
        command.args(["-o", "pid=", "-p", &id.to_string()]);
        command
    };
    // Trouvé, son numéro est dans la réponse ; sinon, une phrase dans la langue du poste, ou rien.
    command.output().map_or(true, |told| String::from_utf8_lossy(&told.stdout).contains(&id.to_string()))
}

/// Arrête ce processus, par son numéro et lui seul, sans rien lui demander. Sinon, ce que le
/// système en dit.
pub fn stop(id: u32) -> Result<(), String> {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        /// Sans fenêtre de console : elle prendrait le premier plan.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = std::process::Command::new("taskkill");
        command.args(["/F", "/PID", &id.to_string()]).creation_flags(CREATE_NO_WINDOW);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = std::process::Command::new("/bin/kill");
        command.args(["-9", &id.to_string()]);
        command
    };
    match command.output() {
        Ok(done) if done.status.success() => Ok(()),
        Ok(done) => Err(String::from_utf8_lossy(&done.stderr).trim().to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

/// Les touches du parcours, par leur code virtuel.
pub mod touche {
    use super::Key;

    #[cfg(windows)]
    const fn key(code: u16) -> Key {
        windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(code)
    }
    #[cfg(not(windows))]
    const fn key(code: u16) -> Key {
        code
    }

    pub const CTRL: Key = key(0x11);
    pub const SHIFT: Key = key(0x10);
    pub const TAB: Key = key(0x09);
    pub const ONE: Key = key(0x31);
    pub const TWO: Key = key(0x32);
    pub const P: Key = key(0x50);
    pub const R: Key = key(0x52);
    pub const W: Key = key(0x57);
    pub const F5: Key = key(0x74);
    pub const F12: Key = key(0x7b);
}
