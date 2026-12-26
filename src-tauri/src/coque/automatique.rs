//! Version d'essai : les erreurs de l'interface au journal, et le mode automatique que
//! la machine de GitHub joue avant que quiconque n'essaie.
//!
//! Lancée avec `ESSAI_ONGLETS_AUTO`, l'app fait seule le parcours d'une personne (démo,
//! case, onglet, touches, plein écran, fermeture), en regarde l'effet, et l'écrit au
//! journal : « auto | OK … », « auto | ÉCHEC … », ou « auto | NON JOUÉ … » pour ce que le
//! poste n'a pas permis. Elle se ferme ensuite avec le code 0, 1 s'il y a un échec, 2 si
//! rien n'échoue mais que tout n'a pas été joué.
//!
//! Elle peut tourner sur un poste qui sert. Ses touches ne partent que si notre fenêtre
//! est devant (`poste.rs`) ; à la première autre fenêtre, il n'en part plus jusqu'à la
//! fin. Avant elles, si Windows refuse le premier plan, l'app attend deux minutes qu'on
//! clique dans sa fenêtre ([`Course::come`]). Ses images ne montrent que nos pages
//! (`logs\captures`).

use std::{
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager, UserAttentionType, WebviewWindow};

use super::{SHELL, poste, vue};

const KEY: &str = "parc";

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

/// La même chose dans la page de l'onglet : vide sans onglet.
fn tab(app: &AppHandle, script: &str) -> String {
    let (send, receive) = mpsc::channel();
    let script = script.to_owned();
    let _ = app.run_on_main_thread(move || vue::ask(KEY, &script, move |value| drop(send.send(value))));
    receive.recv_timeout(Duration::from_secs(5)).unwrap_or_default()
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
    /// Les images de nos pages, à côté du journal, et combien.
    pictures: Option<PathBuf>,
    taken: u32,
}

/// La case du PARC dans les réglages, et le bouton qui l'ouvre.
const BOX: &str = "[...document.querySelectorAll('label.choice')].find((l) => l.textContent.includes('Le PARC'))?.querySelector('input')";
const OPEN: &str = "[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Ouvrir Le PARC')";
const DEMO: &str = "[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Mode démo')";
const FOCUSED: &str = "document.hasFocus()";
/// L'onglet, sa croix et son épingle dans la barre.
const TAB: &str = "document.querySelector('#coque-onglet-parc')";
const CROSS: &str = "document.querySelector('.coque button[aria-label^=\"Fermer l’onglet Le PARC\"]')";
const PIN: &str = "document.querySelector('.coque button[aria-label=\"Épingler l’onglet Le PARC\"]')";

/// Combien de temps l'app attend un clic avant les touches.
const PATIENCE: Duration = Duration::from_secs(120);
/// La phrase posée sur toute la fenêtre pendant cette attente, dans les deux pages : la
/// barre d'onglets est dans celle du chat. Le clic s'arrête là : il n'ouvre rien dessous.
const INVITE: &str = "(() => { \
     if (document.querySelector('#essai-clic')) return true; \
     const d = document.createElement('div'); d.id = 'essai-clic'; \
     d.textContent = 'Cliquez ici pour lancer l’essai du clavier. Ensuite, ne touchez plus à rien : l’app se fermera seule.'; \
     Object.assign(d.style, { position: 'fixed', inset: '0', zIndex: '2147483647', display: 'grid', placeItems: 'center', \
       padding: '32px', textAlign: 'center', font: '600 28px/1.4 system-ui, sans-serif', color: '#fff', background: '#0a111c' }); \
     for (const e of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click']) d.addEventListener(e, (x) => x.stopPropagation()); \
     document.body.append(d); return true; })()";
