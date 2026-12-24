//! La voix du PARC : la page envoie une phrase, le moteur rend son texte.
//!
//! Prototype pour mesurer, derrière la fonction Cargo `voix`. La page ne joint
//! aucun serveur : le son passe par son canal, et le modèle est lu sur le poste,
//! au chemin que donne `voix.json`. Rien n'est écrit, ni son ni texte, et le
//! journal ne porte que des durées et des tailles.
//!
//! Un fil à part tient le modèle : il le charge à la première écoute, et le
//! libère quand l'onglet se ferme.
//!
//! Les essais ordinaires compilent ce fichier sans la fonction Cargo : un modèle factice y
//! tient la place du vrai. Seul `moteur.rs` touche la bibliothèque.

use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use super::{PARC, Product};
use crate::coque::{self, NotListening, Status};

mod moteur;

use moteur::Input;

const CONFIG: &str = "voix.json";
/// Sans ordre compris pendant ce temps, l'écoute se coupe.
const QUIET: Duration = Duration::from_secs(180);
/// Phrases en attente au plus : au-delà, on ne rattrape plus.
const WAITING: usize = 3;
/// La plus longue phrase, en échantillons.
const MOST: usize = moteur::MAX_SECONDS * moteur::RATE;
/// La même en base 64 : quatre lettres pour trois octets, deux octets par échantillon.
const LONGEST_SOUND: usize = (MOST * 2).div_ceil(3) * 4;
/// Le plus long message de la page : cette phrase, et ce qui l'entoure (genre, rang, accolades).
pub const LONGEST_MESSAGE: usize = LONGEST_SOUND + 64;
/// Les ordres eux-mêmes, en indice : ils guident le modèle vers ce qu'on attend.
const ORDERS: &str = "Zoome sur, Ouvre, Dézoome, Retour au mur, La deuxième, Fiche suivante";

/// `voix.json`, dans le dossier de configuration de l'app.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// Le dossier du modèle, sur ce poste.
    modele: PathBuf,
    /// L'empreinte SHA-256 de chaque fichier de ce dossier, en hexadécimal, par nom de fichier.
    #[serde(default)]
    empreintes: BTreeMap<String, String>,
    /// Quelques noms fréquents, en plus des ordres.
    #[serde(default)]
    indices: Vec<String>,
    /// Les secondes données au modèle pour la première lecture d'une phrase : 30, ou 13 pour
    /// aller plus vite. La seconde lecture en a toujours 30.
    #[serde(default)]
    entree: Input,
}

/// Un modèle chargé.
trait Reader {
    /// Le texte entendu, en français ; vide s'il n'y a rien. `hints` : des mots
    /// attendus, qui aident le modèle à les écrire.
    fn read(&self, sound: &[i16], hints: &str, input: Input) -> anyhow::Result<String>;
}

/// Le dossier du modèle est-il celui qu'attend `voix.json` ? Chaque fichier a son empreinte,
/// sans un fichier de plus ni de moins : CTranslate2 en lirait un autre s'il le trouvait à côté.
/// Un fichier changé entre ce contrôle et le chargement passerait.
fn intact(settings: &Settings) -> bool {
    let check = || -> anyhow::Result<bool> {
        let mut found = 0;
        for file in std::fs::read_dir(&settings.modele)? {
            let name = file?.file_name().to_string_lossy().into_owned();
            // Ceux que le système pose lui-même, comme `.DS_Store`.
            if name.starts_with('.') {
                continue;
            }
            let Some(expected) = settings.empreintes.get(&name) else { return Ok(false) };
            if !expected.eq_ignore_ascii_case(&digest(&settings.modele.join(&name))?) {
                return Ok(false);
            }
            found += 1;
        }
        Ok(found > 0 && found == settings.empreintes.len())
    };
    check().unwrap_or(false)
}

fn digest(path: &Path) -> anyhow::Result<String> {
    let (mut file, mut part, mut hash) = (super::open_plain(path)?, vec![0; 1024 * 1024], Sha256::new());
    loop {
        match file.read(&mut part)? {
            0 => return Ok(format!("{:x}", hash.finalize())),
            read => hash.update(&part[..read]),
        }
    }
}

/// Charge le modèle d'un dossier, avec ce nombre de fils de calcul.
type Load = fn(&Path, usize) -> anyhow::Result<Box<dyn Reader>>;

/// Ce que le fil du modèle voit de l'app.
trait Outside {
    fn tell(&self, detail: &Value);
    fn stop(&self, why: &str);
    /// Cette écoute est-elle encore ouverte ?
    fn listening(&self, turn: u64) -> bool;
    /// Une phrase n'attend plus ; `heard` : elle a rendu un texte.
    fn done(&self, heard: bool);
}

