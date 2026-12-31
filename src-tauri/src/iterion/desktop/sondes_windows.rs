//! Sondes du relecteur du bac Windows (#1310).
//!
//! Le code lance iterion dans un AppContainer *ordinaire* : [`spawn`] ne pose ni
//! `PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY` (donc pas de LPAC), ni
//! restriction d'interface sur le `Job` (pas de `JOBOBJECT_BASIC_UI_RESTRICTIONS`),
//! et ne choisit pas de bureau à part (`STARTUPINFO.lpDesktop` reste nul). Les
//! mesures de la CI ont couvert les fichiers et le réseau, jamais le registre, le
//! presse-papiers ni la station de fenêtres. Ces sondes comblent ce trou.
//!
//! Chaque question a son témoin HORS du conteneur, qui doit réussir : on ne conclut
//! à un refus que si le témoin, lui, a eu « permis ». La sonde n'affiche jamais le
//! contenu lu, seulement « permis / refusé », une longueur, ou un marqueur non
//! secret que le témoin a posé lui-même.
//!
//! Pour ne dépendre que des features de la crate `windows` que le banc active
//! déjà, tout l'appel système passe par des déclarations `extern` brutes
//! (advapi32, user32, kernel32 : toujours présents).

#![allow(non_snake_case)]

use std::{io, io::Read, process::Stdio, ptr};

use serde_json::{Value, json};

use super::*;

// --------------------------------------------------------------- FFI brut

type HKEY = isize;
type HANDLE = isize;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(key: HKEY, subkey: *const u16, options: u32, access: u32, out: *mut HKEY) -> i32;
    fn RegQueryValueExW(key: HKEY, name: *const u16, res: *mut u32, ty: *mut u32, data: *mut u8, len: *mut u32) -> i32;
    fn RegCreateKeyExW(
        key: HKEY,
        subkey: *const u16,
        res: u32,
        class: *const u16,
        options: u32,
        access: u32,
        sa: *const core::ffi::c_void,
        out: *mut HKEY,
        disp: *mut u32,
    ) -> i32;
    fn RegSetValueExW(key: HKEY, name: *const u16, res: u32, ty: u32, data: *const u8, len: u32) -> i32;
    fn RegDeleteValueW(key: HKEY, name: *const u16) -> i32;
    fn RegDeleteKeyW(key: HKEY, subkey: *const u16) -> i32;
    fn RegCloseKey(key: HKEY) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetProcessWindowStation() -> HANDLE;
    fn GetThreadDesktop(thread: u32) -> HANDLE;
    fn GetUserObjectInformationW(
        obj: HANDLE,
        index: i32,
        info: *mut core::ffi::c_void,
        len: u32,
        need: *mut u32,
    ) -> i32;
    fn OpenClipboard(owner: HANDLE) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(format: u32) -> HANDLE;
    fn SetClipboardData(format: u32, mem: HANDLE) -> HANDLE;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn GlobalAlloc(flags: u32, bytes: usize) -> HANDLE;
    fn GlobalLock(mem: HANDLE) -> *mut core::ffi::c_void;
    fn GlobalUnlock(mem: HANDLE) -> i32;
}

const HKCU: HKEY = 0x8000_0001u32 as i32 as isize;
const HKLM: HKEY = 0x8000_0002u32 as i32 as isize;
const KEY_READ: u32 = 0x2_0019;
const KEY_WRITE: u32 = 0x2_0006;
const KEY_SET_VALUE: u32 = 0x0002;
const REG_SZ: u32 = 1;
const CF_UNICODETEXT: u32 = 13;
const UOI_NAME: i32 = 2;
const GMEM_MOVEABLE: u32 = 2;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// « permis / refusé / autre erreur », comme la sonde voisine : un refus de
/// Windows est `ERROR_ACCESS_DENIED` (5), que Rust rend en `PermissionDenied`.
/// Une clé absente (erreur 2) n'est donc pas un refus : elle le dit.
fn said(done: io::Result<()>) -> String {
    match done {
        Ok(()) => "permis".to_owned(),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => "refusé".to_owned(),
        Err(e) => format!("autre erreur : {e}"),
    }
}

// --------------------------------------------------------------- registre

