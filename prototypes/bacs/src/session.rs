//! Ce que la session de la personne laisse voir : presse-papiers, fenêtres, registre.
//! Jamais un contenu : un marqueur reconnu, un nombre, ou un code d'erreur.

use std::{ffi::c_void, io, ptr, time::Duration};

type Said = Result<String, String>;

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(owner: isize) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(format: u32) -> isize;
    fn SetClipboardData(format: u32, memory: isize) -> isize;
    fn EnumWindows(each: extern "system" fn(isize, isize) -> i32, asked: isize) -> i32;
    fn GetWindowTextW(window: isize, text: *mut u16, room: i32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
    fn GlobalLock(memory: isize) -> *mut u16;
    fn GlobalUnlock(memory: isize) -> i32;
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

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Un autre programme peut tenir le presse-papiers un instant : une seconde d'essais.
fn open() -> Result<(), String> {
    for _ in 0..20 {
        if unsafe { OpenClipboard(0) } != 0 {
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
        EmptyClipboard();
        let memory = GlobalAlloc(2, marker.len() * 2);
        ptr::copy_nonoverlapping(marker.as_ptr(), GlobalLock(memory), marker.len());
        GlobalUnlock(memory);
        let done = SetClipboardData(UNICODE_TEXT, memory);
        CloseClipboard();
        if done == 0 { Err("pas posé".to_owned()) } else { Ok("posé".to_owned()) }
    }
}

pub fn clipboard(marker: &str) -> Said {
    open()?;
    unsafe {
        let memory = GetClipboardData(UNICODE_TEXT);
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
        CloseClipboard();
        said
    }
}

extern "system" fn count(window: isize, asked: isize) -> i32 {
    let mut text = [0; 8];
    let titled = unsafe { GetWindowTextW(window, text.as_mut_ptr(), 8) } > 0;
    let found = unsafe { &mut *(asked as *mut (u32, u32)) };
    found.0 += 1;
    found.1 += u32::from(titled);
    1
}

pub fn windows() -> Said {
    let mut found = (0_u32, 0_u32);
    if unsafe { EnumWindows(count, &raw mut found as isize) } == 0 {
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