impl Outside for AppHandle {
    fn tell(&self, detail: &Value) {
        tell(self, detail);
    }

    fn stop(&self, why: &str) {
        coque::stop_listening(self, None, why);
    }

    fn listening(&self, turn: u64) -> bool {
        coque::listening(PARC.key) == Some(turn)
    }

    fn done(&self, heard: bool) {
        if let Some(state) = STATE.lock().unwrap().as_mut() {
            state.waiting = state.waiting.saturating_sub(1);
            state.heard |= heard;
        }
    }
}

enum Job {
    Load,
    /// `again` : les noms proches du premier texte, pour une seconde lecture.
    Phrase {
        /// L'écoute où elle a été dite : dans une autre, son texte est oublié.
        turn: u64,
        number: u64,
        sound: Vec<i16>,
        again: Option<Vec<String>>,
    },
}

struct Listening {
    jobs: Sender<Job>,
    waiting: usize,
    /// Dernier ordre compris.
    last: Instant,
    /// Le modèle a rendu un texte depuis : la page peut dire qu'elle l'a compris.
    heard: bool,
    /// Le numéro que la coque a donné à cette écoute. Une minuterie ou une coupure d'une autre
    /// ne la touche pas.
    turn: u64,
    open: bool,
    /// Le numéro que la page a donné à cette écoute.
    page: u64,
    /// Ce que la page doit savoir de la dernière coupure, tant qu'elle n'a pas rouvert.
    cut: Option<Value>,
    /// La dernière phrase, le temps d'une seconde lecture. En mémoire seulement.
    phrase: Option<(u64, Vec<i16>)>,
}

impl Listening {
    fn new(jobs: Sender<Job>) -> Self {
        let last = Instant::now();
        Self { jobs, waiting: 0, last, heard: false, turn: 0, open: false, page: 0, cut: None, phrase: None }
    }

    /// L'écoute `turn` s'ouvre.
    fn opened(&mut self, turn: u64, page: u64) {
        (self.turn, self.page, self.open) = (turn, page, true);
        (self.last, self.heard) = (Instant::now(), false);
        (self.cut, self.phrase) = (None, None);
    }

    /// Une phrase dite dans l'écoute `turn`, à lire. Refusée, si son son ne se lit pas ou si trop
    /// d'autres attendent, elle a tout de suite un texte vide : la page l'attendrait sans fin.
    /// `trop` lui dit que c'est la place qui manquait, pas l'ordre.
    fn said(&mut self, turn: u64, number: u64, sound: Option<Vec<i16>>) -> Option<Value> {
        let refused = |full: bool| Some(json!({ "etat": "texte", "rang": number, "texte": "", "trop": full }));
        let Some(sound) = sound else { return refused(false) };
        if self.waiting >= WAITING {
            return refused(true);
        }
        self.waiting += 1;
        self.phrase = Some((number, sound.clone()));
        let _ = self.jobs.send(Job::Phrase { turn, number, sound, again: None });
        None
    }

    /// La page dit qu'elle a compris un ordre. Cru une fois par texte rendu : seule, elle ne
    /// peut pas garder le micro ouvert.
    fn understood(&mut self) {
        if std::mem::take(&mut self.heard) {
            self.last = Instant::now();
        }
    }

    /// L'écoute `turn` est coupée : ce que la page doit en savoir. Gardé, car une page qui se
    /// recharge peut manquer ce qu'on lui dit. Rien si ce n'est plus elle, ou si c'est fait.
    fn silenced(&mut self, turn: u64, why: &str) -> Option<Value> {
        if self.turn != turn || !std::mem::take(&mut self.open) {
            return None;
        }
        self.phrase = None;
        self.cut = Some(json!({ "etat": "coupe", "raison": why, "ecoute": self.page }));
        self.cut.clone()
    }

    /// Le temps qu'il reste à l'écoute `turn` ; rien si ce n'est plus elle.
    fn remaining(&self, turn: u64) -> Option<Duration> {
        (self.open && self.turn == turn).then(|| left(self.last.elapsed()))
    }
}

static STATE: Mutex<Option<Listening>> = Mutex::new(None);

/// Dit quelque chose à la page (`ecoute.js`).
fn tell(app: &AppHandle, detail: &Value) {
    coque::eval(app, PARC.key, format!("window.dispatchEvent(new CustomEvent('alpaga-voix', {{ detail: {detail} }}))"));
}

fn show(app: &AppHandle, open: bool) {
    let detail = open.then(|| "micro ouvert".to_owned());
    coque::status(app, PARC.key, Status { busy: false, detail, alert: None });
}

