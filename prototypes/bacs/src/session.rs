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
    unsafe { from("user32", name) }
}

/// # Safety
/// `F` est le type de cette fonction.
unsafe fn from<F: Copy>(library: &str, name: &str) -> Result<F, String> {
    let said = library;
    let library = unsafe { LoadLibraryW(wide(&format!("{library}.dll")).as_ptr()) };
    if library == 0 {
        return Err(format!("{said} ne se charge pas : {}", io::Error::last_os_error()));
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

/// Une touche que personne n'a.
const KEY: u8 = 0x87;

pub fn press() -> Said {
    let event: unsafe extern "system" fn(u8, u8, u32, usize) = unsafe { user32("keybd_event") }?;
    unsafe { event(KEY, 0, 0, 0) };
    std::thread::sleep(Duration::from_millis(100));
    key()
}

/// La touche appuyée par le témoin se voit-elle ?
pub fn key() -> Said {
    let state: unsafe extern "system" fn(i32) -> i16 = unsafe { user32("GetAsyncKeyState") }?;
    let state = unsafe { state(i32::from(KEY)) };
    if state < 0 { Ok("vue enfoncée".to_owned()) } else { Err(format!("pas vue ({state})")) }
}

/// Un coin de l'écran, d'une couleur que personne n'a.
const CORNER: i32 = 64;
const COLOR: u32 = 0x0012_34AB;

pub fn paint() -> Said {
    unsafe {
        let get: Get2 = user32("GetDC")?;
        let set: unsafe extern "system" fn(isize, i32, i32, u32) -> u32 = from("gdi32", "SetPixel")?;
        let screen = get(0);
        for at in 0..CORNER * CORNER {
            set(screen, at % CORNER, at / CORNER, COLOR);
        }
    }
    screen()
}

type Get2 = unsafe extern "system" fn(isize) -> isize;

/// Copie l'écran, comme une capture, et dit combien de couleurs s'y voient.
pub fn screen() -> Said {
    unsafe {
        let get: Get2 = user32("GetDC")?;
        let compatible: Get2 = from("gdi32", "CreateCompatibleDC")?;
        let bitmap: unsafe extern "system" fn(isize, i32, i32) -> isize = from("gdi32", "CreateCompatibleBitmap")?;
        let select: unsafe extern "system" fn(isize, isize) -> isize = from("gdi32", "SelectObject")?;
        type Copy = unsafe extern "system" fn(isize, i32, i32, i32, i32, isize, i32, i32, u32) -> i32;
        let copy: Copy = from("gdi32", "BitBlt")?;
        let pixel: unsafe extern "system" fn(isize, i32, i32) -> u32 = from("gdi32", "GetPixel")?;
        let screen = get(0);
        if screen == 0 {
            return Err(format!("pas d'écran : {}", io::Error::last_os_error()));
        }
        let (memory, side) = (compatible(screen), 400);
        select(memory, bitmap(screen, side, side));
        const COPY: u32 = 0x00CC_0020;
        if copy(memory, 0, 0, side, side, screen, 0, 0, COPY) == 0 {
            return Err(format!("pas de copie : {}", io::Error::last_os_error()));
        }
        let seen: std::collections::HashSet<u32> =
            (0..side * side / 16).map(|at| pixel(memory, at % (side / 4) * 4, at / (side / 4) * 4)).collect();
        let said = format!("{} couleurs, la marque : {}", seen.len(), seen.contains(&COLOR));
        if seen.len() > 1 || seen.contains(&COLOR) { Ok(said) } else { Err(format!("{said} ({seen:x?})")) }
    }
}