const INVITE_SEEN: &str = "document.querySelector('#essai-clic')?.getClientRects().length > 0";
const INVITE_GONE: &str = "(document.querySelector('#essai-clic')?.remove(), true)";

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
        Self { app: app.clone(), done: 0, failed: 0, skipped: 0, ours: 0, away: false, pictures, taken: 0 }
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
        let ask = "(document.body.dispatchEvent(new KeyboardEvent('keydown', { key: ',', ctrlKey: true, bubbles: true })), true)";
        page(&self.app, ask);
        self.page_is(10, &format!("!!({BOX})"))
    }

    /// Ouvre l'onglet par le bouton des réglages, comme une personne.
    fn open_tab(&mut self, what: &str) -> bool {
        let clicked = self.settings() && self.click(10, OPEN);
        const READY: &str = "document.readyState === 'complete' && document.querySelectorAll('.tuile').length > 5";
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
        let demo = self.click(5, DEMO)
            && self.page_is(30, "document.querySelectorAll('nav[aria-label=\"Canaux\"] .srow').length > 0");
        self.note("la démo s'affiche", demo);
        let unchecked = self.settings() && self.page_is(5, &format!("({BOX}).checked === false"));
        self.note("la case du PARC est là, décochée", unchecked);
        self.note("aucun onglet avant la case", self.page_is(1, "!document.querySelector('.coque-onglet')"));
        let on = self.click(5, BOX) && self.page_is(10, &format!("({BOX}).checked && !!({OPEN})"));
        if !self.note("la case s'allume et le bouton paraît", on) {
            self.net("case allumée", |app| {
                tauri::async_runtime::block_on(super::coque_regler(app, KEY.into(), Some(true), None, None))
            });
        }
        if !self.open_tab("l'onglet s'ouvre, sans session Tchap") {
            for what in KEYS {
                self.skip(what);
            }
            return;
        }

        // Les touches d'abord : quelqu'un vient peut-être de cliquer, et il attend.
        self.keys(&window);
        // Sans toutes ses touches, le parcours peut s'être arrêté devant le chat.
        if !front() {
            self.net("onglet remis devant", |app| super::coque_activer(app, KEY.into()));
            until(10, front);
        }

        let origin = format!("location.origin === '{}'", crate::parc::PARC.origin());
        self.note("la page est à son adresse", self.tab_is(5, &origin));
        self.outline("fenêtre", "parc");
        // La même fenêtre, dessous : la barre d'onglets est dans la page du chat.
        self.draw("parc-barre", false);
        self.intact();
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
        self.second_screen(&window);
        self.cross();
        self.close_itself();
        self.picture("fin");
    }

    /// Rouvert, l'onglet le reste : plus que le délai d'une fermeture, et qu'un signal de la
    /// vue arrivé en retard.
    fn stays(&mut self, what: &str) {
        let left = until(5, || !SHELL.is_loaded(KEY));
        self.note(&format!("{what}, il reste ouvert"), !left && front());
    }

    /// Fermé par sa croix, puis rouvert.
    fn cross(&mut self) {
        let closed = self.click(5, CROSS) && until(10, || !SHELL.is_loaded(KEY)) && self.page_is(5, &format!("!{TAB}"));
        if !self.note("la croix ferme l'onglet, et la barre ne le montre plus", closed) && SHELL.is_loaded(KEY) {
            self.net("onglet fermé", |app| super::coque_fermer(app, KEY.into()));
            until(10, || !SHELL.is_loaded(KEY));
        }
        self.open_tab("l'onglet se rouvre après la croix");
        self.stays("rouvert après la croix");
    }

    /// `window.close()` : l'onglet se ferme.
    fn close_itself(&mut self) {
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

    /// Choisit une tuile contre le haut du mur, puis une contre sa gauche : une image chacune, et au
    /// journal ce que le mur coupe de leur contour. Une mesure, pas une vérification : sans le
    /// focus de Windows, il ne se dessine pas.
    fn outline(&mut self, place: &str, picture: &str) {
        for (side, order) in [("en haut", "9 * r.top + r.left"), ("à gauche", "9 * r.left + r.top")] {
            tab(&self.app, &OUTLINE.replace("ORDRE", order));
            pause(600);
            let seen = tab(&self.app, OUTLINE_CUT);
            tracing::info!("auto | contour | {place}, {side} : {}", seen.trim_matches('"'));
            self.picture(&if side == "en haut" { picture.to_owned() } else { format!("{picture}-gauche") });
        }
        tab(&self.app, "(document.activeElement.blur(), true)");
    }

    fn fullscreen(&mut self, window: &WebviewWindow, what: &str, picture: &str) {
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
        self.outline(what, picture);
        tab(&self.app, button);
        let back = until(8, || !window.is_fullscreen().unwrap_or(true) && place(window) == before);
        self.note(&format!("retour ({what}) : même place exacte"), back);
        if !back {
            tracing::info!("auto | mesure | avant {before:?}, après {:?}", place(window));
        }
    }

    /// La croix et l'épingle de l'onglet sont entières dans la barre, et un clic en leur
    /// centre est pour elles. Le reste du parcours clique par un script, qui passe à côté.
    fn intact(&mut self) {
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
            self.note(&format!("{what} de l'onglet est entière, et se clique"), good);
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

    // ------------------------------------------------------------ les touches

    /// Envoie ces touches, si notre fenêtre est devant. Sinon, rien ne part, ni
    /// maintenant ni plus tard.
    fn press(&mut self, keys: &[poste::Key]) -> bool {
        if !self.away && !poste::press(self.ours, keys) {
            self.lost();
        }
        !self.away
    }

    /// Notre fenêtre est-elle devant une seconde de suite, dans ce délai ? Une fenêtre qui
    /// ne fait que passer ne compte pas.
    fn settles(&self, wait: Duration) -> bool {
        let mut since = None;
        until(wait.as_secs(), || {
            if !poste::ahead(self.ours) {
                since = None;
                return false;
            }
            since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(1)
        })
    }

    /// Notre fenêtre doit être devant avant la première touche. Une seule demande à Windows,
    /// qui la refuse souvent à un programme lancé par un autre ; puis la fenêtre le dit, et
    /// attend un clic. Rien ne part tant qu'il n'est pas venu.
    fn come(&mut self, window: &WebviewWindow) {
        let granted = poste::ahead(self.ours) || poste::ask(self.ours);
        if self.settles(Duration::from_secs(3)) {
            tracing::info!("auto | poste | premier plan : notre fenêtre est devant");
            return;
        }
        let why = if granted { "une autre fenêtre l'a gardé" } else { "refusé par Windows" };
        tracing::warn!("auto | poste | premier plan : {why}");
        page(&self.app, INVITE);
        let shown = tab(&self.app, INVITE) == "true" && self.tab_is(5, INVITE_SEEN);
        // Le bouton de la barre des tâches clignote : la fenêtre peut être toute cachée.
        let _ = window.request_user_attention(Some(UserAttentionType::Informational));
        tracing::warn!(
            "auto | poste | l'app attend un clic dans sa fenêtre, {} secondes au plus{}",
            PATIENCE.as_secs(),
            if shown { "" } else { ", mais la phrase ne s'affiche pas" }
        );
        let start = Instant::now();
        let came = self.settles(PATIENCE);
        let _ = window.request_user_attention(None);
        page(&self.app, INVITE_GONE);
        tab(&self.app, INVITE_GONE);
        if came {
            tracing::info!("auto | poste | notre fenêtre est devant après {} s", start.elapsed().as_secs());
        } else {
            self.away = true;
            tracing::warn!("auto | poste | aucun clic en {} secondes : aucune touche ne part", PATIENCE.as_secs());
        }
    }

    fn lost(&mut self) {
        if !self.away {
            self.away = true;
            tracing::warn!("auto | poste | une autre fenêtre est passée devant : plus aucune touche jusqu'à la fin");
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

    /// Donne le focus à la page de l'onglet, comme la barre le fait.
    fn enter(&self) {
        let _ = self.app.run_on_main_thread(|| {
            vue::focus(KEY);
        });
    }

    fn keys(&mut self, window: &WebviewWindow) {
        use poste::touche::{CTRL, F5, F12, ONE, P, R, SHIFT, TAB, TWO, W};
        let [
            focus,
            first,
            chat,
            hidden,
            second,
            next,
            previous,
            out,
            back_in,
            browser,
            close,
            remains,
            reopened,
            returned,
        ] = KEYS;
        self.come(window);
        if !self.away {
            self.enter();
        }
        self.ahead(focus, |c| c.tab_is(8, FOCUSED));
        self.press(&[CTRL, ONE]);
        self.ahead(first, |_| until(5, || !front()));
        self.ahead(chat, |c| c.page_is(5, FOCUSED));
        self.ahead(hidden, |c| c.tab_is(5, "document.hidden && !document.hasFocus()"));
        if !self.away {
            self.picture("chat");
        }
        self.press(&[CTRL, TWO]);
        self.ahead(second, |c| until(5, front) && c.tab_is(5, FOCUSED));
        self.press(&[CTRL, TAB]);
        self.ahead(next, |c| until(5, || !front()) && c.page_is(5, FOCUSED));
        self.press(&[CTRL, SHIFT, TAB]);
        self.ahead(previous, |c| until(5, front) && c.tab_is(5, FOCUSED));

        // Tab : hors de la page vers la barre, puis retour.
        tab(&self.app, "(document.activeElement && document.activeElement.blur(), true)");
        self.press(&[SHIFT, TAB]);
        self.ahead(out, |c| {
            c.page_is(5, "document.hasFocus() && !!document.activeElement.closest('.coque')") && front()
        });
        self.press(&[TAB]);
        self.ahead(back_in, |c| c.tab_is(5, FOCUSED));

        // Les touches du navigateur ne font rien.
        tab(&self.app, "(window.__temoin = 1)");
        for keys in [&[F5][..], &[CTRL, R], &[CTRL, P], &[F12]] {
            self.press(keys);
            pause(700);
        }
        self.ahead(browser, |c| c.tab_is(5, "window.__temoin === 1 && document.hasFocus()"));

        self.press(&[CTRL, W]);
        self.ahead(close, |_| until(6, || !SHELL.is_loaded(KEY)));
        self.ahead(remains, |c| window.is_visible().unwrap_or(false) && c.page_is(5, FOCUSED));
        if SHELL.is_loaded(KEY) {
            self.skip(reopened);
        } else {
            self.open_tab(reopened);
        }

        // Réduire puis revenir : le focus revient à l'onglet. La fenêtre réduite laisse la
        // place à celle d'après, et Windows peut ne pas la rendre : en dernier, donc, et
        // seulement si la nôtre était devant, avec le focus dans l'onglet.
        if !self.away && poste::ahead(self.ours) {
            self.enter();
            let there = self.tab_is(5, FOCUSED);
            let _ = window.minimize();
            pause(1000);
            let _ = window.unminimize();
            pause(500);
            let granted = poste::ahead(self.ours) || poste::ask(self.ours);
            tracing::info!(
                "auto | mesure | fenêtre réduite {} le focus dans l'onglet, retour {}",
                if there { "avec" } else { "sans" },
                if granted { "accordé" } else { "refusé par Windows" }
            );
        }
        self.ahead(returned, |c| c.tab_is(6, FOCUSED));
    }
}

/// La première tuile dans cet ordre prend le focus.
const OUTLINE: &str = "(() => { const t = [...document.querySelectorAll('#mur .tuile')]; \
    const n = (e) => { const r = e.getBoundingClientRect(); return ORDRE; }; \
    t.sort((a, b) => n(a) - n(b))[0].focus({ preventScroll: true }); return true; })()";
/// Ce que le mur coupe de son contour, en pixels, en haut et à gauche.
const OUTLINE_CUT: &str = "(() => { const t = document.activeElement, m = document.querySelector('#mur').getBoundingClientRect(); \
    if (!t.matches('.tuile')) return 'aucune tuile choisie'; \
    const s = getComputedStyle(t), r = t.getBoundingClientRect(); \
    if (s.outlineStyle === 'none') return 'pas dessiné, la fenêtre n’a pas le focus'; \
    const b = (parseFloat(s.outlineWidth) + parseFloat(s.outlineOffset)) * r.width / t.offsetWidth; \
    const [h, g] = [Math.max(m.top, 0) - r.top + b, Math.max(m.left, 0) - r.left + b].map((v) => Math.max(0, Math.round(v * 10) / 10)); \
    return h || g ? `coupé de ${h} px en haut, ${g} px à gauche` : 'entier'; })()";

/// Les quatorze vérifications des touches et du focus, dans l'ordre où elles se jouent.
const KEYS: [&str; 14] = [
    "la page de l'onglet prend le focus",
    "Ctrl+1 depuis l'onglet : le chat devant",
    "le chat a le focus",
    "l'onglet recouvert est masqué, sans focus",
    "Ctrl+2 depuis le chat : l'onglet devant",
    "Ctrl+Tab depuis l'onglet",
    "Ctrl+Maj+Tab depuis le chat",
    "Maj+Tab : de la page à la barre",
    "Tab : de la barre à la page",
    "F5, Ctrl+R, Ctrl+P, F12 : sans effet",
    "Ctrl+W : l'onglet se ferme",
    "le chat reste, avec le focus",
    "l'onglet se rouvre par les réglages",
    "de retour dans la fenêtre, l'onglet retrouve le focus",
];