/// Un message de la page sur l'écoute : « ouvrir » (`number` : le numéro qu'elle lui donne),
/// « fermer », « perdu » quand le micro s'arrête seul, « compris » quand un ordre a eu un
/// effet, « revenue » quand elle s'est rechargée pendant qu'elle écoutait.
pub fn listen(app: &AppHandle, number: u64, asked: &str) {
    match asked {
        "ouvrir" => {
            if let Err(why) = open(app, number) {
                tell(app, &json!({ "etat": "refus", "raison": why }));
            }
        }
        "fermer" => {
            coque::stop_listening(app, None, "demande de la page");
            show(app, false);
        }
        "perdu" => coque::stop_listening(app, None, "le micro ne répond plus"),
        "revenue" => back(app),
        "compris" => {
            if let Some(state) = STATE.lock().unwrap().as_mut() {
                state.understood();
            }
        }
        _ => {}
    }
}

/// La page est revenue, et demande pourquoi son micro s'est coupé. Comme tout ce que la coque
/// lui dit, la réponse l'attend jusqu'à la fin de son chargement.
fn back(app: &AppHandle) {
    if coque::listening(PARC.key).is_some() {
        // Rechargée sans que la coque l'ait voulu : la capture est morte, l'écoute aussi.
        coque::stop_listening(app, None, "la page s’est rechargée");
        return;
    }
    let cut = STATE.lock().unwrap().as_ref().and_then(|state| state.cut.clone());
    if let Some(cut) = cut {
        tell(app, &cut);
    }
}

fn refusal(why: NotListening) -> &'static str {
    match why {
        NotListening::MicrophoneTaken => "Un autre onglet se sert du micro\u{a0}: fermez-le avant de parler au PARC.",
        NotListening::Recording => {
            "Un message vocal s’enregistre dans le chat\u{a0}: terminez-le avant de parler au PARC."
        }
        NotListening::NotFront => "Le micro ne s’ouvre que quand Le PARC est devant.",
    }
}

fn settings(app: &AppHandle) -> Result<Settings, String> {
    let missing = || "La voix n’est pas configurée sur ce poste.".to_owned();
    let path = app.path().app_config_dir().map_err(|_| missing())?.join(CONFIG);
    let settings: Settings =
        read(&path, 16 * 1024).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).ok_or_else(missing)?;
    if settings.modele.is_absolute() && settings.modele.join("model.bin").is_file() {
        Ok(settings)
    } else {
        Err("Le modèle de reconnaissance est introuvable sur ce poste.".into())
    }
}

/// Lit un fichier du poste, s'il ne dépasse pas `most` octets : pas un de plus n'est lu.
fn read(path: &Path, most: u64) -> anyhow::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    super::open_plain(path)?.take(most + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.len() as u64 <= most, "fichier trop grand");
    Ok(bytes)
}

fn open(app: &AppHandle, page: u64) -> Result<(), String> {
    let settings = settings(app)?;
    let turn = coque::listen_to(app, PARC.key).map_err(|why| refusal(why).to_owned())?;
    // Avant de la noter : une coupure qui passe entre les deux doit avoir le dernier mot.
    show(app, true);
    {
        let mut guard = STATE.lock().unwrap();
        let state = guard.get_or_insert_with(|| {
            let (jobs, work) = channel();
            let app = app.clone();
            std::thread::spawn(move || run(&app, moteur::load, &settings, &work));
            Listening::new(jobs)
        });
        let _ = state.jobs.send(Job::Load);
        state.opened(turn, page);
    }
    // La coque a pu la couper avant que nous l'ayons notée : ce qu'elle a dit s'est alors perdu.
    if coque::listening(PARC.key) != Some(turn) {
        silenced(app, turn, "le micro s’est refermé aussitôt");
        return Ok(());
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(rest) = remaining(turn) {
            if rest.is_zero() {
                coque::stop_listening(&app, Some(turn), "trois minutes sans ordre");
                break;
            }
            tokio::time::sleep(rest).await;
        }
    });
    Ok(())
}

fn remaining(turn: u64) -> Option<Duration> {
    STATE.lock().unwrap().as_ref()?.remaining(turn)
}

fn left(quiet: Duration) -> Duration {
    QUIET.saturating_sub(quiet)
}

/// La coque a coupé le micro : la page l'apprend, et la dernière phrase s'efface.
pub fn silenced(app: &AppHandle, turn: u64, why: &str) {
    let detail = STATE.lock().unwrap().as_mut().and_then(|state| state.silenced(turn, why));
    if let Some(detail) = detail {
        show(app, false);
        tell(app, &detail);
    }
}

/// L'onglet est fermé : le fil s'arrête, et le modèle avec lui.
pub fn release() {
    STATE.lock().unwrap().take();
}

