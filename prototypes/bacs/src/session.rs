//! Ce que la session de la personne laisse voir : presse-papiers, fenêtres, registre.
//! Jamais un contenu : un marqueur reconnu, un nombre, ou un code d'erreur.

use std::{ffi::c_void, io, ptr, time::Duration};

type Said = Result<String, String>;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
    fn GlobalLock(memory: isize) -> *mut u16;
    fn GlobalUnlock(memory: isize) -> i32;
    fn LoadLibraryW(name: *const u16) -> isize;
    fn GetProcAddress(library: isize, name: *const u8) -> *const c_void;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        root: isize,
        key: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
}

const UNICODE_TEXT: u32 = 13;

/// Une fonction de `user32`, chargée ici seulement : sans appel graphique permis, elle ne se
/// charge pas, et ce programme ne partirait pas.
///
/// # Safety
/// `F` est le type de cette fonction.
unsafe fn user32<F: Copy>(name: &str) -> Result<F, String> {
    let library = unsafe { LoadLibraryW(wide("user32.dll").as_ptr()) };
    if library == 0 {
        return Err(format!("user32 ne se charge pas : {}", io::Error::last_os_error()));
    }
    let found = unsafe { GetProcAddress(library, format!("{name}\0").as_ptr()) };
    if found.is_null() { Err(format!("{name} absente")) } else { Ok(unsafe { std::mem::transmute_copy(&found) }) }
}

type Open = unsafe extern "system" fn(isize) -> i32;
type Plain = unsafe extern "system" fn() -> i32;
type Get = unsafe extern "system" fn(u32) -> isize;
type Set = unsafe extern "system" fn(u32, isize) -> isize;
type Each = extern "system" fn(isize, isize) -> i32;
type Enumerate = unsafe extern "system" fn(Each, isize) -> i32;
type Title = unsafe extern "system" fn(isize, *mut u16, i32) -> i32;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Un autre programme peut tenir le presse-papiers un instant : une seconde d'essais.
fn open() -> Result<(), String> {
    let open: Open = unsafe { user32("OpenClipboard") }?;
    for _ in 0..20 {
        if unsafe { open(0) } != 0 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(format!("pas ouvert : {}", io::Error::last_os_error()))
}

pub fn put(marker: &str) -> Said {
    let marker = wide(marker);
    open()?;
    unsafe {
        let (empty, set, close): (Plain, Set, Plain) =
            (user32("EmptyClipboard")?, user32("SetClipboardData")?, user32("CloseClipboard")?);
        empty();
        let memory = GlobalAlloc(2, marker.len() * 2);
        ptr::copy_nonoverlapping(marker.as_ptr(), GlobalLock(memory), marker.len());
        GlobalUnlock(memory);
        let done = set(UNICODE_TEXT, memory);
        close();
        if done == 0 { Err("pas posé".to_owned()) } else { Ok("posé".to_owned()) }
    }
}

pub fn clipboard(marker: &str) -> Said {
    open()?;
    unsafe {
        let (get, close): (Get, Plain) = (user32("GetClipboardData")?, user32("CloseClipboard")?);
        let memory = get(UNICODE_TEXT);
        let refused = io::Error::last_os_error();
        let said = if memory == 0 {
            Err(format!("ouvert, rien de lu : {refused}"))
        } else {
            let (text, mut length) = (GlobalLock(memory), 0);
            while length < 4096 && *text.add(length) != 0 {
                length += 1;
            }
            let same = std::slice::from_raw_parts(text, length) == &wide(marker)[..marker.len()];
            GlobalUnlock(memory);
            Ok(if same { "marqueur LU".to_owned() } else { format!("{length} caractères lus") })
        };
        close();
        said
    }
}

extern "system" fn count(window: isize, asked: isize) -> i32 {
    let mut text = [0; 8];
    let titled =
        unsafe { user32::<Title>("GetWindowTextW").is_ok_and(|title| title(window, text.as_mut_ptr(), 8) > 0) };
    let found = unsafe { &mut *(asked as *mut (u32, u32)) };
    found.0 += 1;
    found.1 += u32::from(titled);
    1
}

pub fn windows() -> Said {
    let mut found = (0_u32, 0_u32);
    let each: Enumerate = unsafe { user32("EnumWindows") }?;
    if unsafe { each(count, &raw mut found as isize) } == 0 {
        return Err(io::Error::last_os_error().to_string());
    }
    Ok(format!("{} fenêtres, {} titres", found.0, found.1))
}

/// `HKCU\clé\valeur` ou `HKLM\clé\valeur`.
pub fn registry(what: &str) -> Said {
    let (root, rest) = what.split_once('\\').expect("racine");
    let (key, name) = rest.rsplit_once('\\').expect("valeur");
    let root: u32 = if root == "HKCU" { 0x8000_0001 } else { 0x8000_0002 };
    let mut size = 0;
    let any = 0xFFFF;
    let code = unsafe {
        let (key, name) = (wide(key), wide(name));
        RegGetValueW(
            root as i32 as isize,
            key.as_ptr(),
            name.as_ptr(),
            any,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut size,
        )
    };
    if code == 0 { Ok(format!("LU, {size} octets")) } else { Err(io::Error::from_raw_os_error(code).to_string()) }
}