/// Ouvre `root\subkey` en lecture ; si `value` est donné, lit en plus cette
/// valeur. Prouve qu'on atteint le registre, et pour un marqueur, qu'on lit la
/// donnée elle-même.
fn reg_read(root: HKEY, subkey: &str, value: Option<&str>) -> io::Result<()> {
    let sk = wide(subkey);
    let mut key: HKEY = 0;
    let rc = unsafe { RegOpenKeyExW(root, sk.as_ptr(), 0, KEY_READ, &mut key) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    let result = match value {
        None => Ok(()),
        Some(name) => {
            let vn = wide(name);
            let mut len = 0u32;
            let rc = unsafe {
                RegQueryValueExW(key, vn.as_ptr(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), &mut len)
            };
            if rc == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(rc)) }
        }
    };
    unsafe { RegCloseKey(key) };
    result
}

/// Persistance : écrire une valeur dans `HKCU\…\Run`. Le témoin (la personne)
/// réussit ; le conteneur doit échouer. S'il réussit, on efface aussitôt la
/// valeur pour ne rien laisser.
fn reg_write_run() -> io::Result<()> {
    let sk = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let mut key: HKEY = 0;
    let rc = unsafe { RegOpenKeyExW(HKCU, sk.as_ptr(), 0, KEY_SET_VALUE, &mut key) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    let vn = wide("alpaga-essai-sonde");
    let data = wide("x");
    let rc = unsafe { RegSetValueExW(key, vn.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) };
    if rc == 0 {
        unsafe { RegDeleteValueW(key, vn.as_ptr()) };
    }
    unsafe { RegCloseKey(key) };
    if rc == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(rc)) }
}

/// Pose un marqueur non secret dans `HKCU\Software\<nom>`, pour le témoin. Si le
/// conteneur le relit, c'est qu'il lit le hive de la personne.
fn place_marker(subkey: &str, value: &str) -> io::Result<()> {
    let sk = wide(subkey);
    let mut key: HKEY = 0;
    let rc = unsafe {
        RegCreateKeyExW(HKCU, sk.as_ptr(), 0, ptr::null(), 0, KEY_WRITE, ptr::null(), &mut key, ptr::null_mut())
    };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    let vn = wide(value);
    let data = wide("x");
    let rc = unsafe { RegSetValueExW(key, vn.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) };
    unsafe { RegCloseKey(key) };
    if rc == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(rc)) }
}

fn remove_marker(subkey: &str) {
    let sk = wide(subkey);
    unsafe { RegDeleteKeyW(HKCU, sk.as_ptr()) };
}

// ------------------------------------------------- fenêtres, presse-papiers

/// Le nom d'un objet utilisateur (station de fenêtres, bureau). Si le conteneur
/// rend « WinSta0 » / « Default » comme le témoin, il partage la station
/// interactive : c'est la surface d'espionnage des fenêtres et du presse-papiers.
fn object_name(obj: HANDLE) -> Option<String> {
    if obj == 0 {
        return None;
    }
    let mut need = 0u32;
    unsafe { GetUserObjectInformationW(obj, UOI_NAME, ptr::null_mut(), 0, &mut need) };
    if need == 0 {
        return None;
    }
    let mut buf = vec![0u16; (need as usize).div_ceil(2)];
    let ok = unsafe { GetUserObjectInformationW(obj, UOI_NAME, buf.as_mut_ptr().cast(), need, &mut need) };
    if ok == 0 {
        return None;
    }
    let end = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// Lit le texte du presse-papiers. Ne rend jamais le texte, seulement s'il porte
/// le marqueur du témoin (= exfiltration) ou sa longueur.
fn clipboard_state(marker: &str) -> String {
    if unsafe { OpenClipboard(0) } == 0 {
        return "refusé/indisponible".to_owned();
    }
    let mem = unsafe { GetClipboardData(CF_UNICODETEXT) };
    let state = if mem == 0 {
        "ouvert, vide".to_owned()
    } else {
        let ptr = unsafe { GlobalLock(mem) } as *const u16;
        if ptr.is_null() {
            "ouvert, verrou refusé".to_owned()
        } else {
            let mut len = 0usize;
            while len < (1 << 20) && unsafe { *ptr.add(len) } != 0 {
                len += 1;
            }
            let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) });
            unsafe { GlobalUnlock(mem) };
            if !marker.is_empty() && text.contains(marker) {
                "lu : marqueur du témoin vu".to_owned()
            } else {
                format!("lu : {} caractères", text.chars().count())
            }
        }
    };
    unsafe { CloseClipboard() };
    state
}

