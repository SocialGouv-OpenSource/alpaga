//! Version d'essai : la voix de la sonde, les erreurs de l'interface, et le mode
//! automatique que la machine de GitHub joue avant que quiconque n'essaie.
//!
//! Lancée avec `ESSAI_ONGLETS_AUTO`, l'app fait seule le parcours d'une personne
//! (démo, case, onglet, plein écran, touches, fermeture), en regarde l'effet,
//! l'écrit au journal (« auto | OK … » ou « auto | ÉCHEC … »), puis se ferme avec
//! le code 0, ou 1 au premier échec.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager, WebviewWindow};

use super::{SHELL, vue};

const VARIABLE: &str = "ESSAI_ONGLETS_AUTO";
const KEY: &str = "parc";
const DOWNLOAD: &str = "sonde-onglets.txt";

/// La dernière réponse de la page de l'onglet à une question d'ici.
static ANSWER: Mutex<Option<String>> = Mutex::new(None);
/// Les bilans de la sonde, et le dernier.
static TOTALS: AtomicU32 = AtomicU32::new(0);
static CLEAN: AtomicBool = AtomicBool::new(false);
/// Un téléchargement de la page a abouti.
static DOWNLOADED: AtomicBool = AtomicBool::new(false);

/// L'app joue-t-elle le parcours automatique ?
#[cfg_attr(not(windows), allow(dead_code))]
pub fn running() -> bool {
    std::env::var_os(VARIABLE).is_some()
}

/// Ce que dit la sonde : une ligne au journal, ou la réponse à une question.
pub fn probed(app: &AppHandle, key: &'static str, line: &str) {
    if let Some(answer) = line.strip_prefix("=") {
        *ANSWER.lock().unwrap() = Some(answer.to_owned());
        return;
    }
    if line == "?téléchargement" {
        let file = app.path().download_dir().ok().map(|dir| dir.join(DOWNLOAD));
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            let there = file.is_some_and(|file| file.exists());
            write(key, if there { "téléchargement : ACCEPTÉ" } else { "téléchargement : refusé" });
            if there {
                DOWNLOADED.store(true, Ordering::Relaxed);
            }
        });
        return;
    }
    write(key, line);
    if line.starts_with("bilan") {
        CLEAN.store(line.ends_with(", 0 à voir"), Ordering::Relaxed);
        TOTALS.fetch_add(1, Ordering::Relaxed);
    }
}

fn write(key: &str, line: &str) {
    let line: String = line.chars().filter(|c| !c.is_control()).take(400).collect();
    tracing::info!("coque : sonde de l'onglet «\u{a0}{key}\u{a0}» | {line}");
}

pub fn start(app: &AppHandle) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        tracing::error!("panique : {panic}");
        before(panic);
    }));
    let handle = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let taken = page(
                &handle,
                "(() => { const e = window.__essaiErreurs || []; window.__essaiErreurs = []; return e; })()",
            );
            for line in serde_json::from_str::<Vec<String>>(&taken).unwrap_or_default() {
                tracing::warn!("interface | {line}");
            }
        }
    });
    if std::env::var_os(VARIABLE).is_some() {
        let app = app.clone();
        std::thread::spawn(move || {
            let failed = Course { app: app.clone(), done: 0, failed: 0 }.run();
            app.exit(i32::from(failed > 0));
            std::thread::sleep(Duration::from_secs(15));
            tracing::error!("auto | l'app ne s'est pas fermée seule");
            std::process::exit(3);
        });
    }
}

/// Exécute un script dans la page du chat, et rend sa valeur en JSON.
fn page(app: &AppHandle, script: &str) -> String {
    let Some(window) = app.get_webview_window("main") else { return String::new() };
    let (send, receive) = mpsc::channel();
    let asked = window.eval_with_callback(script, move |value| drop(send.send(value)));
    if asked.is_err() {
        return String::new();
    }
    receive.recv_timeout(Duration::from_secs(5)).unwrap_or_default()
}

/// La même chose dans la page de l'onglet, qui répond par le canal de la sonde.
fn tab(app: &AppHandle, script: &str) -> String {
    *ANSWER.lock().unwrap() = None;
    let script = format!(
        "window.ipc.postMessage(JSON.stringify({{ genre: 'sonde', rang: 0, contenu: '=' + JSON.stringify({script}) }}))"
    );
    let _ = app.run_on_main_thread(move || vue::eval(KEY, &script));
    let mut answer = String::new();
    until(5, || {
        answer = ANSWER.lock().unwrap().take().unwrap_or_default();
        !answer.is_empty()
    });
    answer
}