/// Une phrase de la page : du son, en base 64. Refusée si l'écoute est fermée.
pub fn phrase(app: &AppHandle, number: u64, content: &str) {
    let Some(turn) = coque::listening(PARC.key) else { return };
    let sound = decode(content);
    if sound.is_none() {
        tracing::warn!("voix : phrase refusée ({} caractères)", content.len());
    }
    let refused = STATE.lock().unwrap().as_mut().and_then(|state| state.said(turn, number, sound));
    if let Some(answer) = refused {
        tell(app, &answer);
    }
}

/// Le premier texte n'a rien donné : la page demande une seconde lecture de la
/// même phrase, avec les produits dont le nom lui ressemble (leurs rangs).
pub fn again(number: u64, content: &str, products: &[Product]) {
    let names: Vec<String> = content
        .split(',')
        .take(16)
        .filter_map(|rank| products.get(rank.parse::<usize>().ok()?).map(|product| product.nom.clone()))
        .collect();
    let mut guard = STATE.lock().unwrap();
    let Some(state) = guard.as_mut() else { return };
    let Some((_, sound)) = state.phrase.take_if(|(last, _)| *last == number) else { return };
    state.waiting += 1;
    let _ = state.jobs.send(Job::Phrase { turn: state.turn, number, sound, again: Some(names) });
}

/// Le fil du modèle.
fn run(app: &impl Outside, load: Load, settings: &Settings, work: &Receiver<Job>) {
    // Une phrase abandonnée n'attend plus non plus : sinon, les suivantes seraient refusées.
    let refuse = |job: &Job, why: &str, reason: &str| {
        app.stop(why);
        app.tell(&json!({ "etat": "refus", "raison": reason }));
        if let Job::Phrase { .. } = job {
            app.done(false);
        }
    };
    let mut engine: Option<Box<dyn Reader>> = None;
    while let Ok(job) = work.recv() {
        if engine.is_none() {
            let started = Instant::now();
            if !intact(settings) {
                tracing::warn!("voix : empreinte différente");
                refuse(&job, "modèle refusé", "Le modèle de reconnaissance de ce poste n’est pas celui attendu.");
                continue;
            }
            let checked = started.elapsed().as_millis();
            // Les cœurs rapides suffisent ; en prendre plus ralentit le calcul.
            let threads = std::thread::available_parallelism().map_or(4, usize::from).min(6);
            match load(&settings.modele, threads) {
                Ok(loaded) => engine = Some(loaded),
                Err(_) => {
                    tracing::warn!("voix : modèle non chargé");
                    refuse(&job, "modèle illisible", "Le modèle de reconnaissance n’a pas pu être chargé.");
                    continue;
                }
            }
            tracing::info!("voix : modèle chargé en {} ms, dont {checked} de contrôle", started.elapsed().as_millis());
        }
        let Some(engine) = &engine else { continue };
        let Job::Phrase { turn, number, sound, again } = job else {
            app.tell(&json!({ "etat": "pret" }));
            continue;
        };
        let started = Instant::now();
        let second = again.is_some();
        let names = again.unwrap_or_else(|| settings.indices.clone());
        // L'entrée courte perd des phrases : la seconde lecture est là pour les rattraper.
        let input = if second { Input::Full } else { settings.entree };
        let text = engine.read(&sound, &format!("{ORDERS}, {}", names.join(", ")), input).unwrap_or_default();
        tracing::info!(
            "voix : phrase de {:.1} s lue en {} ms, entrée de {} s, {} caractères{}",
            sound.len() as f32 / moteur::RATE as f32,
            started.elapsed().as_millis(),
            input.seconds(),
            text.chars().count(),
            if second { " (seconde lecture)" } else { "" },
        );
        let listening = app.listening(turn);
        app.done(listening && !text.trim().is_empty());
        // Coupé entre-temps, même rouvert depuis : le texte est oublié.
        if listening {
            app.tell(&json!({ "etat": "texte", "rang": number, "texte": text, "seconde": second }));
        }
    }
    tracing::info!("voix : modèle libéré");
}

/// Le son d'un message : de la base 64, des échantillons de 16 bits. Borné : pas
/// plus long qu'une phrase, pas plus court qu'un mot.
fn decode(content: &str) -> Option<Vec<i16>> {
    if content.len() > LONGEST_SOUND {
        return None;
    }
    let mut bytes = Vec::with_capacity(content.len() * 3 / 4);
    let (mut held, mut bits) = (0u32, 0);
    for letter in content.trim_end_matches('=').bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = (held << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    let sound: Vec<i16> = bytes.as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)).collect();
    (moteur::RATE / 10..=MOST).contains(&sound.len()).then_some(sound)
}

#[cfg(test)]
mod tests {
    use std::{
        cell::{Cell, RefCell},
        sync::atomic::{AtomicUsize, Ordering},
    };