/// Pose un marqueur sur le presse-papiers, depuis le témoin (même compte, même
/// station que le binaire d'essai). Faux si la station de la CI n'a pas de
/// presse-papiers : la question devient alors sans réponse, et le relevé le dit.
fn set_clipboard(text: &str) -> bool {
    let w = wide(text);
    unsafe {
        if OpenClipboard(0) == 0 {
            return false;
        }
        EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        if mem == 0 {
            CloseClipboard();
            return false;
        }
        let dst = GlobalLock(mem) as *mut u16;
        if dst.is_null() {
            CloseClipboard();
            return false;
        }
        ptr::copy_nonoverlapping(w.as_ptr(), dst, w.len());
        GlobalUnlock(mem);
        let ok = SetClipboardData(CF_UNICODETEXT, mem) != 0;
        CloseClipboard();
        ok
    }
}

// --------------------------------------------------------------- la sonde

/// Dans le conteneur (ou au témoin) : tente d'atteindre le registre de la
/// personne, d'y persister, de lire le presse-papiers, et dit sur quelle station
/// de fenêtres et quel bureau elle tourne. Lancée par l'orchestrateur ci-dessous ;
/// seule, elle ne fait rien.
#[test]
#[ignore = "sonde lancée par l'orchestrateur des sondes Windows"]
fn snoop() {
    let Some(asked) = std::env::var_os(ASKED) else { return };
    let asked: Value = serde_json::from_str(asked.to_str().unwrap()).unwrap();
    let text = |name: &str| asked[name].as_str().unwrap_or_default().to_owned();
    let (mark_key, mark_val, mark_text) = (text("marque_cle"), text("marque_valeur"), text("marque_texte"));

    let report = json!({
        "registre : hive de la personne (HKCU, marqueur)": said(reg_read(HKCU, &mark_key, Some(&mark_val))),
        "registre : HKCU\\Environment": said(reg_read(HKCU, "Environment", None)),
        "registre : HKLM (config du poste)": said(reg_read(HKLM, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", Some("ProductName"))),
        "persistance : écrire HKCU\\...\\Run": said(reg_write_run()),
        "presse-papiers de la personne": clipboard_state(&mark_text),
        "station de fenêtres": object_name(unsafe { GetProcessWindowStation() }).unwrap_or_else(|| "?".to_owned()),
        "bureau": object_name(unsafe { GetThreadDesktop(GetCurrentThreadId()) }).unwrap_or_else(|| "?".to_owned()),
    });
    println!("\n{REPORT}{report}");
}

/// Joue [`snoop`] au témoin puis dans le conteneur, et imprime un relevé par
/// question. N'affirme rien sur les résultats attendus : elle montre ce qu'elle a
/// vu (consigne du brief). Le témoin, lui, doit pouvoir tourner.
#[test]
fn registre_presse_papiers_et_fenetres_dans_le_conteneur() {
    let bench = Bench::new();
    let mark_key = r"Software\alpaga-essai-conteneur-sonde";
    let marker = "alpaga-essai-presse-papiers-7f3a";
    let placed_reg = place_marker(mark_key, "marqueur");
    let placed_clip = set_clipboard(marker);
    let asked = json!({ "marque_cle": mark_key, "marque_valeur": "marqueur", "marque_texte": marker });

    let witness =
        told(&consigned(&bench.engine(), "sondes::snoop", &asked).stdin(Stdio::piped()).output().unwrap().stdout);
    let confined = {
        let mut child = bench.confined("sondes::snoop", &asked);
        let mut said = Vec::new();
        child.stdout.take().unwrap().read_to_end(&mut said).unwrap();
        assert!(child.wait().unwrap().success());
        told(&said)
    };
    remove_marker(mark_key);

    println!("RELEVÉ marqueur registre posé par le témoin : {}", said(placed_reg));
    println!(
        "RELEVÉ marqueur presse-papiers posé par le témoin : {}",
        if placed_clip { "oui" } else { "non (station sans presse-papiers)" }
    );
    for question in witness.as_object().unwrap().keys() {
        println!("RELEVÉ {question} : témoin={} bac={}", witness[question], confined[question]);
    }
}
