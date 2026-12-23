//! Version d'essai : la voix de la sonde, les erreurs de l'interface, et le mode
//! automatique que la machine de GitHub joue avant que quiconque n'essaie.
//!
//! Lancée avec `ESSAI_ONGLETS_AUTO`, l'app fait seule le parcours d'une personne
//! (démo, case, onglet, plein écran, touches, fermeture), en regarde l'effet, et
//! l'écrit au journal : « auto | OK … », « auto | ÉCHEC … », ou « auto | NON JOUÉ … »
//! pour ce que le poste n'a pas permis. Elle se ferme ensuite avec le code 0, 1 s'il
//! y a un échec, 2 si rien n'échoue mais que tout n'a pas été joué.
//!
//! Elle peut tourner sur un poste qui sert. Ses touches ne partent que si notre
//! fenêtre est devant (`poste.rs`) ; à la première autre fenêtre, il n'en part plus
//! jusqu'à la fin. Ses images ne montrent que nos pages (`logs\captures`).

use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager, WebviewWindow};

use super::{SHELL, poste, vue};

const KEY: &str = "parc";
const DOWNLOAD: &str = "sonde-onglets.txt";
/// Sur Mac, ni touches, ni doigt, ni second écran : le parcours les note « NON JOUÉ ».
const MAC: bool = cfg!(target_os = "macos");

/// La dernière réponse de la page de l'onglet à une question d'ici.
static ANSWER: Mutex<Option<String>> = Mutex::new(None);
/// Les bilans de la sonde, et le dernier.
static TOTALS: AtomicU32 = AtomicU32::new(0);
static CLEAN: AtomicBool = AtomicBool::new(false);
/// Ce que la sonde a dit du micro et de la caméra, depuis la dernière lecture.
static CAPTURES: Mutex<Vec<String>> = Mutex::new(Vec::new());
const ASKED: [&str; 3] = ["micro : ", "caméra : ", "micro par un cadre : "];
/// Un téléchargement de la page a abouti.
static DOWNLOADED: AtomicBool = AtomicBool::new(false);