    use super::*;
    use crate::{
        coque::{
            declaration::Integration,
            regles::{Generated, Rules},
        },
        parc::{DATA, PHRASE, declared},
    };

    /// Une page factice : ce qu'on lui a dit, et son écoute, s'il y en a une.
    #[derive(Default)]
    struct Listener {
        told: RefCell<Vec<Value>>,
        stopped: RefCell<Vec<String>>,
        done: RefCell<Vec<bool>>,
        open: Cell<Option<u64>>,
    }

    impl Outside for Listener {
        fn tell(&self, detail: &Value) {
            self.told.borrow_mut().push(detail.clone());
        }
        fn stop(&self, why: &str) {
            self.stopped.borrow_mut().push(why.to_owned());
            self.open.set(None);
        }
        fn listening(&self, turn: u64) -> bool {
            self.open.get() == Some(turn)
        }
        fn done(&self, heard: bool) {
            self.done.borrow_mut().push(heard);
        }
    }

    /// Un modèle factice : il rend la longueur du son, les secondes de son entrée, et ses indices.
    struct Parrot;

    impl Reader for Parrot {
        fn read(&self, sound: &[i16], hints: &str, input: Input) -> anyhow::Result<String> {
            Ok(format!("{} {} {hints}", sound.len(), input.seconds()))
        }
    }

    /// Le fil du modèle, du premier travail au dernier, avec un modèle factice ou absent.
    fn worked(listener: &Listener, load: Load, jobs: Vec<Job>) {
        worked_with(listener, load, jobs, Input::Full);
    }

    fn worked_with(listener: &Listener, load: Load, jobs: Vec<Job>, entree: Input) {
        let (send, work) = channel();
        jobs.into_iter().for_each(|job| send.send(job).unwrap());
        drop(send);
        let folder = Folder::new();
        run(listener, load, &Settings { entree, ..folder.settings() }, &work);
    }

