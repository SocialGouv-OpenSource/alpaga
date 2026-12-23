//! La voix du PARC : la page envoie une phrase, le moteur rend son texte.
//!
//! Prototype pour mesurer, derrière la fonction Cargo `voix`. La page ne joint
//! aucun serveur : le son passe par son canal, et le modèle est lu sur le poste,
//! au chemin que donne `voix.json`. Rien n'est écrit, ni son ni texte, et le
//! journal ne porte que des durées et des tailles.
//!
//! Un fil à part tient le modèle : il le charge à la première écoute, et le
//! libère quand l'onglet se ferme.

use std::{
    path::PathBuf,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::{PARC, Product};
use crate::coque::{self, NotListening, Status};

mod moteur;

const CONFIG: &str = "voix.json";
/// Sans ordre compris pendant ce temps, l'écoute se coupe.
const QUIET: Duration = Duration::from_secs(180);
/// Phrases en attente au plus : au-delà, on ne rattrape plus.
const WAITING: usize = 3;
/// Les ordres eux-mêmes, en indice : ils guident le modèle vers ce qu'on attend.
const ORDERS: &str = "Zoome sur, Ouvre, Dézoome, Retour au mur, La deuxième, Fiche suivante";

/// `voix.json`, dans le dossier de configuration de l'app.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// Le dossier du modèle, sur ce poste.
    modele: PathBuf,
    /// Quelques noms fréquents, en plus des ordres.
    #[serde(default)]
    indices: Vec<String>,
}

enum Job {
    Load,
    /// `again` : les noms proches du premier texte, pour une seconde lecture.
    Phrase {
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
    /// Change à chaque ouverture : une vieille minuterie ne coupe pas la suivante.
    session: u64,
    /// Le numéro que la page a donné à cette écoute.
    page: u64,
    /// Ce que la page doit savoir de la dernière coupure, tant qu'elle n'a pas rouvert.
    cut: Option<Value>,
    /// La dernière phrase, le temps d'une seconde lecture. En mémoire seulement.
    phrase: Option<(u64, Vec<i16>)>,
}

impl Listening {
    /// Une écoute s'ouvre. Rend sa session.
    fn opened(&mut self, page: u64) -> u64 {
        self.last = Instant::now();
        self.session += 1;
        self.page = page;
        self.cut = None;
        self.session
    }

    /// L'écoute est coupée : ce que la page doit en savoir. Gardé, car une page qui se
    /// recharge peut manquer ce qu'on lui dit.
    fn silenced(&mut self, why: &str) -> Value {
        self.session += 1;
        self.phrase = None;
        let detail = json!({ "etat": "coupe", "raison": why, "ecoute": self.page });
        self.cut = Some(detail.clone());
        detail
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
            coque::stop_listening(app, "demande de la page");
            show(app, false);
        }
        "perdu" => coque::stop_listening(app, "le micro ne répond plus"),
        "revenue" => back(app),
        "compris" => {
            if let Some(state) = STATE.lock().unwrap().as_mut() {
                state.last = Instant::now();
            }
        }
        _ => {}
    }
}

/// La page est revenue, et demande pourquoi son micro s'est coupé. Elle est prête bien avant
/// la fin de son chargement : ce qui l'attendait part tout de suite.
fn back(app: &AppHandle) {
    coque::page_ready(app, PARC.key);
    if coque::listening() == Some(PARC.key) {
        // Rechargée sans que la coque l'ait voulu : la capture est morte, l'écoute aussi.
        coque::stop_listening(app, "la page s’est rechargée");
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
        NotListening::NotFront => "Le micro ne s’ouvre que quand Le PARC est devant.",
    }
}

fn settings(app: &AppHandle) -> Result<Settings, String> {
    let missing = || "La voix n’est pas configurée sur ce poste.".to_owned();
    let path = app.path().app_config_dir().map_err(|_| missing())?.join(CONFIG);
    let settings: Settings = std::fs::read(path)
        .ok()
        .filter(|bytes| bytes.len() < 16 * 1024)
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or_else(missing)?;
    if settings.modele.is_absolute() && settings.modele.join("model.bin").is_file() {
        Ok(settings)
    } else {
        Err("Le modèle de reconnaissance est introuvable sur ce poste.".into())
    }
}

fn open(app: &AppHandle, page: u64) -> Result<(), String> {
    let settings = settings(app)?;
    coque::listen_to(PARC.key).map_err(|why| refusal(why).to_owned())?;
    let session = {
        let mut guard = STATE.lock().unwrap();
        let state = guard.get_or_insert_with(|| {
            let (jobs, work) = channel();
            let app = app.clone();
            std::thread::spawn(move || run(&app, &settings, &work));
            Listening { jobs, waiting: 0, last: Instant::now(), session: 0, page: 0, cut: None, phrase: None }
        });
        let _ = state.jobs.send(Job::Load);
        state.opened(page)
    };
    show(app, true);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(rest) = remaining(session) {
            if rest.is_zero() {
                coque::stop_listening(&app, "trois minutes sans ordre");
                break;
            }
            tokio::time::sleep(rest).await;
        }
    });
    Ok(())
}

/// Le temps qu'il reste à cette écoute ; rien si elle n'est plus la bonne.
fn remaining(session: u64) -> Option<Duration> {
    let guard = STATE.lock().unwrap();
    let state = guard.as_ref().filter(|state| state.session == session)?;
    Some(left(state.last.elapsed()))
}