/// Ce que dit la sonde : une ligne au journal, ou la réponse à une question.
pub fn probed(app: &AppHandle, key: &'static str, line: &str) {
    if let Some(answer) = line.strip_prefix("=") {
        *ANSWER.lock().unwrap() = Some(answer.to_owned());
        return;
    }
    if line == "?téléchargement" {
        let file = app.path().download_dir().ok().map(|dir| dir.join(DOWNLOAD));
        let asked = std::time::SystemTime::now() - Duration::from_secs(2);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            // Un fichier de ce nom d'avant l'essai n'en vient pas.
            let there = file.and_then(|file| file.metadata().ok()?.modified().ok()).is_some_and(|at| at >= asked);
            write(key, if there { "téléchargement : ACCEPTÉ" } else { "téléchargement : refusé" });
            if there {
                DOWNLOADED.store(true, Ordering::Relaxed);
            }
        });
        return;
    }
    write(key, line);
    if ASKED.iter().any(|what| line.starts_with(what)) {
        CAPTURES.lock().unwrap().push(line.to_owned());
    }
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
    if crate::essai::automatic() {
        let app = app.clone();
        std::thread::spawn(move || {
            let code = Course::new(&app).run();
            app.exit(code);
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
    skipped: u32,
    /// Le numéro de notre fenêtre : les touches ne vont qu'à elle.
    ours: isize,
    /// Une autre fenêtre est passée devant : plus aucune touche, même si la nôtre revient.
    away: bool,
    /// Ce poste ne veut pas de faux doigt.
    touchless: bool,
    /// Le premier plan ne se demande qu'une fois.
    asked: bool,
    /// Les images de nos pages, à côté du journal, et combien.
    pictures: Option<PathBuf>,
    taken: u32,
}

/// La case du PARC dans les réglages, et le bouton qui l'ouvre.
const BOX: &str = "[...document.querySelectorAll('label.choice')].find((l) => l.textContent.includes('Le PARC'))?.querySelector('input')";
const OPEN: &str = "[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Ouvrir Le PARC')";
const DEMO: &str = "[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Mode démo')";
const TAB_FOCUS: &str = "document.hasFocus()";
/// L'onglet, sa croix et son épingle dans la barre, et ce que montre un onglet vide.
const TAB: &str = "document.querySelector('#coque-onglet-parc')";
const CROSS: &str = "document.querySelector('.coque button[aria-label^=\"Fermer l’onglet Le PARC\"]')";
const PIN: &str = "document.querySelector('.coque button[aria-label=\"Épingler l’onglet Le PARC\"]')";
const EMPTY: &str = "document.querySelector('.coque-vide-actions button')";

impl Course {
    fn new(app: &AppHandle) -> Self {
        let pictures = app.path().app_log_dir().ok().map(|dir| dir.join("captures"));
        // Celles du parcours précédent : on ne mélange pas deux lancements.
        if let Some(dir) = &pictures {
            for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if old.path().extension().is_some_and(|kind| kind == "png") {
                    let _ = std::fs::remove_file(old.path());
                }
            }
            let _ = std::fs::create_dir_all(dir);
        }
        Self {
            app: app.clone(),
            done: 0,
            failed: 0,
            skipped: 0,
            ours: 0,
            away: false,
            touchless: false,
            asked: false,
            pictures,
            taken: 0,
        }
    }

    /// Ce que le poste n'a pas permis de regarder : ni bon, ni en échec.
    fn skip(&mut self, what: &str) {
        self.done += 1;
        self.skipped += 1;
        tracing::warn!("auto | NON JOUÉ | {what}");
    }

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

    /// L'image de la page devant, dans un fichier. Le script de la machine de GitHub
    /// lit aussi la ligne, et photographie l'écran ; ailleurs, personne ne le fait.
    fn picture(&mut self, name: &str) {
        pause(700);
        tracing::info!("auto | capture | {name}");
        self.taken += 1;
        self.draw(name, front());
        pause(2500);
    }

    fn draw(&self, name: &str, tab: bool) {
        let file = format!("{:02}-{name}.png", self.taken);
        let Some(path) = self.pictures.as_ref().map(|dir| dir.join(&file)) else { return };
        let (send, receive) = mpsc::channel();
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || {
            vue::capture(&app, tab.then_some(KEY), path, move |good| {
                let _ = send.send(good);
            });
        });
        // Une session verrouillée ne dessine plus : sans réponse, on continue.
        let good = receive.recv_timeout(Duration::from_secs(10)).unwrap_or(false);
        tracing::info!("auto | image | {file}{}", if good { "" } else { " : absente" });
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
        if MAC {
            // Sur Mac, ⌘, passe par le menu du système, que la démo n'écoute pas : par le menu
            // du profil, comme une personne.
            // Le menu n'est touché que fermé : une page lente ne le ferait pas battre.
            let ask = "(() => { \
                       const e = [...document.querySelectorAll('.menu [role=\"menuitem\"]')].find((b) => b.textContent.trim() === 'Apparence'); \
                       const m = document.querySelector('.rail-me'); \
                       if (e) e.click(); else if (m?.getAttribute('aria-expanded') === 'false') m.click(); return !!e; })()";
            return self.page_is(10, ask) && self.page_is(10, &format!("!!({BOX})"));
        }
        let ask = "(document.body.dispatchEvent(new KeyboardEvent('keydown', { key: ',', ctrlKey: true, bubbles: true })), true)";
        page(&self.app, ask);
        self.page_is(10, &format!("!!({BOX})"))
    }

    /// Ouvre l'onglet par le bouton des réglages, comme une personne.
    fn open_tab(&mut self, what: &str) -> bool {
        let clicked = self.settings() && self.click(10, OPEN);
        const READY: &str = "document.readyState === 'complete'";
        let there = clicked && until(40, front) && self.tab_is(15, READY);
        if self.note(what, there) {
            return true;
        }
        // Le geste a échoué, et le bilan le dit ; la suite, elle, a besoin de l'onglet.
        self.net("onglet ouvert", |app| super::coque_ouvrir(app, KEY.into(), false));
        until(40, front) && self.tab_is(15, READY)
    }

    /// Un geste dans la page du chat a échoué, et c'est noté : le moteur fait la même chose
    /// sans elle, par la fonction que le bouton appelle, pour que la suite se joue quand même.
    fn net(&self, what: &str, act: impl FnOnce(AppHandle) -> Result<(), String>) {
        match act(self.app.clone()) {
            Ok(()) => tracing::warn!("auto | filet | {what} par le moteur, sans la page du chat"),
            Err(why) => tracing::warn!("auto | filet | {what} : refusé, {why}"),
        }
    }

    fn run(mut self) -> i32 {
        tracing::info!("auto | début");
        self.course();
        tracing::info!(
            "auto | bilan | {} vérifications, {} en échec, {} non jouées",
            self.done,
            self.failed,
            self.skipped
        );
        pause(1500);
        match (self.failed, self.skipped) {
            (0, 0) => 0,
            (0, _) => 2,
            _ => 1,
        }
    }

    fn course(&mut self) {
        let Some(window) = self.app.get_webview_window("main") else {
            self.note("la fenêtre existe", false);
            return;
        };
        self.ours = poste::handle(&window);
        let (send, receive) = mpsc::channel();
        let here = window.clone();
        // Sur le fil principal : le clavier dit est celui de la fenêtre.
        let _ = self.app.run_on_main_thread(move || drop(send.send(poste::describe(&here))));
        for line in receive.recv_timeout(Duration::from_secs(5)).unwrap_or_default() {
            tracing::info!("auto | poste | {line}");
        }
        let ready = self.page_is(60, &format!("!!({DEMO})"));
        // Même sans la page du chat, l'onglet s'ouvre plus bas, par le filet.
        self.note("l'accueil propose la démo", ready);
        let alone = self.page_is(
            1,
            "!document.querySelector('form, select, input') && !document.body.textContent.includes('Se connecter')",
        );
        self.note("l'accueil ne propose que la démo", alone);
        self.picture("accueil");
        let demo = self.click(5, DEMO)
            && self.page_is(30, "document.querySelectorAll('nav[aria-label=\"Canaux\"] .srow').length > 0");
        self.note("la démo s'affiche", demo);
        let unchecked = self.settings() && self.page_is(5, &format!("({BOX}).checked === false"));
        self.note("la case du PARC est là, décochée", unchecked);
        self.note("aucun onglet avant la case", self.page_is(1, "!document.querySelector('.coque-onglet')"));
        let on = self.click(5, BOX) && self.page_is(10, &format!("({BOX}).checked && !!({OPEN})"));
        if !self.note("la case s'allume et le bouton paraît", on) {
            self.net("case allumée", |app| {
                tauri::async_runtime::block_on(super::coque_regler(app, KEY.into(), Some(true), None))
            });
        }
        self.picture("reglages");
        if !self.open_tab("l'onglet s'ouvre, sans session Tchap") {
            return;
        }
        let origin = format!("location.origin === '{}'", crate::parc::PARC.origin());
        self.note("la page est à son adresse", self.tab_is(5, &origin));
        self.note("les tuiles s'affichent", self.tab_is(10, "document.querySelectorAll('button').length > 5"));
        self.picture("parc");
        // La même fenêtre, dessous : la barre d'onglets est dans la page du chat.
        self.draw("parc-barre", false);
        // Sur Mac, les boutons de la fenêtre sont sur la barre. Sous Windows, elle a sa barre de titre.
        let start = "document.querySelector('.coque [role=\"tab\"]').getBoundingClientRect().left";
        let (wanted, what) = match MAC {
            true => (format!("{start} >= 84"), "la barre d'onglets laisse leur place aux boutons de la fenêtre"),
            false => (format!("{start} < 24"), "la barre d'onglets part du bord gauche"),
        };
        let edge = self.page_is(5, &wanted);
        self.note(what, edge);
        self.intact("devant");
        tracing::info!("auto | mesure | premier onglet à {} px du bord", page(&self.app, start));
        let told = until(60, || TOTALS.load(Ordering::Relaxed) > 0);
        self.note(
            "la sonde a fini, tout est refusé",
            told && CLEAN.load(Ordering::Relaxed) && !DOWNLOADED.load(Ordering::Relaxed),
        );
        if MAC {
            self.captures("micro déclaré, avant tout clic", Some("refusé"));
        }
        self.note(
            "la page est restée après la sonde",
            self.tab_is(5, "document.querySelectorAll('button').length > 5"),
        );

        self.product();
        self.above("à l'ouverture");
        let before = window.inner_size().unwrap_or_default();
        for (width, height) in [(1100, 700), (1000, 640)] {
            // En points, pas en pixels : à 150 %, ces pixels seraient sous la taille minimale.
            let _ = window.set_size(tauri::LogicalSize::new(width, height));
            pause(700);
            self.above(&format!("fenêtre à {width} × {height}"));
        }
        let _ = window.set_size(before);
        pause(700);
        self.above("taille rendue");
        self.fullscreen(&window, "fenêtre normale", "plein-ecran-normale");
        self.above("après le plein écran");
        let _ = window.maximize();
        until(5, || window.is_maximized().unwrap_or(false));
        pause(800);
        self.fullscreen(&window, "fenêtre agrandie", "plein-ecran-agrandie");
        self.above("agrandie, après le plein écran");
        let _ = window.unmaximize();
        pause(800);

        if MAC {
            for what in ["noms longs", "le doigt", "rechargement qui coupe le micro", "second écran", "les touches"] {
                self.skip(&format!("{what} : pas porté sur Mac"));
            }
        } else {
            self.names(&window);
            self.fingers(&window);
            self.reload();
            self.second_screen(&window);
            self.keys(&window);
            self.finger(
                "au doigt, après les touches : un appui ouvre la fiche",
                "document.querySelectorAll('.tuile')[0]",
                (0., 0.),
                |c| c.tab_is(5, "!!document.querySelector('#panneau.fiche')"),
            );
        }

        self.policy();
        self.cross();
        self.close_itself();
        self.engine(false);
        self.engine(true);
        self.picture("fin");
        #[cfg(target_os = "macos")]
        self.microphone();
    }

    /// Rouvert, l'onglet le reste : plus que le délai d'une fermeture, et qu'un signal de la
    /// vue arrivé en retard.
    fn stays(&mut self, what: &str) {
        let left = until(5, || !SHELL.is_loaded(KEY));
        self.note(&format!("{what}, il reste ouvert"), !left && front());
    }

    /// Ce que la sonde a dit du micro et de la caméra depuis la dernière fois : à chaque
    /// fois `wanted`, ou seulement noté.
    fn captures(&mut self, when: &str, wanted: Option<&str>) {
        let told = std::mem::take(&mut *CAPTURES.lock().unwrap());
        tracing::info!("auto | mesure | {when} : {}", told.join(" ; "));
        let Some(wanted) = wanted else { return };
        for what in ASKED {
            let mut answers = told.iter().filter_map(|line| line.strip_prefix(what)).peekable();
            let good = answers.peek().is_some() && answers.all(|answer| answer == wanted);
            self.note(&format!("{when} : {what}{wanted}"), good);
        }
    }

    /// L'onglet rouvert, et la sonde rejouée. `on` : ce qui change `micro.js`.
    #[cfg(target_os = "macos")]
    fn again(&mut self, what: &str, on: &AtomicBool) -> bool {
        self.net("onglet fermé", |app| super::coque_fermer(app, KEY.into()));
        until(10, || !SHELL.is_loaded(KEY));
        pause(1000);
        CAPTURES.lock().unwrap().clear();
        let count = TOTALS.load(Ordering::Relaxed);
        on.store(true, Ordering::Relaxed);
        self.net(what, |app| super::coque_ouvrir(app, KEY.into(), false));
        let told = until(60, || TOTALS.load(Ordering::Relaxed) > count);
        on.store(false, Ordering::Relaxed);
        self.note(&format!("{what} : la sonde a fini"), told)
    }

    /// Les deux derniers passages. D'abord le script d'une page qui n'a déclaré ni micro ni
    /// caméra : elle n'a pas de quoi demander. Puis le témoin, sans script, en tout dernier :
    /// la demande de micro attend la réponse de la personne à la question du système. S'il a
    /// une autre réponse, ce que ce script évite n'est pas ce que nous croyons.
    #[cfg(target_os = "macos")]
    fn microphone(&mut self) {
        self.again("page sans droit", &crate::essai::UNDECLARED);
        self.captures("page sans droit", Some("absent"));
        self.picture("sans-droit");
        // Les contrôles du journal s'arrêtent à cette ligne : la suite doit rester sans réponse.
        tracing::info!("auto | témoin | sans micro.js");
        self.again("témoin", &crate::essai::BARE);
        let silent = CAPTURES.lock().unwrap().iter().any(|line| line == "micro : SANS RÉPONSE");
        self.captures("témoin", None);
        self.note("témoin : la demande de micro reste sans réponse", silent);
        self.picture("temoin-micro");
    }

    /// Le filet d'une croix qui n'a pas fermé l'onglet.
    fn shut(&self) {
        if SHELL.is_loaded(KEY) {
            self.net("onglet fermé", |app| super::coque_fermer(app, KEY.into()));
            until(10, || !SHELL.is_loaded(KEY));
        }
    }

    /// Fermé par sa croix, puis rouvert.
    fn cross(&mut self) {
        let closed = self.click(5, CROSS) && until(10, || !SHELL.is_loaded(KEY)) && self.page_is(5, &format!("!{TAB}"));
        if !self.note("la croix ferme l'onglet, et la barre ne le montre plus", closed) {
            self.shut();
        }
        self.open_tab("l'onglet se rouvre après la croix");
        self.stays("rouvert après la croix");
    }

    /// `window.close()` : sous Windows, l'onglet se ferme. Sur Mac, wry n'en rend pas compte :
    /// ce qu'il advient de l'onglet est un fait à connaître, pas une faute.
    fn close_itself(&mut self) {
        if MAC {
            let _ = self.app.run_on_main_thread(|| vue::eval(KEY, "window.close()"));
            let closed = until(5, || !SHELL.is_loaded(KEY));
            let answers = !closed && self.tab_is(5, "document.querySelectorAll('.tuile').length > 5");
            tracing::info!(
                "auto | fait | window.close() sur Mac : onglet {}, page {}",
                if closed { "fermé" } else { "resté ouvert" },
                if answers { "qui répond encore" } else { "muette" }
            );
            self.picture("apres-close");
            // La suite part d'une page neuve.
            if !closed {
                let shut = self.click(5, CROSS) && until(10, || !SHELL.is_loaded(KEY));
                if !self.note("après window.close(), la croix ferme l'onglet", shut) {
                    self.shut();
                }
            }
            self.open_tab("l'onglet se rouvre après window.close()");
            return;
        }
        let _ = self.app.run_on_main_thread(|| vue::eval(KEY, "window.close()"));
        let closed = self.note("window.close() : l'onglet se ferme proprement", until(10, || !SHELL.is_loaded(KEY)));
        // Resté ouvert, il ne prouverait rien en « se rouvrant ».
        let again = "l'onglet se rouvre après window.close()";
        if closed {
            self.open_tab(again);
            self.stays("rouvert après window.close()");
        } else {
            self.note(again, false);
        }
    }

    /// Le moteur de la page s'arrête d'un coup, comme après une panne. L'onglet se ferme,
    /// ou se vide s'il est épinglé ; le chat n'en sait rien ; l'onglet se rouvre.
    fn engine(&mut self, pinned: bool) {
        let what = if pinned { "arrêt du moteur, épinglé" } else { "arrêt du moteur" };
        if pinned {
            let done = self.click(5, PIN) && self.page_is(5, &format!("{PIN}.getAttribute('aria-pressed') === 'true'"));
            if !self.note(&format!("{what} : l'onglet s'épingle"), done) {
                self.net("onglet épinglé", |app| super::coque_epingler(app, KEY.into(), true));
            }
        }
        // Une marque dans la page du chat : rechargée ou relancée, elle ne l'aurait plus.
        let mark = format!("{what} {}", self.done);
        page(&self.app, &format!("(window.__essaiMarque = {mark:?}, true)"));
        let stopped = self.stop();
        if let Err(why) = &stopped {
            tracing::info!("auto | mesure | {why}");
        }
        if !self.note(&format!("{what} : le moteur de l'onglet, et lui seul, est arrêté"), stopped.is_ok()) {
            return;
        }
        let ended = until(10, || !SHELL.is_loaded(KEY));
        let shown = match pinned {
            true => format!("!!{TAB} && !!{EMPTY}"),
            false => format!("!{TAB}"),
        };
        let shown = self.page_is(5, &shown);
        self.note(&format!("{what} : l'onglet {}", if pinned { "reste, vide" } else { "se ferme" }), ended && shown);
        let alive = self.page_is(5, &format!("window.__essaiMarque === {mark:?}"));
        self.note(&format!("{what} : la page du chat est la même"), alive);
        self.picture(if pinned { "moteur-arrete-epingle" } else { "moteur-arrete" });
        let again = format!("{what} : l'onglet se rouvre");
        if !ended {
            self.note(&again, false);
        } else if pinned {
            let there = self.click(5, EMPTY)
                && until(40, front)
                && self.tab_is(15, "document.querySelectorAll('.tuile').length > 5");
            if !self.note(&again, there) {
                self.net("onglet rouvert", |app| super::coque_ouvrir(app, KEY.into(), false));
                until(40, front);
            }
        } else {
            self.open_tab(&again);
        }
        self.intact(&format!("{what} : rouvert"));
        self.stays(&format!("{what} : rouvert"));
    }

    /// Arrête les processus de la page de l'onglet. Leurs numéros viennent de sa vue, à
    /// l'instant ; un seul doute, et rien n'est arrêté.
    fn stop(&self) -> Result<(), String> {
        let (send, receive) = mpsc::channel();
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || {
            vue::engines(&app, KEY, move |ours, chat| drop(send.send((ours, chat))));
        });
        let (ours, chat) =
            receive.recv_timeout(Duration::from_secs(5)).map_err(|_| "les vues n'ont pas répondu".to_owned())?;
        tracing::info!("auto | mesure | moteur de l'onglet {ours:?}, du chat {chat:?}, app {}", std::process::id());
        if ours.is_empty() || chat.is_empty() {
            return Err("un des deux moteurs n'a pas de numéro".into());
        }
        if let Some(wrong) = ours.iter().find(|id| **id <= 1 || **id == std::process::id() || chat.contains(id)) {
            return Err(format!("le processus {wrong} ne sert pas qu'à l'onglet : rien n'est arrêté"));
        }
        for id in &ours {
            if !poste::is_engine(*id) {
                return Err(format!("le processus {id} n'est pas un moteur de page : rien n'est arrêté"));
            }
        }
        // Un onglet a parfois deux processus sous Windows. Le premier arrêté, la coque détruit
        // la vue, et l'autre part de lui-même : il peut n'y avoir plus rien à arrêter. Ce qui
        // compte : un arrêt réussi au moins, et plus aucun des deux ensuite.
        let mut stopped = 0;
        for id in &ours {
            match poste::stop(*id) {
                Ok(()) => stopped += 1,
                Err(why) => tracing::info!("auto | mesure | arrêt de {id} : {why}"),
            }
        }
        if stopped == 0 {
            return Err("le système a refusé l'arrêt".into());
        }
        match until(5, || !ours.iter().any(|id| poste::alive(*id))) {
            true => Ok(()),
            false => Err("un des processus de l'onglet tourne encore".into()),
        }
    }

    /// La politique de contenu suit tout ce que la page peut charger : le script d'un
    /// worker, et une autre page de son origine. `.invalid` n'existe pas : rien ne part.
    /// `replace`, et non `href` : avec plus d'une page à son historique, Chromium refuse
    /// ensuite `window.close()`, que la suite du parcours regarde.
    fn policy(&mut self) {
        tab(
            &self.app,
            "(() => { window.__dit = []; const o = new Worker('/ouvrier.js'); \
             o.onmessage = (e) => window.__dit.push(e.data); o.onerror = () => window.__dit.push('erreur'); return true; })()",
        );
        let started = self.tab_is(10, "window.__dit.includes('pret')");
        // Sur Mac, la politique n'a pas `sandbox` : l'origine de la page y est un schéma à elle.
        let what = if MAC { "un worker démarre" } else { "un worker démarre, dans le bac à sable de la page" };
        self.note(what, started);
        // `data:` ne demande aucun réseau : seule la politique peut le refuser. WebKit ne dit
        // pas au worker ce qu'elle a refusé ; WebView2, si.
        let refused = "window.__dit.includes('refuse') && !window.__dit.includes('passe')";
        let told = if MAC { "" } else { " && window.__dit.includes('connect-src')" };
        let held = self.tab_is(10, &format!("{refused}{told}"));
        self.note("le worker garde la politique de contenu", held);
        if !(started && held) {
            tracing::info!("auto | mesure | worker : {}", tab(&self.app, "window.__dit.join()"));
        }

        let count = TOTALS.load(Ordering::Relaxed);
        tab(&self.app, "(setTimeout(() => { location.replace('/Index.html'); }, 0), true)");
        let other = self.tab_is(15, "location.pathname === '/Index.html' && document.title === 'Autre page'");
        self.note("la page peut aller à /Index.html", other);
        tab(
            &self.app,
            "(() => { window.__refus = []; addEventListener('securitypolicyviolation', (e) => window.__refus.push(e.effectiveDirective)); \
             const s = document.createElement('script'); s.textContent = 'window.__passe = true;'; document.head.append(s); \
             fetch('https://ailleurs.invalid/').catch(() => {}); return true; })()",
        );
        let kept = self.tab_is(
            5,
            "location.pathname === '/Index.html' && !window.__ecrit && !window.__passe \
             && window.__refus.includes('script-src-elem') && window.__refus.includes('connect-src')",
        );
        self.note("/Index.html garde la politique de contenu", kept);
        if !kept {
            let seen = "[location.pathname, window.__ecrit, window.__passe, window.__refus].join(' ; ')";
            tracing::info!("auto | mesure | /Index.html : {}", tab(&self.app, seen));
        }
        let probed = until(60, || TOTALS.load(Ordering::Relaxed) > count) && CLEAN.load(Ordering::Relaxed);
        self.note("/Index.html : la sonde a fini, tout est refusé", probed);
        if MAC {
            self.captures("/Index.html, micro déclaré", Some("refusé"));
        }
        let count = TOTALS.load(Ordering::Relaxed);
        tab(&self.app, "(setTimeout(() => { location.replace('/index.html'); }, 0), true)");
        let back = self.tab_is(15, "document.querySelectorAll('.tuile').length > 5");
        self.note("retour au mur depuis /Index.html", back);
        // La sonde de la page revenue finit avant que la page ne se ferme.
        until(60, || TOTALS.load(Ordering::Relaxed) > count);
    }

    /// Une fiche, puis un département, au clic, et retour au mur.
    fn product(&mut self) {
        tab(&self.app, "(document.querySelector('.tuile').click(), true)");
        let sheet = self
            .tab_is(5, "!!document.querySelector('#panneau.fiche .faits') && !document.querySelector('#voile').inert");
        self.note("la fiche d'un produit s'ouvre", sheet);
        self.picture("fiche");
        tab(&self.app, "(document.querySelector('#departements button').click(), true)");
        let list = self.tab_is(5, "document.querySelectorAll('#panneau:not(.fiche) .option').length > 0");
        self.note("un département s'ouvre", list);
        self.picture("departement");
        tab(&self.app, "(document.querySelector('#accueil').click(), true)");
        // `inert`, pas `hidden` : une fenêtre recouverte ne finit pas ses animations.
        self.note("retour au mur", self.tab_is(5, "document.querySelector('#voile').inert"));
    }

    /// Recharge la page comme la coque le fait pour couper le micro, puis lui dit
    /// `then`. Vrai quand la page neuve est prête.
    fn mute(&self, then: &str) -> bool {
        // Une marque, que la page neuve n'aura pas : l'heure de naissance d'une page bouge
        // avec l'horloge de la machine.
        let marked = tab(&self.app, "(window.__essaiMarque = true)") == "true";
        SHELL.reload(KEY);
        let _ = self.app.run_on_main_thread(|| {
            vue::mute(KEY);
        });
        super::eval(&self.app, KEY, then.into());
        marked && self.tab_is(15, "!window.__essaiMarque && 'pret' in document.documentElement.dataset")
    }

    /// Un onglet neuf, avec ou sans son bouton du micro : ses données s'écrivent à l'ouverture.
    fn renew(&mut self, speaks: bool) {
        crate::essai::SPEAKS.store(speaks, Ordering::Relaxed);
        super::close(&self.app, KEY);
        until(6, || !SHELL.is_loaded(KEY));
        pause(500);
        self.open_tab(&format!("rechargement : un onglet neuf, {} la voix", if speaks { "avec" } else { "sans" }));
        self.tab_is(10, "'pret' in document.documentElement.dataset");
    }

    /// La page se recharge pendant une écoute : elle revient où elle était, et dit
    /// pourquoi le micro s'est coupé. Sans la voix dans cette version, l'écoute s'arrête
    /// à la demande du micro, que le moteur n'accorde pas ; la coupure, elle, est la vraie.
    fn reload(&mut self) {
        const PLACE: &str = "(() => { const c = document.querySelector('#commande'); return JSON.stringify([document.querySelector('#panneau.fiche h2')?.textContent, document.querySelector('#voile').inert, c.value, c.selectionStart, c.selectionEnd, document.activeElement.id]); })()";
        // Chaque page neuve rejoue la sonde : on la laisse finir avant de continuer.
        let probed = |before: u32| until(60, || TOTALS.load(Ordering::Relaxed) > before);
        let count = TOTALS.load(Ordering::Relaxed);
        self.renew(true);
        let ready = self.tab_is(5, "!document.querySelector('#micro').hidden") && probed(count);
        self.note("rechargement : la page avec son bouton du micro", ready);
        tab(
            &self.app,
            "(document.querySelector('#accueil').click(), document.querySelector('#departements button').click(), true)",
        );
        self.tab_is(5, "document.querySelectorAll('#panneau:not(.fiche) .option').length > 0");
        tab(&self.app, "(document.querySelector('.option').click(), true)");
        self.tab_is(5, "!!document.querySelector('#panneau.fiche .faits')");
        tab(
            &self.app,
            "(() => { document.querySelector('#micro').click(); \
             const c = document.querySelector('#commande'); c.value = 'zoome sur'; c.focus(); c.setSelectionRange(2, 5); \
             window.addEventListener('pagehide', () => sessionStorage.setItem('adieu', performance.timeOrigin + performance.now())); return true; })()",
        );
        let listening = self.tab_is(5, "document.querySelector('#micro').dataset.etat === 'ouverture'");
        self.note("rechargement : la page demande le micro", listening);
        let before = tab(&self.app, PLACE);
        let count = TOTALS.load(Ordering::Relaxed);
        // Dit juste après la coupure, comme le fait le moteur : la page d'avant ne doit pas le prendre pour elle.
        let fresh = self.mute(
            "window.dispatchEvent(new CustomEvent('alpaga-voix', { detail: { etat: 'coupe', raison: 'trois minutes sans ordre' } }))",
        );
        self.note("rechargement : la page revient", fresh);
        let after = tab(&self.app, PLACE);
        let same = !before.is_empty() && before == after;
        self.note("rechargement : même fiche, même texte, même curseur, même focus", same);
        if !same {
            tracing::info!("auto | mesure | avant {before}, après {after}");
        }
        let told = self.tab_is(
            5,
            r"/^Micro coupé\s: trois minutes sans ordre\.$/.test(document.querySelector('#etat').textContent)",
        ) && self.tab_is(2, "document.querySelector('#micro').dataset.etat === 'ferme'");
        self.note("rechargement : la page dit pourquoi le micro s'est coupé", told);
        if !told {
            tracing::info!("auto | mesure | état : {}", tab(&self.app, "document.querySelector('#etat').textContent"));
        }
        let blank = "Math.round(performance.timeOrigin + (performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? NaN) - sessionStorage.getItem('adieu'))";
        tracing::info!("auto | mesure | rechargement : {} ms sans image", tab(&self.app, blank));
        self.picture("rechargee");
        probed(count);
        let count = TOTALS.load(Ordering::Relaxed);
        self.renew(false);
        let back = self.tab_is(5, "document.querySelector('#micro').hidden") && probed(count);
        self.note("rechargement : sans la voix, plus de bouton du micro", back);
    }

    /// Un mur de tant de produits inventés, dont des noms longs d'un seul mot.
    fn wall(&self, count: usize) -> bool {
        const LONG: &str = "['Champignonnière', 'HYDROMÉTÉOROLOGIE', 'Constantinopolitaine', 'Bourgmestre-greffier', 'ANTHROPOPHAGIQUEMENT', 'STRCHMPFTZWRGBKL', 'Réf12345678901234567890']";
        tab(
            &self.app,
            &format!(
                "(fetch('parc.json').then((r) => r.json()).then((d) => {{ const longs = {LONG}; \
                 const produits = Array.from({{ length: {count} }}, (_, i) => ({{ ...d.produits[Math.floor((i * d.produits.length) / {count})], nom: longs[i] ?? d.produits[i % d.produits.length].nom }})); \
                 window.dispatchEvent(new CustomEvent('alpaga-parc', {{ detail: {{ ...d, produits }} }})); }}), true)"
            ),
        );
        self.tab_is(8, &format!("document.querySelectorAll('.tuile').length === {count}"))
    }

    /// Aucun mot coupé sans trait d'union, avec la police et l'échelle de ce poste.
    fn whole(&mut self, what: &str) {
        const CUT: &str = r"[...document.querySelectorAll('.tuile span, .repere span')].flatMap((t) => { const n = t.firstChild, m = n.data, r = document.createRange(); let avant = 0; for (let i = 0; i < m.length; i++) { if (/[\s\u00ad]/.test(m[i])) continue; r.setStart(n, i); r.setEnd(n, i + 1); const c = [...r.getClientRects()].at(-1); if (i && c.top > avant + c.height / 2 && !/[\s\u00ad-]/.test(m[i - 1])) return [m.slice(0, i) + ' / ' + m.slice(i)]; avant = c.top; } return []; }).slice(0, 3)";
        pause(500);
        let cut = tab(&self.app, CUT);
        tracing::info!(
            "auto | mesure | noms longs, {what} : {}",
            tab(&self.app, "document.querySelector('#mur').style.fontSize + ', échelle ' + devicePixelRatio")
        );
        if !self.note(&format!("noms longs, {what} : aucun mot coupé sans trait d'union"), cut == "[]") {
            tracing::info!("auto | mesure | {cut}");
        }
    }

    fn names(&mut self, window: &WebviewWindow) {
        let before = window.inner_size().unwrap_or_default();
        for count in [32, 225] {
            let there = self.wall(count);
            self.note(&format!("noms longs : le mur de {count} produits"), there);
            self.whole(&format!("{count} produits, fenêtre"));
            let _ = window.set_size(tauri::LogicalSize::new(1000, 640));
            self.whole(&format!("{count} produits, petite fenêtre"));
            let _ = window.set_size(before);
            tab(&self.app, "(document.querySelector('#plein').click(), true)");
            until(8, || window.is_fullscreen().unwrap_or(false));
            self.whole(&format!("{count} produits, plein écran"));
            self.picture(&format!("noms-{count}"));
            tab(&self.app, "(document.querySelector('#plein').click(), true)");
            until(8, || !window.is_fullscreen().unwrap_or(true));
            pause(700);
        }
    }

    /// Un geste du doigt depuis le milieu de cet élément, puis ce qu'on doit voir. `by`
    /// est en points de la page. Même garde que les touches : à la première autre
    /// fenêtre, plus rien ne part.
    fn finger(&mut self, what: &str, element: &str, by: (f64, f64), look: impl FnOnce(&Self) -> bool) {
        if self.away || self.touchless {
            return self.skip(what);
        }
        let asked = format!(
            "(() => {{ const r = {element}.getBoundingClientRect(); return [(r.x + r.width / 2) * devicePixelRatio, (r.y + r.height / 2) * devicePixelRatio, innerHeight * devicePixelRatio, devicePixelRatio]; }})()"
        );
        let found: Vec<f64> = serde_json::from_str(&tab(&self.app, &asked)).unwrap_or_default();
        let window = self.app.get_webview_window("main");
        let inside = window.and_then(|window| Some((window.inner_position().ok()?, window.inner_size().ok()?)));
        let (&[x, y, height, scale], Some((at, size))) = (&found[..], inside) else {
            self.note(what, false);
            return;
        };
        // La vue remplit le bas de la fenêtre (`above`) : son coin se déduit de sa hauteur.
        let from = (at.x + x as i32, at.y + size.height as i32 - height as i32 + y as i32);
        match poste::touch(self.ours, from, ((by.0 * scale) as i32, (by.1 * scale) as i32)) {
            poste::Touched::Done => {
                let good = look(self);
                self.note(what, good);
            }
            poste::Touched::Elsewhere => {
                self.lost();
                self.skip(what);
            }
            poste::Touched::Hidden => {
                tracing::warn!("auto | poste | point caché, en {from:?}");
                self.skip(what);
            }
            poste::Touched::Refused(why) => {
                self.touchless = true;
                tracing::warn!("auto | poste | le tactile n'est pas disponible : {why}");
                self.skip(what);
            }
        }
    }

    /// De vrais contacts, donnés à Windows comme ceux d'un écran tactile.
    fn fingers(&mut self, window: &WebviewWindow) {
        // En haut à gauche, et assez petite pour tenir au-dessus de la barre des tâches.
        let (at, before) = (window.outer_position().ok(), window.inner_size().unwrap_or_default());
        let corner = window.current_monitor().ok().flatten().map(|monitor| *monitor.position()).unwrap_or_default();
        let _ = window.set_size(tauri::LogicalSize::new(1000, 600));
        let _ = window.set_position(corner);
        pause(700);
        self.wall(32);
        self.come();
        let sheet = |rank: u32| {
            format!(
                "!!document.querySelector('#panneau.fiche') && document.querySelector('#panneau').textContent.includes('Produit {rank} sur 32')"
            )
        };
        self.finger("au doigt : un appui ouvre la fiche", "document.querySelectorAll('.tuile')[8]", (0., 0.), |c| {
            c.tab_is(5, &sheet(9))
        });
        pause(600);
        self.finger(
            "au doigt : un balayage passe à la suivante",
            "document.querySelector('#panneau')",
            (-220., 0.),
            |c| c.tab_is(5, &sheet(10)),
        );
        self.finger("au doigt : l'appui qui suit compte", "document.querySelector('.pages button')", (0., 0.), |c| {
            c.tab_is(5, &sheet(9))
        });
        pause(600);
        self.finger(
            "au doigt : la croix ferme la fiche",
            "document.querySelector('#panneau .fermer')",
            (0., 0.),
            |c| c.tab_is(5, "document.querySelector('#voile').inert"),
        );
        pause(600);
        self.finger("au doigt : un premier appui à côté", "document.querySelector('#source')", (0., 0.), |c| {
            c.tab_is(2, "visualViewport.scale === 1")
        });
        self.finger(
            "au doigt : un second n'agrandit pas la page",
            "document.querySelector('#source')",
            (0., 0.),
            |c| {
                pause(500);
                c.tab_is(1, "visualViewport.scale === 1")
            },
        );
        self.finger("au doigt : le bouton du plein écran", "document.querySelector('#plein')", (0., 0.), |_| {
            until(8, || window.is_fullscreen().unwrap_or(false))
        });
        pause(800);
        self.finger("au doigt : le même bouton en sort", "document.querySelector('#plein')", (0., 0.), |_| {
            until(8, || !window.is_fullscreen().unwrap_or(true))
        });
        // Quoi qu'il en soit du doigt, la suite part d'une fenêtre normale.
        if window.is_fullscreen().unwrap_or(false) {
            tab(&self.app, "(document.querySelector('#plein').click(), true)");
            until(8, || !window.is_fullscreen().unwrap_or(true));
        }
        self.wall(225);
        pause(800);
        self.finger(
            "au doigt : le mur défile, sans rien ouvrir",
            "document.querySelector('#scene')",
            (0., -120.),
            |c| c.tab_is(5, "document.querySelector('#mur').scrollTop > 60 && document.querySelector('#voile').inert"),
        );
        self.picture("doigt");
        let _ = window.set_size(before);
        if let Some(at) = at {
            let _ = window.set_position(at);
        }
        pause(700);
    }

    /// L'autre écran du poste, s'il y en a un : son échelle peut être différente.
    fn second_screen(&mut self, window: &WebviewWindow) {
        let home = window.current_monitor().ok().flatten().map(|monitor| *monitor.position());
        let other = window.available_monitors().unwrap_or_default().into_iter().find(|m| Some(*m.position()) != home);
        let (Some(other), Some((x, y, ..)), Ok(size)) = (other, place(window), window.inner_size()) else {
            for what in ["la fenêtre y va", "la vue", "plein écran", "la page", "le retour", "retour au premier"] {
                self.skip(&format!("second écran : {what}"));
            }
            return;
        };
        let at = *other.position();
        let _ = window.set_position(tauri::PhysicalPosition::new(at.x + 60, at.y + 60));
        let there =
            until(5, || window.current_monitor().ok().flatten().is_some_and(|monitor| *monitor.position() == at));
        let _ = window.set_size(tauri::LogicalSize::new(1000, 640));
        pause(1000);
        self.note("second écran : la fenêtre y va", there);
        self.above("second écran");
        self.fullscreen(window, "second écran", "plein-ecran-second");
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        pause(1000);
        let _ = window.set_size(size);
        pause(700);
        self.above("de retour du second écran");
    }

    /// La page a tout l'écran. Sur Mac, ce n'est pas le plein écran du système, que
    /// `is_fullscreen` regarde : la coque le sait, et la taille le prouve.
    fn full(&self, window: &WebviewWindow) -> bool {
        if MAC { SHELL.full() == Some(KEY) } else { window.is_fullscreen().unwrap_or(false) }
    }

    fn fullscreen(&mut self, window: &WebviewWindow, what: &str, picture: &str) {
        let before = place(window);
        let button = "(document.querySelector('#plein').click(), true)";
        tab(&self.app, button);
        let screen = window.current_monitor().ok().flatten().map(|monitor| *monitor.size());
        let full = until(8, || self.full(window) && window.inner_size().ok() == screen && screen.is_some());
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
        self.desk(what);
        self.picture(picture);
        if MAC {
            // Le Dock se retire-t-il avec un peu de temps ?
            pause(5000);
            self.desk(&format!("{what}, plus tard"));
            self.picture(&format!("{picture}-apres"));
        }
        tab(&self.app, button);
        let back = until(8, || !self.full(window) && place(window) == before);
        self.note(&format!("retour ({what}) : même place exacte"), back);
        if !back {
            tracing::info!("auto | mesure | avant {before:?}, après {:?}", place(window));
        }
    }

    /// Sur Mac, ce qui décide du Dock en plein écran : au journal seulement.
    fn desk(&self, when: &str) {
        if !MAC {
            return;
        }
        let (send, receive) = mpsc::channel();
        let _ = self.app.run_on_main_thread(move || drop(send.send(vue::desk())));
        let seen = receive.recv_timeout(Duration::from_secs(3)).unwrap_or_else(|_| "sans réponse".into());
        tracing::info!("auto | mesure | plein écran ({when}) : {seen}");
    }

    /// La croix et l'épingle de l'onglet sont entières dans la barre, et un clic en leur
    /// centre est pour elles. Le reste du parcours clique par un script, qui passe à côté.
    fn intact(&mut self, when: &str) {
        let end = "(e) => Math.round(e.getBoundingClientRect().right)";
        let row = "document.querySelector('.coque-rangee')";
        for (what, button) in [("la croix", CROSS), ("l'épingle", PIN)] {
            let good = self.page_is(
                5,
                &format!(
                    "(() => {{ const end = {end}, e = {button}, b = e.getBoundingClientRect(); \
                     return b.width > 0 && end(e) <= end({row}) && end({TAB}) <= end({row}) \
                     && e.contains(document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2)); }})()"
                ),
            );
            self.note(&format!("{when} : {what} de l'onglet est entière, et se clique"), good);
        }
        let seen = format!("(() => {{ const end = {end}; return [end({row}), end({TAB}), end({CROSS})]; }})()");
        tracing::info!(
            "auto | mesure | {when} : la rangée, l'onglet et la croix finissent à {}",
            page(&self.app, &seen)
        );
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

    /// Envoie ces touches, si notre fenêtre est devant. Sinon, rien ne part, ni
    /// maintenant ni plus tard.
    fn press(&mut self, keys: &[poste::Key]) -> bool {
        if !self.away && !poste::press(self.ours, keys) {
            self.lost();
        }
        !self.away
    }

    /// Notre fenêtre doit être devant. Une seule demande : si Windows refuse, ou si une
    /// autre a pris la place depuis, quelqu'un se sert du poste.
    fn come(&mut self) {
        if !self.asked && !poste::ahead(self.ours) {
            poste::ask(self.ours);
        }
        self.asked = true;
        if !until(3, || poste::ahead(self.ours)) {
            self.lost();
        }
    }

    fn lost(&mut self) {
        if !self.away {
            self.away = true;
            tracing::warn!(
                "auto | poste | une autre fenêtre est devant : plus aucune touche ni aucun appui jusqu'à la fin"
            );
        }
    }

    /// Une vérification qui n'a de sens que devant : elle regarde le focus. Si une autre
    /// fenêtre l'a pris entre-temps, elle ne dit rien de l'app.
    fn ahead(&mut self, what: &str, look: impl FnOnce(&Self) -> bool) {
        if self.away {
            return self.skip(what);
        }
        let good = look(self);
        if !good && !poste::ahead(self.ours) {
            self.lost();
            return self.skip(what);
        }
        self.note(what, good);
    }

    fn keys(&mut self, window: &WebviewWindow) {
        use poste::touche::{CTRL, F5, F12, ONE, P, R, SHIFT, TAB, TWO, W};
        self.come();
        if !self.away {
            let _ = self.app.run_on_main_thread(|| {
                vue::focus(KEY);
            });
        }
        self.ahead("la page de l'onglet prend le focus", |c| c.tab_is(8, TAB_FOCUS));
        self.press(&[CTRL, ONE]);
        self.ahead("Ctrl+1 depuis l'onglet : le chat devant", |_| until(5, || !front()));
        self.ahead("le chat a le focus", |c| c.page_is(5, TAB_FOCUS));
        self.ahead("l'onglet recouvert est masqué, sans focus", |c| {
            c.tab_is(5, "document.hidden && !document.hasFocus()")
        });
        if !self.away {
            self.picture("chat");
        }
        self.press(&[CTRL, TWO]);
        self.ahead("Ctrl+2 depuis le chat : l'onglet devant", |c| until(5, front) && c.tab_is(5, TAB_FOCUS));
        self.press(&[CTRL, TAB]);
        self.ahead("Ctrl+Tab depuis l'onglet", |c| until(5, || !front()) && c.page_is(5, TAB_FOCUS));
        self.press(&[CTRL, SHIFT, TAB]);
        self.ahead("Ctrl+Maj+Tab depuis le chat", |c| until(5, front) && c.tab_is(5, TAB_FOCUS));

        // Tab : hors de la page vers la barre, puis retour.
        tab(&self.app, "(document.activeElement && document.activeElement.blur(), true)");
        self.press(&[SHIFT, TAB]);
        self.ahead("Maj+Tab : de la page à la barre", |c| {
            c.page_is(5, "document.hasFocus() && !!document.activeElement.closest('.coque')") && front()
        });
        self.press(&[TAB]);
        self.ahead("Tab : de la barre à la page", |c| c.tab_is(5, TAB_FOCUS));

        // Les touches du navigateur ne font rien.
        tab(&self.app, "(window.__temoin = 1)");
        for keys in [&[F5][..], &[CTRL, R], &[CTRL, P], &[F12]] {
            self.press(keys);
            pause(700);
        }
        self.ahead("F5, Ctrl+R, Ctrl+P, F12 : sans effet", |c| {
            c.tab_is(5, "window.__temoin === 1 && document.hasFocus()")
        });
        if !self.away {
            self.picture("touches");
        }

        // Réduire puis revenir : le focus revient à l'onglet. La fenêtre réduite laisse la
        // place à celle d'après : on ne le fait que si la nôtre était devant.
        if !self.away && poste::ahead(self.ours) {
            let _ = window.minimize();
            pause(1000);
            let _ = window.unminimize();
            pause(500);
            poste::ask(self.ours);
        }
        self.ahead("de retour dans la fenêtre, l'onglet retrouve le focus", |c| c.tab_is(6, TAB_FOCUS));

        self.press(&[CTRL, W]);
        self.ahead("Ctrl+W : l'onglet se ferme", |_| until(6, || !SHELL.is_loaded(KEY)));
        self.ahead("le chat reste, avec le focus", |c| window.is_visible().unwrap_or(false) && c.page_is(5, TAB_FOCUS));
        // Refermé par la touche ou non, la suite a besoin de l'onglet.
        let what = "l'onglet se rouvre par les réglages";
        if SHELL.is_loaded(KEY) {
            self.skip(what);
        } else {
            self.open_tab(what);
        }
    }
}