    /// Un dossier de modèle, avec deux fichiers.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let name = format!("alpaga-voix-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("model.bin"), "abc").unwrap();
            std::fs::write(folder.join("config.json"), "").unwrap();
            Self(folder)
        }

        fn settings(&self) -> Settings {
            let prints = [
                ("model.bin", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
                ("config.json", "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855"),
            ];
            let empreintes = prints.map(|(name, print)| (name.to_owned(), print.to_owned())).into();
            Settings { modele: self.0.clone(), empreintes, indices: vec!["Galet".into()], entree: Input::Full }
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Le dossier du modèle est celui de `voix.json`, ou il est refusé : un fichier changé, en
    /// plus, en moins, ou sans empreinte.
    #[test]
    fn le_modele_est_celui_attendu() {
        let folder = Folder::new();
        let good = folder.settings();
        assert!(intact(&good));
        std::fs::write(folder.0.join(".DS_Store"), "x").unwrap();
        assert!(intact(&good));

        assert!(!intact(&Settings { empreintes: BTreeMap::new(), ..good.clone() }));
        let mut fewer = good.clone();
        fewer.empreintes.remove("config.json");
        assert!(!intact(&fewer));
        let mut more = good.clone();
        more.empreintes.insert("tokenizer.json".into(), more.empreintes["config.json"].clone());
        assert!(!intact(&more));
        assert!(!intact(&Settings { modele: folder.0.join("absent"), ..good.clone() }));

        std::fs::write(folder.0.join("vocabulary.json"), "").unwrap();
        assert!(!intact(&good));
        std::fs::remove_file(folder.0.join("vocabulary.json")).unwrap();
        std::fs::write(folder.0.join("model.bin"), "abd").unwrap();
        assert!(!intact(&good));
    }

    /// Un autre modèle n'est jamais chargé : le micro se coupe, et la page dit pourquoi.
    #[test]
    fn un_autre_modele_n_est_pas_charge() {
        let folder = Folder::new();
        std::fs::write(folder.0.join("model.bin"), "autre").unwrap();
        let page = Listener { open: Cell::new(Some(1)), ..Listener::default() };
        let (send, work) = channel();
        send.send(Job::Load).unwrap();
        send.send(Job::Phrase { turn: 1, number: 1, sound: vec![0; 3], again: None }).unwrap();
        drop(send);
        run(&page, |_, _| panic!("chargé"), &folder.settings(), &work);
        assert_eq!(*page.stopped.borrow(), ["modèle refusé"; 2]);
        assert_eq!(*page.done.borrow(), [false]);
        assert!(page.told.borrow()[0]["raison"].as_str().unwrap().contains("pas celui attendu"));
    }

    /// Une phrase ressort en texte, avec les ordres et les noms du poste pour indices ; relue,
    /// avec les noms proches. Un texte arrivé micro coupé, même rouvert depuis, est oublié.
    #[test]
    fn une_phrase_ressort_en_texte() {
        let load: Load = |folder, threads| {
            assert!(folder.join("model.bin").is_file() && (1..=6).contains(&threads));
            Ok(Box::new(Parrot))
        };
        let phrases = || {
            vec![
                Job::Load,
                Job::Phrase { turn: 4, number: 7, sound: vec![0; 3], again: None },
                Job::Phrase { turn: 4, number: 7, sound: vec![0; 3], again: Some(vec!["Gué".into(), "Meule".into()]) },
            ]
        };
        let page = Listener { open: Cell::new(Some(4)), ..Listener::default() };
        worked(&page, load, phrases());
        assert_eq!(
            *page.told.borrow(),
            [
                json!({ "etat": "pret" }),
                json!({ "etat": "texte", "rang": 7, "texte": format!("3 30 {ORDERS}, Galet"), "seconde": false }),
                json!({ "etat": "texte", "rang": 7, "texte": format!("3 30 {ORDERS}, Gué, Meule"), "seconde": true }),
            ]
        );
        assert_eq!((page.done.borrow().as_slice(), page.stopped.borrow().len()), ([true; 2].as_slice(), 0));

        for open in [None, Some(5)] {
            let closed = Listener { open: Cell::new(open), ..Listener::default() };
            worked(&closed, load, phrases());
            assert_eq!((closed.told.borrow().len(), closed.done.borrow().as_slice()), (1, [false; 2].as_slice()));
        }
    }

    /// L'entrée courte ne vaut que pour la première lecture : la seconde garde trente secondes.
    #[test]
    fn la_seconde_lecture_a_toujours_l_entree_entiere() {
        for (entree, first) in [(Input::Full, "3 30 "), (Input::Short, "3 13 ")] {
            let page = Listener { open: Cell::new(Some(1)), ..Listener::default() };
            let phrase = |again| Job::Phrase { turn: 1, number: 1, sound: vec![0; 3], again };
            // Une troisième phrase, après : le réglage n'a pas bougé.
            let jobs = vec![phrase(None), phrase(Some(vec!["Gué".into()])), phrase(None)];
            worked_with(&page, |_, _| Ok(Box::new(Parrot)), jobs, entree);
            let texts: Vec<String> =
                page.told.borrow().iter().map(|told| told["texte"].as_str().unwrap().to_owned()).collect();
            assert_eq!(texts.len(), 3);
            assert!(texts[0].starts_with(first) && texts[1].starts_with("3 30 ") && texts[2] == texts[0], "{texts:?}");
        }
    }

    /// Un modèle illisible coupe le micro, puis le dit ; la fois d'après, il est relu. Une phrase
    /// qui l'attendait n'attend plus.
    #[test]
    fn un_modele_illisible_coupe_le_micro() {
        let page = Listener { open: Cell::new(Some(1)), ..Listener::default() };
        let phrase = Job::Phrase { turn: 1, number: 1, sound: vec![0; 3], again: None };
        worked(&page, |_, _| anyhow::bail!("absent"), vec![Job::Load, phrase]);
        assert_eq!(*page.stopped.borrow(), ["modèle illisible"; 2]);
        assert_eq!(*page.done.borrow(), [false]);
        assert!(page.told.borrow().iter().all(|told| told["etat"] == "refus") && page.told.borrow().len() == 2);
    }

    /// Le son d'un message : borné, et rien d'autre que de la base 64.
    #[test]
    fn le_son_est_borne() {
        // « AAEC » : trois octets, 0, 1, 2.
        let quarter = "AAECAAECAAEC".repeat(400);
        let sound = decode(&quarter).unwrap();
        assert_eq!(sound.len(), 400 * 9 / 2);
        assert_eq!(sound[..3], [0x0100, 0x0002, 0x0201]);
        for content in ["", "AAEC", "pas de la base 64 !"] {
            assert!(decode(content).is_none(), "{content}");
        }
        let second = "AAAA".repeat(16_000 * 2 / 3);
        assert!(decode(&second.repeat(12)).is_some() && decode(&second.repeat(14)).is_none());
    }

    /// La plus longue phrase permise passe le canal de la coque, même avec le plus grand rang.
    /// Un peu plus de son, et la coque la refuse sans la lire. La page ne reçoit alors pas de
    /// réponse : elle coupe donc ses phrases bien avant.
    #[test]
    fn la_plus_longue_phrase_passe_le_canal() {
        const HEARD: Integration = declared(true);
        let rules = Rules::new(&HEARD, Vec::new(), None, vec![Generated { path: DATA, body: Vec::new() }]).unwrap();
        let page = format!("{}/index.html", HEARD.origin());
        let message = |sound: &str| {
            let body = json!({ "genre": PHRASE, "rang": u64::MAX, "contenu": sound }).to_string();
            rules.message(&page, &body)
        };
        // 416 000 octets de son : 138 666 groupes de trois, et deux octets de reste.
        let longest = format!("{}AAA=", "AAAA".repeat(MOST * 2 / 3));
        assert_eq!((longest.len(), LONGEST_SOUND, LONGEST_MESSAGE), (554_668, 554_668, 554_732));
        let heard = message(&longest).unwrap();
        assert_eq!(decode(&heard.contenu).unwrap().len(), MOST);
        assert_eq!(message(&"AAAA".repeat(MOST * 2 / 3 + 20)), None);
        let cut = include_str!("phrases.js").split_once("PHRASE_MAX = ").unwrap().1.split_once(';').unwrap().0;
        assert!(cut.parse::<usize>().unwrap() + 2 < moteur::MAX_SECONDS);
    }

    /// Une phrase refusée a toujours une réponse, et ne prend la place d'aucune autre.
    #[test]
    fn une_phrase_refusee_a_une_reponse() {
        let (jobs, work) = channel();
        let mut state = Listening::new(jobs);
        let sound = || Some(vec![1; moteur::RATE]);
        let empty =
            |number: u64, full: bool| Some(json!({ "etat": "texte", "rang": number, "texte": "", "trop": full }));
        assert_eq!(state.said(1, 1, decode("ce n'est pas du son")), empty(1, false));
        assert_eq!((state.waiting, state.phrase.is_none()), (0, true));
        for number in 2..5 {
            assert_eq!(state.said(1, number, sound()), None);
        }
        assert_eq!(state.said(1, 5, sound()), empty(5, true));
        // La dernière acceptée reste celle d'une seconde lecture.
        assert_eq!((state.waiting, state.phrase.as_ref().map(|(number, _)| *number)), (WAITING, Some(4)));
        assert_eq!(work.try_iter().count(), WAITING);
    }

    /// Trois minutes sans ordre compris, pas une de plus.
    #[test]
    fn trois_minutes_sans_ordre_coupent() {
        assert_eq!(left(Duration::ZERO), QUIET);
        assert_eq!(left(Duration::from_secs(179)), Duration::from_secs(1));
        assert!(left(Duration::from_secs(180)).is_zero() && left(Duration::from_secs(999)).is_zero());
        // Une écoute fermée, ou rouverte depuis, n'a plus de minuterie.
        assert_eq!(remaining(u64::MAX), None);
    }

    /// La raison d'une coupure reste à dire tant que la page n'a pas rouvert, avec le numéro
    /// de l'écoute coupée : une page rechargée la redemande, et ne la prend pas pour une autre.
    #[test]
    fn la_raison_d_une_coupure_attend_la_page() {
        let mut state = Listening::new(channel().0);
        state.opened(1, 41);
        state.phrase = Some((1, vec![0]));
        let told = state.silenced(1, "trois minutes sans ordre").unwrap();
        assert_eq!(told, json!({ "etat": "coupe", "raison": "trois minutes sans ordre", "ecoute": 41 }));
        assert!(state.phrase.is_none() && state.cut == Some(told));
        // Dite une fois.
        assert_eq!(state.silenced(1, "autre"), None);
        state.opened(2, 42);
        assert!(state.cut.is_none());
        assert_eq!(state.silenced(2, "le micro ne répond plus").unwrap()["ecoute"], 42);
    }

    /// Une coupure qui se termine alors que la personne a déjà rouvert ne touche pas la
    /// nouvelle écoute : sa minuterie tient toujours.
    #[test]
    fn une_coupure_ne_touche_pas_l_ecoute_suivante() {
        let mut state = Listening::new(channel().0);
        state.opened(1, 41);
        assert!(state.remaining(1).is_some());
        state.opened(2, 42);
        assert_eq!(state.silenced(1, "demande de la page"), None);
        assert!(state.remaining(1).is_none() && state.remaining(2).is_some() && state.cut.is_none());
        state.silenced(2, "demande de la page").unwrap();
        assert!(state.remaining(2).is_none());
    }

    /// Dire « compris » ne prolonge l'écoute qu'une fois par texte rendu par le modèle.
    #[test]
    fn la_page_seule_ne_prolonge_pas_l_ecoute() {
        let mut state = Listening::new(channel().0);
        state.opened(1, 1);
        let start = state.last;
        state.understood();
        assert_eq!(state.last, start);
        state.heard = true;
        std::thread::sleep(Duration::from_millis(2));
        state.understood();
        let after = state.last;
        assert!(after > start);
        std::thread::sleep(Duration::from_millis(2));
        state.understood();
        assert_eq!(state.last, after);
        // Un texte d'une écoute ne sert pas à la suivante.
        state.heard = true;
        state.opened(2, 2);
        let start = state.last;
        std::thread::sleep(Duration::from_millis(2));
        state.understood();
        assert_eq!(state.last, start);
    }

    /// Un fichier du poste se lit entier, ou pas du tout.
    #[test]
    fn un_fichier_trop_grand_n_est_pas_lu() {
        let path = std::env::temp_dir().join(format!("alpaga-voix-borne-{}", std::process::id()));
        std::fs::write(&path, [7; 10]).unwrap();
        assert_eq!(read(&path, 10).unwrap(), [7; 10]);
        assert!(read(&path, 9).is_err());
        std::fs::remove_file(&path).unwrap();
        assert!(read(&path, 10).is_err());
    }

    /// Les licences livrées avec le modèle nomment chaque paquet que la voix ajoute, à la
    /// version du verrou. Seulement avec elle : une montée de dépendances de l'app éteinte ne
    /// casse pas ses essais, et `voix.yml` la voit chaque semaine.
    #[cfg(feature = "voix")]
    #[test]
    fn les_licences_suivent_le_verrou() {
        let licences = include_str!("voix/licences-tierces.txt");
        let lock = include_str!("../../Cargo.lock");
        for name in [
            "anstyle",
            "clap",
            "clap_builder",
            "clap_lex",
            "codespan-reporting",
            "ct2rs-sys",
            "cxx",
            "cxx-build",
            "cxxbridge-cmd",
            "cxxbridge-flags",
            "cxxbridge-macro",
            "link-cplusplus",
            "scratch",
            "termcolor",
            "unicode-width",
        ] {
            let version = lock.split(&format!("name = \"{name}\"\nversion = \"")).nth(1).unwrap();
            let version = version.split('"').next().unwrap();
            assert!(licences.contains(&format!("\n{name} {version} — ")), "{name} {version}");
        }
    }

    /// Les refus se disent en clair, et `voix.json` ne porte que ce qu'on attend.
    #[test]
    fn la_configuration_et_les_refus() {
        assert!(refusal(NotListening::MicrophoneTaken).contains("fermez-le"));
        assert!(refusal(NotListening::NotFront).contains("devant"));
        assert!(refusal(NotListening::Recording).contains("message vocal"));
        let read = |text: &str| serde_json::from_str::<Settings>(text);
        assert_eq!(read(r#"{"modele":"/x","indices":["Galet"]}"#).unwrap().indices, ["Galet"]);
        assert!(read("{}").is_err() && read(r#"{"modele":"/x","serveur":"y"}"#).is_err());
    }

    /// L'entrée du modèle : 30 secondes, ou 13. Toute autre valeur refuse le fichier entier.
    #[test]
    fn l_entree_se_regle_a_treize_ou_trente() {
        let read = |value: &str| serde_json::from_str::<Settings>(&format!(r#"{{"modele":"/x"{value}}}"#));
        assert_eq!(read("").unwrap().entree, Input::Full);
        assert_eq!(read(r#","entree":30"#).unwrap().entree, Input::Full);
        assert_eq!(read(r#","entree":13"#).unwrap().entree, Input::Short);
        for other in ["0", "14", "20", "-13", "13.0", "\"13\"", "null", "[13]"] {
            assert!(read(&format!(r#","entree":{other}"#)).is_err(), "{other}");
        }
    }

    /// L'app d'essai avec la voix, pour Windows, vit à côté d'Alpaga et de l'autre version d'essai
    /// sans rien leur prendre. Son programme a son nom : l'installateur ferme celui qui porte le même.
    #[test]
    fn l_app_d_essai_windows_ne_partage_rien() {
        let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        let voice = read(include_str!("../../tauri.essai-voix.conf.json"));
        for other in [read(include_str!("../../tauri.conf.json")), read(include_str!("../../tauri.essai.conf.json"))] {
            for name in ["productName", "identifier"] {
                assert_ne!(voice[name], other[name], "{name}");
            }
            // `identite::TRIAL` compare les longueurs.
            assert_ne!(voice["identifier"].as_str().unwrap().len(), other["identifier"].as_str().unwrap().len());
        }
        assert_eq!(voice["mainBinaryName"], "alpaga-essai-voix");
        assert_eq!(voice["plugins"]["deep-link"]["desktop"]["schemes"], json!([voice["identifier"]]));
        assert_eq!(
            (&voice["bundle"]["targets"], &voice["bundle"]["createUpdaterArtifacts"]),
            (&json!(["nsis"]), &json!(false))
        );
        // Le crochet de l'installateur ne connaît que les mises à jour, et `alpaga.exe`.
        assert_eq!(voice["bundle"]["windows"]["nsis"], json!({ "installMode": "currentUser", "installerHooks": null }));
    }
}
