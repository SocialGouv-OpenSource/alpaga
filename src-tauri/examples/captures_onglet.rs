//! Ce qu'une page d'onglet a encore pour demander l'écran, le micro, la caméra et la dictée, ou
//! ouvrir une connexion WebRTC, sur Mac, dans une vraie vue de `wry`, avec les réglages que la coque y pose
//! (`src/coque/vue/webkit.rs`). Et ce que garde une vue à côté, comme celle du chat : tout.
//!
//!     cargo run --manifest-path src-tauri/Cargo.toml --example captures_onglet
//!
//! Un programme à part, parce que WebKit demande le fil principal, qu'un essai de Rust n'a pas.
//! Sa fenêtre n'est jamais montrée. **Rien n'est jamais demandé** : la page regarde seulement si
//! les fonctions existent, chez elle et dans des cadres neufs atteints par leur rang.

#[cfg(target_os = "macos")]
#[path = "../src/coque/vue/webkit.rs"]
mod webkit;

#[cfg(target_os = "macos")]
fn main() {
    mac::main();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("Seulement sur Mac.");
}

#[cfg(target_os = "macos")]
mod mac {
    use std::{
        cell::RefCell,
        ptr::NonNull,
        rc::Rc,
        time::{Duration, Instant},
    };

    use objc2::{class, msg_send, rc::Retained, runtime::NSObject};
    use objc2_foundation::{NSDate, NSRunLoop};
    use wry::{
        WebView, WebViewBuilder,
        http::Response,
        raw_window_handle::{AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle},
    };

    use super::webkit;

    /// Par endroit : `e` l'écran, `m` le micro et la caméra, `d` la dictée, `r` WebRTC, `-` rien.
    const LOOK: &str = r#"(function () {
      function vu(f) {
        var m = f.navigator.mediaDevices, anciens = f.navigator.getUserMedia || f.navigator.webkitGetUserMedia;
        return ((m && m.getDisplayMedia ? "e" : "") + ((m && m.getUserMedia) || anciens ? "m" : "")
          + (f.SpeechRecognition || f.webkitSpeechRecognition ? "d" : "")
          + (f.RTCPeerConnection || f.webkitRTCPeerConnection ? "r" : "")) || "-";
      }
      var rendu = [vu(window)];
      [{}, { srcdoc: "<p>a" }, { src: "https://exemple.invalid/" }].forEach(function (quoi) {
        var rang = window.length;
        var cadre = document.body.appendChild(Object.assign(document.createElement("iframe"), quoi));
        rendu.push(vu(window[rang]));
        cadre.remove();
      });
      return rendu.join(" ");
    })()"#;

    /// Une fenêtre jamais montrée, et la vue où poser celle de `wry`.
    struct Place {
        view: Retained<NSObject>,
        _window: Retained<NSObject>,
    }

    impl Place {
        fn new() -> Self {
            // SAFETY : sur le fil principal ; une fenêtre neuve a toujours une vue de contenu, et
            // `releasedWhenClosed` coupé, elle n'est rendue que par nous.
            unsafe {
                let window: Retained<NSObject> = msg_send![class!(NSWindow), new];
                let _: () = msg_send![&*window, setReleasedWhenClosed: false];
                Self { view: msg_send![&*window, contentView], _window: window }
            }
        }
    }

    impl HasWindowHandle for Place {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let view = NonNull::from(&*self.view).cast();
            // SAFETY : la vue vit autant que `self`.
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(AppKitWindowHandle::new(view))) })
        }
    }

    fn wait(what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < end, "{what} : rien en 20 s");
            NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.02));
        }
    }

    struct Page {
        view: WebView,
        loaded: Rc<RefCell<bool>>,
        _place: Place,
    }

    /// Une vue qui n'a encore rien chargé.
    fn open() -> Page {
        let place = Place::new();
        let loaded = Rc::new(RefCell::new(false));
        let tell = loaded.clone();
        let view = WebViewBuilder::new()
            .with_incognito(true)
            .with_custom_protocol("alpaga-essai".into(), |_, _| {
                Response::builder()
                    .header("content-type", "text/html; charset=utf-8")
                    .header("content-security-policy", "default-src 'none'; frame-src 'none'")
                    .body(b"<!doctype html><title>x</title><body>".to_vec().into())
                    .unwrap()
            })
            .with_on_page_load_handler(move |event, _| {
                *tell.borrow_mut() |= matches!(event, wry::PageLoadEvent::Finished);
            })
            .build_as_child(&place)
            .expect("vue");
        Page { view, loaded, _place: place }
    }

    /// Charge la page, ou la recharge, et rend ce qu'elle trouve.
    fn look(Page { view, loaded, .. }: &Page) -> String {
        *loaded.borrow_mut() = false;
        view.load_url("alpaga-essai://localhost/index.html").expect("page");
        wait("page", || *loaded.borrow());
        let answer = std::sync::Arc::new(std::sync::Mutex::new(None));
        let given = answer.clone();
        view.evaluate_script_with_callback(LOOK, move |text| *given.lock().unwrap() = Some(text)).expect("script");
        wait("réponse", || answer.lock().unwrap().is_some());
        let text = answer.lock().unwrap().take().unwrap();
        text.trim_matches('"').to_owned()
    }

    pub fn main() {
        let tab = |devices, network| {
            let page = open();
            webkit::close_doors(&page.view, devices, network).expect("réglages");
            look(&page)
        };
        let witness = open();
        let mut wrong = 0;
        // La page, puis un cadre vide, un cadre avec contenu, un cadre dont l'adresse est bloquée.
        for (what, found, expected) in [
            ("témoin, sans les réglages", look(&witness), "emdr emdr emdr emdr"),
            ("page avec micro ou caméra, sans réseau", tab(true, false), "m m m m"),
            ("page sans micro ni caméra ni réseau", tab(false, false), "- - - -"),
            ("page sans micro ni caméra, avec un réseau", tab(false, true), "r r r r"),
            // Le chat garde son micro : fermer un onglet ne touche à aucune autre vue.
            ("témoin déjà ouvert, rechargé après elles", look(&witness), "emdr emdr emdr emdr"),
            ("témoin neuf, ouvert après elles", look(&open()), "emdr emdr emdr emdr"),
        ] {
            let good = found == expected;
            wrong += usize::from(!good);
            println!("{} : {what} : {found}", if good { "OK" } else { "ÉCHEC" });
        }
        std::process::exit(i32::from(wrong > 0));
    }
}