fn until(seconds: u64, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn pause(milliseconds: u64) {
    std::thread::sleep(Duration::from_millis(milliseconds));
}

fn front() -> bool {
    SHELL.front_view() == Some(KEY)
}

/// La place exacte de la fenêtre : position, taille, agrandie ou non.
fn place(window: &WebviewWindow) -> Option<(i32, i32, u32, u32, bool)> {
    let (at, size) = (window.outer_position().ok()?, window.outer_size().ok()?);
    Some((at.x, at.y, size.width, size.height, window.is_maximized().ok()?))
}

struct Course {
    app: AppHandle,
    done: u32,
    failed: u32,
}

/// La case du PARC dans les réglages, et le bouton qui l'ouvre.
const BOX: &str = "[...document.querySelectorAll('label.choice')].find((l) => l.textContent.includes('Le PARC'))?.querySelector('input')";
const OPEN: &str = "[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Ouvrir Le PARC')";
const DEMO: &str = "[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Mode démo')";
const TAB_FOCUS: &str = "document.hasFocus()";

impl Course {
    fn note(&mut self, what: &str, good: bool) -> bool {
        self.done += 1;
        if good {
            tracing::info!("auto | OK | {what}");
        } else {
            self.failed += 1;
            tracing::error!("auto | ÉCHEC | {what}");
        }
        good
    }

    /// Le script de la machine de GitHub lit cette ligne et photographie l'écran.
    fn picture(&self, name: &str) {
        pause(700);
        tracing::info!("auto | capture | {name}");
        pause(2500);
    }

    fn page_is(&self, seconds: u64, script: &str) -> bool {
        until(seconds, || page(&self.app, script) == "true")
    }

    fn tab_is(&self, seconds: u64, script: &str) -> bool {
        until(seconds, || tab(&self.app, script) == "true")
    }

    fn click(&self, seconds: u64, element: &str) -> bool {
        self.page_is(
            seconds,
            &format!("(() => {{ const e = {element}; if (!e) return false; e.click(); return true; }})()"),
        )
    }

    fn settings(&self) -> bool {
        let ask = "(document.body.dispatchEvent(new KeyboardEvent('keydown', { key: ',', ctrlKey: true, bubbles: true })), true)";
        page(&self.app, ask);
        self.page_is(10, &format!("!!({BOX})"))
    }

    /// Ouvre l'onglet par le bouton des réglages, comme une personne.
    fn open_tab(&mut self, what: &str) -> bool {
        let clicked = self.settings() && self.click(10, OPEN);
        let there = clicked && until(40, front) && self.tab_is(15, "document.readyState === 'complete'");
        self.note(what, there)
    }

    fn run(mut self) -> u32 {
        tracing::info!("auto | début");
        self.course();
        tracing::info!("auto | bilan | {} vérifications, {} en échec", self.done, self.failed);
        pause(1500);
        self.failed
    }

    fn course(&mut self) {
        let Some(window) = self.app.get_webview_window("main") else {
            self.note("la fenêtre existe", false);
            return;
        };
        let ready = self.page_is(60, &format!("!!({DEMO})"));
        if !self.note("l'accueil propose la démo", ready) {
            return;
        }
        let alone = self.page_is(
            1,
            "!document.querySelector('form, select, input') && !document.body.textContent.includes('Se connecter')",
        );
        self.note("l'accueil ne propose que la démo", alone);
        self.picture("accueil");
        let demo = self.click(5, DEMO)
            && self.page_is(30, "document.querySelectorAll('nav[aria-label=\"Canaux\"] .srow').length > 0");
        if !self.note("la démo s'affiche", demo) {
            return;
        }
        let unchecked = self.settings() && self.page_is(5, &format!("({BOX}).checked === false"));
        self.note("la case du PARC est là, décochée", unchecked);
        self.note("aucun onglet avant la case", self.page_is(1, "!document.querySelector('.coque-onglet')"));
        let on = self.click(5, BOX) && self.page_is(10, &format!("({BOX}).checked && !!({OPEN})"));
        self.note("la case s'allume et le bouton paraît", on);
        self.picture("reglages");
        if !self.open_tab("l'onglet s'ouvre, sans session Tchap") {
            return;
        }
        self.note("la page est à son adresse", self.tab_is(5, "location.origin === 'https://alpaga-parc.localhost'"));
        self.note("les tuiles s'affichent", self.tab_is(10, "document.querySelectorAll('button').length > 5"));
        self.picture("parc");
        let told = until(60, || TOTALS.load(Ordering::Relaxed) > 0);
        self.note(
            "la sonde a fini, tout est refusé",
            told && CLEAN.load(Ordering::Relaxed) && !DOWNLOADED.load(Ordering::Relaxed),
        );
        self.note(
            "la page est restée après la sonde",
            self.tab_is(5, "document.querySelectorAll('button').length > 5"),
        );

        self.above("à l'ouverture");
        let before = window.inner_size().unwrap_or_default();
        for (width, height) in [(1100, 700), (1000, 640)] {
            let _ = window.set_size(tauri::PhysicalSize::new(width, height));
            pause(700);
            self.above(&format!("fenêtre à {width} × {height}"));
        }
        let _ = window.set_size(before);
        pause(700);
        self.above("taille rendue");
        self.fullscreen(&window, "fenêtre normale");
        self.above("après le plein écran");
        let _ = window.maximize();
        until(5, || window.is_maximized().unwrap_or(false));
        pause(800);
        self.fullscreen(&window, "fenêtre agrandie");
        self.above("agrandie, après le plein écran");
        let _ = window.unmaximize();
        pause(800);

        self.keys(&window);

        // La page se ferme d'elle-même : l'onglet s'en remet, et se rouvre.
        let _ = self.app.run_on_main_thread(|| vue::eval(KEY, "window.close()"));
        self.note("window.close() : l'onglet se ferme proprement", until(10, || !SHELL.is_loaded(KEY)));
        self.open_tab("l'onglet se rouvre après window.close()");
        self.picture("fin");
    }

    fn fullscreen(&mut self, window: &WebviewWindow, what: &str) {
        let before = place(window);
        let button = "(document.querySelector('#plein').click(), true)";
        tab(&self.app, button);
        let screen = window.current_monitor().ok().flatten().map(|monitor| *monitor.size());
        let full = until(8, || {
            window.is_fullscreen().unwrap_or(false) && window.inner_size().ok() == screen && screen.is_some()
        });
        self.note(&format!("plein écran ({what}) : la fenêtre couvre l'écran"), full);
        let covers =
            self.tab_is(5, "Math.abs(innerWidth - screen.width) <= 1 && Math.abs(innerHeight - screen.height) <= 1");
        self.note(&format!("plein écran ({what}) : la page couvre l'écran"), covers);
        if !covers {
            tracing::info!(
                "auto | mesure | {}",
                tab(&self.app, "[innerWidth, innerHeight, screen.width, screen.height, devicePixelRatio]")
            );
        }
        self.picture(&format!("plein-ecran-{}", if what.ends_with("agrandie") { "agrandie" } else { "normale" }));
        tab(&self.app, button);
        let back = until(8, || !window.is_fullscreen().unwrap_or(true) && place(window) == before);
        self.note(&format!("retour ({what}) : même place exacte"), back);
        if !back {
            tracing::info!("auto | mesure | avant {before:?}, après {:?}", place(window));
        }
    }

    /// La vue est au-dessus du chat, et remplit la fenêtre sous la barre.
    fn above(&mut self, when: &str) {
        let mut seen = Ok(());
        let look = || {
            let (send, receive) = mpsc::channel();
            let _ = self.app.run_on_main_thread(move || {
                let _ = send.send(vue::seen(KEY));
            });
            seen = receive.recv_timeout(Duration::from_secs(3)).unwrap_or_else(|_| Err("sans réponse".into()));
            seen.is_ok()
        };
        let good = until(5, look);
        self.note(&format!("{when} : la vue est au-dessus du chat et remplit la fenêtre"), good);
        if let Err(why) = seen {
            tracing::info!("auto | mesure | {why}");
        }
    }

    fn keys(&mut self, window: &WebviewWindow) {
        let _ = window.set_focus();
        let _ = self.app.run_on_main_thread(|| {
            vue::focus(KEY);
        });
        if !self.note("la page de l'onglet prend le focus", self.tab_is(8, TAB_FOCUS)) {
            return;
        }
        use touche::{CTRL, F5, F12, ONE, P, R, SHIFT, TAB, TWO, W, press};
        press(&[CTRL, ONE]);
        self.note("Ctrl+1 depuis l'onglet : le chat devant", until(5, || !front()));
        self.note("le chat a le focus", self.page_is(5, TAB_FOCUS));
        self.note(
            "l'onglet recouvert est masqué, sans focus",
            self.tab_is(5, "document.hidden && !document.hasFocus()"),
        );
        self.picture("chat");
        press(&[CTRL, TWO]);
        self.note("Ctrl+2 depuis le chat : l'onglet devant", until(5, front) && self.tab_is(5, TAB_FOCUS));
        press(&[CTRL, TAB]);
        self.note("Ctrl+Tab depuis l'onglet", until(5, || !front()) && self.page_is(5, TAB_FOCUS));
        press(&[CTRL, SHIFT, TAB]);
        self.note("Ctrl+Maj+Tab depuis le chat", until(5, front) && self.tab_is(5, TAB_FOCUS));

        // Tab : hors de la page vers la barre, puis retour.
        tab(&self.app, "(document.activeElement && document.activeElement.blur(), true)");
        press(&[SHIFT, TAB]);
        let bar = self.page_is(5, "document.hasFocus() && !!document.activeElement.closest('.coque')");
        self.note("Maj+Tab : de la page à la barre", bar && front());
        press(&[TAB]);
        self.note("Tab : de la barre à la page", self.tab_is(5, TAB_FOCUS));

        // Les touches du navigateur ne font rien.
        tab(&self.app, "(window.__temoin = 1)");
        for keys in [&[F5][..], &[CTRL, R], &[CTRL, P], &[F12]] {
            press(keys);
            pause(700);
        }
        self.note(
            "F5, Ctrl+R, Ctrl+P, F12 : sans effet",
            self.tab_is(5, "window.__temoin === 1 && document.hasFocus()"),
        );
        self.picture("touches");

        // Réduire puis revenir : le focus revient à l'onglet.
        let _ = window.minimize();
        pause(1000);
        let _ = window.unminimize();
        let _ = window.set_focus();
        self.note("de retour dans la fenêtre, l'onglet retrouve le focus", self.tab_is(6, TAB_FOCUS));

        press(&[CTRL, W]);
        self.note("Ctrl+W : l'onglet se ferme", until(6, || !SHELL.is_loaded(KEY)));
        self.note("le chat reste, avec le focus", window.is_visible().unwrap_or(false) && self.page_is(5, TAB_FOCUS));
        self.open_tab("l'onglet se rouvre par les réglages");
    }
}

/// Les touches, telles que le clavier les donne à Windows.
#[cfg(windows)]
mod touche {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;

    pub const CTRL: VIRTUAL_KEY = VK_CONTROL;
    pub const SHIFT: VIRTUAL_KEY = VK_SHIFT;
    pub const TAB: VIRTUAL_KEY = VK_TAB;
    pub const ONE: VIRTUAL_KEY = VK_1;
    pub const TWO: VIRTUAL_KEY = VK_2;
    pub const W: VIRTUAL_KEY = VK_W;
    pub const R: VIRTUAL_KEY = VK_R;
    pub const P: VIRTUAL_KEY = VK_P;
    pub const F5: VIRTUAL_KEY = VK_F5;
    pub const F12: VIRTUAL_KEY = VK_F12;

    /// Enfonce ces touches dans l'ordre, puis les relâche à l'envers. Avec leur place
    /// sur le clavier, comme un vrai : sans elle, la page reçoit un `code` vide.
    pub fn press(keys: &[VIRTUAL_KEY]) {
        let one = |key: &VIRTUAL_KEY, flags| {
            // SAFETY : une lecture de la disposition du clavier.
            let place = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16;
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *key, wScan: place, dwFlags: flags, ..Default::default() } },
            }
        };
        let mut inputs: Vec<INPUT> = keys.iter().map(|key| one(key, KEYBD_EVENT_FLAGS(0))).collect();
        inputs.extend(keys.iter().rev().map(|key| one(key, KEYEVENTF_KEYUP)));
        // SAFETY : une liste bien formée, copiée par Windows.
        let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        if sent as usize != inputs.len() {
            tracing::error!("auto | touches non envoyées");
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

/// Ailleurs, le mode automatique n'a pas de clavier : seule sa compilation y sert.
#[cfg(not(windows))]
mod touche {
    pub const CTRL: u16 = 0;
    pub const SHIFT: u16 = 1;
    pub const TAB: u16 = 2;
    pub const ONE: u16 = 3;
    pub const TWO: u16 = 4;
    pub const W: u16 = 5;
    pub const R: u16 = 6;
    pub const P: u16 = 7;
    pub const F5: u16 = 8;
    pub const F12: u16 = 9;
    pub fn press(_keys: &[u16]) {}
}
