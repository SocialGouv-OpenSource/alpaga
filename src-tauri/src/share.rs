//! iPhone : la feuille de partage d'iOS (`UIActivityViewController`) pour la
//! copie déchiffrée d'une pièce jointe (#336). Selon le fichier, elle propose
//! « Enregistrer l'image », « Enregistrer dans Fichiers », Mail, AirDrop…
//! La copie est effacée quand la feuille se ferme, que le partage ait eu lieu
//! ou non.

use std::{ffi::CString, fs, path::PathBuf, ptr};

use anyhow::{Context, Result};
use block2::{Block, RcBlock};
use objc2::encode::{Encode, Encoding};
use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use tauri::{AppHandle, Manager};

/// `UIUserInterfaceIdiomPad` : un iPad, où la feuille s'ouvre dans une bulle.
const PAD: isize = 1;

/// Point, taille et rectangle de CoreGraphics, pour placer la bulle de l'iPad.
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code, reason = "champs lus par UIKit, de l'autre côté de l'appel")]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code, reason = "champs lus par UIKit, de l'autre côté de l'appel")]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

// SAFETY : mêmes champs, dans le même ordre, que les structures de
// CoreGraphics ; CGFloat est un double sur les iPhone et iPad 64 bits.
unsafe impl Encode for CGPoint {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
}
unsafe impl Encode for CGSize {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
}
unsafe impl Encode for CGRect {
    const ENCODING: Encoding = Encoding::Struct("CGRect", &[CGPoint::ENCODING, CGSize::ENCODING]);
}

/// Ouvre la feuille de partage pour ce fichier, par-dessus la page.
pub fn present(app: &AppHandle, path: PathBuf) -> Result<()> {
    let window = app.get_webview_window("main").context("fenêtre introuvable")?;
    let text = CString::new(path.to_string_lossy().into_owned()).context("chemin du fichier illisible")?;
    // `with_webview` passe par le fil principal, comme tout appel à UIKit.
    window
        .with_webview(move |webview| {
            let controller = webview.view_controller().cast::<AnyObject>();
            if controller.is_null() {
                let _ = fs::remove_file(&path);
                return;
            }
            // SAFETY : fil principal ; le contrôleur de vue de tao vit autant
            // que la fenêtre.
            autoreleasepool(|_| unsafe { show(controller, &text, path) });
        })
        .context("ouverture de la feuille de partage")
}

/// À appeler sur le fil principal, avec un contrôleur de vue valide.
unsafe fn show(controller: *mut AnyObject, text: &CString, path: PathBuf) {
    // SAFETY : méthodes de Foundation et d'UIKit. alloc puis init rendent un
    // objet retenu (+1), relâché à la fin (`Retained`), une fois la feuille
    // retenue par sa présentation.
    unsafe {
        let string: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()];
        let url: *mut AnyObject = msg_send![class!(NSURL), fileURLWithPath: string];
        let items: *mut AnyObject = msg_send![class!(NSArray), arrayWithObject: url];
        let sheet: *mut AnyObject = msg_send![class!(UIActivityViewController), alloc];
        let sheet: *mut AnyObject =
            msg_send![sheet, initWithActivityItems: items, applicationActivities: ptr::null_mut::<AnyObject>()];
        let Some(sheet) = Retained::from_raw(sheet) else {
            let _ = fs::remove_file(&path);
            return;
        };
        // iPad : la feuille s'ouvre dans une bulle, au milieu de la page, sans
        // flèche. Sur iPhone, rien à placer : sans source, iOS la présente d'en
        // bas. Une bulle placée au milieu y sortait de l'écran (iOS 26 et plus).
        let device: *mut AnyObject = msg_send![class!(UIDevice), currentDevice];
        let idiom: isize = msg_send![device, userInterfaceIdiom];
        let popover: *mut AnyObject = msg_send![&*sheet, popoverPresentationController];
        if idiom == PAD && !popover.is_null() {
            let view: *mut AnyObject = msg_send![controller, view];
            let bounds: CGRect = msg_send![view, bounds];
            let middle = CGRect {
                origin: CGPoint { x: bounds.size.width / 2.0, y: bounds.size.height / 2.0 },
                size: CGSize { width: 0.0, height: 0.0 },
            };
            let _: () = msg_send![popover, setSourceView: view];
            let _: () = msg_send![popover, setSourceRect: middle];
            let _: () = msg_send![popover, setPermittedArrowDirections: 0usize];
        }
        // Feuille fermée sans choix, ou fichier partagé : la copie est effacée.
        // Une action annulée ou refusée laisse la feuille ouverte (Mail fermé
        // sans envoi…), ou la ferme (« Enregistrer l'image » sans l'accès aux
        // photos) : une seconde plus tard, si la feuille n'est plus à l'écran,
        // la copie part ; sinon elle reste pour un autre choix. Référence
        // faible : la feuille garde ce bloc.
        let shown = Weak::from_retained(&sheet);
        let done = RcBlock::new(
            move |activity: *mut AnyObject, completed: Bool, _items: *mut AnyObject, _error: *mut AnyObject| {
                if activity.is_null() || completed.as_bool() {
                    let _ = fs::remove_file(&path);
                    return;
                }
                let (path, shown) = (path.clone(), shown.clone());
                let later = RcBlock::new(move |_timer: *mut AnyObject| {
                    let on_screen = shown.load().is_some_and(|sheet| {
                        // Propriété d'UIViewController, sur le fil principal (bloc
                        // `unsafe` de `show`, où cette fermeture est écrite).
                        let presenting: *mut AnyObject = msg_send![&*sheet, presentingViewController];
                        !presenting.is_null()
                    });
                    if !on_screen {
                        let _ = fs::remove_file(&path);
                    }
                });
                // Minuterie de la boucle du fil principal, qui copie le bloc.
                let _: *mut AnyObject = msg_send![class!(NSTimer), scheduledTimerWithTimeInterval: 1.0f64, repeats: Bool::NO, block: &*later];
            },
        );
        let _: () = msg_send![&*sheet, setCompletionWithItemsHandler: &*done];
        let none: Option<&Block<dyn Fn()>> = None;
        let _: () = msg_send![controller, presentViewController: &*sheet, animated: Bool::YES, completion: none];
    }
}