fn left(quiet: Duration) -> Duration {
    QUIET.saturating_sub(quiet)
}

/// La coque a coupé le micro : la page l'apprend, et la dernière phrase s'efface.
pub fn silenced(app: &AppHandle, why: &str) {
    let detail = STATE.lock().unwrap().as_mut().map(|state| state.silenced(why));
    show(app, false);
    if let Some(detail) = detail {
        tell(app, &detail);
    }
}

/// L'onglet est fermé : le fil s'arrête, et le modèle avec lui.
pub fn release() {
    STATE.lock().unwrap().take();
}

/// Une phrase de la page : du son, en base 64. Refusée si l'écoute est fermée.
pub fn phrase(app: &AppHandle, number: u64, content: &str) {
    if coque::listening() != Some(PARC.key) {
        return;
    }
    let Some(sound) = decode(content) else {
        tracing::warn!("voix : phrase refusée ({} caractères)", content.len());
        return;
    };
    let mut guard = STATE.lock().unwrap();
    let Some(state) = guard.as_mut() else { return };
    if state.waiting >= WAITING {
        drop(guard);
        tell(app, &json!({ "etat": "texte", "rang": number, "texte": "" }));
        return;
    }
    state.waiting += 1;
    state.phrase = Some((number, sound.clone()));
    let _ = state.jobs.send(Job::Phrase { number, sound, again: None });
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
    let _ = state.jobs.send(Job::Phrase { number, sound, again: Some(names) });
}

/// Le fil du modèle.
fn run(app: &AppHandle, settings: &Settings, work: &Receiver<Job>) {
    let mut engine: Option<moteur::Engine> = None;
    while let Ok(job) = work.recv() {
        if engine.is_none() {
            let started = Instant::now();
            // Les cœurs rapides suffisent ; en prendre plus ralentit le calcul.
            let threads = std::thread::available_parallelism().map_or(4, usize::from).min(6);
            match moteur::Engine::load(&settings.modele, threads) {
                Ok(loaded) => engine = Some(loaded),
                Err(_) => {
                    tracing::warn!("voix : modèle non chargé");
                    coque::stop_listening(app, "modèle illisible");
                    tell(
                        app,
                        &json!({ "etat": "refus", "raison": "Le modèle de reconnaissance n’a pas pu être chargé." }),
                    );
                    continue;
                }
            }
            tracing::info!("voix : modèle chargé en {} ms", started.elapsed().as_millis());
        }
        let Some(engine) = &engine else { continue };
        let Job::Phrase { number, sound, again } = job else {
            tell(app, &json!({ "etat": "pret" }));
            continue;
        };
        let started = Instant::now();
        let second = again.is_some();
        let names = again.unwrap_or_else(|| settings.indices.clone());
        let text = engine.transcribe(&sound, &format!("{ORDERS}, {}", names.join(", "))).unwrap_or_default();
        tracing::info!(
            "voix : phrase de {:.1} s lue en {} ms, {} caractères{}",
            sound.len() as f32 / moteur::RATE as f32,
            started.elapsed().as_millis(),
            text.chars().count(),
            if second { " (seconde lecture)" } else { "" },
        );
        if let Some(state) = STATE.lock().unwrap().as_mut() {
            state.waiting = state.waiting.saturating_sub(1);
        }
        // Coupé entre-temps : le texte est oublié.
        if coque::listening() == Some(PARC.key) {
            tell(app, &json!({ "etat": "texte", "rang": number, "texte": text, "seconde": second }));
        }
    }
    tracing::info!("voix : modèle libéré");
}

/// Le son d'un message : de la base 64, des échantillons de 16 bits. Borné : pas
/// plus long qu'une phrase, pas plus court qu'un mot.
fn decode(content: &str) -> Option<Vec<i16>> {
    let most = moteur::MAX_SECONDS * moteur::RATE;
    if content.len() > most * 2 * 4 / 3 + 4 {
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
    (moteur::RATE / 10..=most).contains(&sound.len()).then_some(sound)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let (jobs, _work) = channel();
        let mut state =
            Listening { jobs, waiting: 0, last: Instant::now(), session: 0, page: 0, cut: None, phrase: None };
        let first = state.opened(41);
        state.phrase = Some((1, vec![0]));
        let told = state.silenced("trois minutes sans ordre");
        assert_eq!(told, json!({ "etat": "coupe", "raison": "trois minutes sans ordre", "ecoute": 41 }));
        assert!(state.phrase.is_none() && state.session > first && state.cut == Some(told));
        assert!(state.opened(42) > first && state.cut.is_none());
        assert_eq!(state.silenced("le micro ne répond plus")["ecoute"], 42);
    }

    /// Les refus se disent en clair, et `voix.json` ne porte que ce qu'on attend.
    #[test]
    fn la_configuration_et_les_refus() {
        assert!(refusal(NotListening::MicrophoneTaken).contains("fermez-le"));
        assert!(refusal(NotListening::NotFront).contains("devant"));
        let read = |text: &str| serde_json::from_str::<Settings>(text);
        assert_eq!(read(r#"{"modele":"/x","indices":["Phare"]}"#).unwrap().indices, ["Phare"]);
        assert!(read("{}").is_err() && read(r#"{"modele":"/x","serveur":"y"}"#).is_err());
    }
}
