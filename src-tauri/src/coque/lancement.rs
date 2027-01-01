//! L'onglet qui s'ouvre seul au lancement, en plein écran, si le poste le demande.
//!
//! Pour un écran que personne ne tient : après un redémarrage, sa page revient sans un
//! clic. Le poste le demande dans `integrations.json` (`reglage.rs`),
//! lu ici une fois par lancement ; aucune case ne le propose.
//!
//! - **Jamais devant un compte.** On attend que le chat sache s'il a une session. Son premier
//!   état connu décide pour tout le lancement : il n'y a personne, et c'est sûr, la page
//!   s'ouvre ; sinon, elle ne s'ouvrira pas. L'écran de secours compte pour une attente :
//!   il pose d'abord sa question.
//! - **Un compte s'ouvre ensuite** : le chat repasse devant, une fois.
//! - **Une fois** : fermée ou quittée, la page ne revient pas d'elle-même.
//! - **Quelqu'un est déjà là** : une connexion commencée ou un onglet ouvert avant elle, et
//!   elle ne s'ouvre plus. Le mode démo, lui, ne se dit pas au moteur.
//! - **Chaque refus se lit dans le journal**, avec sa raison.
//! - **Le plein écran se propose, la page le demande** par son message habituel
//!   ([`super::offer_fullscreen`]). Une page qui ne s'est pas chargée, ou dont le script est
//!   en panne, ne demande rien : on n'est jamais en plein écran devant une page qui ne sait
//!   pas en sortir.

use std::{
    sync::{Arc, Mutex, Once},
    time::Duration,
};

use tauri::{AppHandle, Listener, Manager};

use super::{AVAILABLE, SESSION, SHELL, act_or_show, emit, registre, reglage, restore, show_chat};
use crate::{matrix::MatrixService, model::SessionState};

/// Le moteur retient l'état de la session, puis l'annonce. Lu entre les deux, « personne »
/// serait annoncé après l'ouverture de la page, et la fermerait comme une déconnexion.
const ANNOUNCED: Duration = Duration::from_millis(300);

/// Temps laissé à la page pour se charger. Ensuite, tout l'écran ne lui est plus proposé :
/// il ne se prend pas longtemps après, sous les yeux de quelqu'un.
const LOADING: Duration = Duration::from_secs(60);

/// Où en est l'ouverture de ce lancement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Course {
    /// Le chat ne sait pas encore s'il a une session.
    #[default]
    Waiting,
    /// Personne : la page s'ouvre, ou s'est ouverte.
    Ours,
    /// Un compte est là, ou un doute : plus rien ne s'ouvre avant le lancement suivant.
    Over,
}

/// Ce qu'il faut faire quand la session change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Open,
    /// Un compte s'ouvre après la page.
    GiveWay,
    /// Rien encore, et pourquoi.
    Wait(&'static str),
    /// Rien de ce lancement, et pourquoi.
    Refuse(&'static str),
}

/// Aucun compte, et c'est sûr : le seul cas où la page s'ouvre.
fn nobody(session: &SessionState) -> bool {
    matches!(session, SessionState::LoggedOut { error: None, kept: false, notice: None })
}

impl Course {
    fn turn(&mut self, session: &SessionState) -> Option<Turn> {
        use SessionState::*;
        let (next, turn) = match (*self, session) {
            (Self::Waiting, Loading) => return None,
            (Self::Waiting, Rescue) => (Self::Waiting, Turn::Wait("l'écran de secours attend une réponse")),
            (Self::Waiting, session) if nobody(session) => (Self::Ours, Turn::Open),
            (Self::Waiting, Syncing { .. } | NeedsRecovery { .. } | Ready { .. }) => {
                (Self::Over, Turn::Refuse("un compte est ouvert"))
            }
            (Self::Waiting, LoggingIn { .. }) => (Self::Over, Turn::Refuse("une connexion est en cours")),
            (Self::Waiting, LoggedOut { .. }) => (
                Self::Over,
                Turn::Refuse("on ne sait pas s'il y a un compte (session perdue, illisible, ou sans trousseau)"),
            ),
            (Self::Ours, Syncing { .. } | NeedsRecovery { .. } | Ready { .. }) => (Self::Over, Turn::GiveWay),
            _ => return None,
        };
        *self = next;
        Some(turn)
    }
}

static COURSE: Mutex<Course> = Mutex::new(Course::Waiting);

/// Pourquoi la page n'est pas là : ce qui se lit dans le journal d'un poste où elle n'est pas revenue.
fn refused(key: &str, why: &str) {
    tracing::warn!("coque : onglet «\u{a0}{key}\u{a0}» demandé au lancement, pas ouvert\u{a0}: {why}");
}

fn session(app: &AppHandle) -> Option<SessionState> {
    app.try_state::<Arc<MatrixService>>().map(|service| service.session_state())
}

/// Suit la session du chat, si ce poste demande une page au lancement. Seul le premier appel
/// compte, celui du lancement : une intégration allumée plus tard n'ouvre rien d'elle-même.
pub fn follow(app: &AppHandle) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let settings = reglage::current(app);
        let mut wanted = None;
        for (integration, _) in registre::all() {
            match settings.at_launch(integration) {
                None => {}
                Some(Err(why)) => refused(integration.key, why),
                Some(Ok(())) if !AVAILABLE => refused(integration.key, "pas d'onglet sur ce système"),
                Some(Ok(())) if wanted.is_some() => refused(integration.key, "un autre onglet est déjà demandé"),
                Some(Ok(())) => wanted = Some(integration.key),
            }
        }
        let Some(key) = wanted else { return };
        let handle = app.clone();
        app.listen_any(SESSION, move |_| react(&handle, key));
        // Elle a pu être connue avant que la page appelle.
        react(app, key);
    });
}

fn react(app: &AppHandle, key: &'static str) {
    let Some(session) = session(app) else { return };
    let turn = COURSE.lock().unwrap().turn(&session);
    match turn {
        Some(Turn::Open) => {
            tauri::async_runtime::spawn(open(app.clone(), key));
        }
        Some(Turn::GiveWay) => give_way(app, key),
        Some(Turn::Wait(why)) => {
            tracing::info!("coque : onglet «\u{a0}{key}\u{a0}» demandé au lancement, en attente\u{a0}: {why}")
        }
        Some(Turn::Refuse(why)) => refused(key, why),
        None => {}
    }
}

/// Un compte s'est ouvert, ou s'ouvre : il ne reste pas derrière la page.
fn give_way(app: &AppHandle, key: &str) {
    if SHELL.is_front(key) {
        tracing::info!("coque : un compte s'ouvre, le chat revient devant");
        show_chat(app);
    }
}

/// Quelqu'un est déjà là, et a fait autre chose : la page ne s'ouvre plus de ce lancement.
fn overtaken(nobody: bool, covered: bool, loaded: bool, enabled: bool) -> Option<&'static str> {
    match () {
        () if !nobody => Some("la session du chat a changé entre-temps"),
        () if covered || loaded => Some("un onglet est déjà ouvert"),
        () if !enabled => Some("l'intégration vient d'être éteinte"),
        () => None,
    }
}

async fn open(app: AppHandle, key: &'static str) {
    tokio::time::sleep(ANNOUNCED).await;
    let known = registre::all().into_iter().find(|(integration, _)| integration.key == key);
    let Some((integration, behaviour)) = known else { return };
    restore(&app);
    let alone = || session(&app).is_some_and(|session| nobody(&session));
    let enabled = reglage::current(&app).enabled(key);
    if let Some(why) = overtaken(alone(), SHELL.covered(), !SHELL.loaded().is_empty(), enabled) {
        return refused(key, why);
    }
    tracing::info!("coque : onglet «\u{a0}{key}\u{a0}» ouvert au lancement, à la demande du poste");
    SHELL.add_empty(integration, behaviour.clone(), false);
    SHELL.launching(key, true);
    emit(&app);
    // Ouvert avec la session de l'ordinateur, Alpaga reste caché : ici, on vient le voir. La
    // fenêtre d'abord : si la page ne s'ouvre pas, c'est elle qui le dit.
    crate::show_main(&app);
    if !act_or_show(&app, key, behaviour, false).await {
        SHELL.launching(key, false);
        return refused(key, "la page ne s'est pas ouverte");
    }
    // Quelqu'un a pu commencer à se connecter avant que la page passe devant.
    if !alone() {
        return give_way(&app, key);
    }
    // La page a pu finir de se charger avant de passer devant.
    let _ = app.run_on_main_thread(move || super::offer_fullscreen(key));
    tokio::time::sleep(LOADING).await;
    if SHELL.is_launching(key) {
        SHELL.launching(key, false);
        tracing::warn!("coque : la page de l'onglet «\u{a0}{key}\u{a0}» ne s'est pas chargée, pas de plein écran");
    }
}

#[cfg(test)]
mod tests {
    use super::{Course::*, *};

    fn left(error: Option<&str>, kept: bool, notice: Option<&str>) -> SessionState {
        SessionState::LoggedOut { error: error.map(str::to_owned), kept, notice: notice.map(str::to_owned) }
    }

    fn opened() -> [SessionState; 3] {
        let user_id = || "@essai:exemple.invalid".to_owned();
        [
            SessionState::Syncing { user_id: user_id() },
            SessionState::NeedsRecovery { user_id: user_id(), error: None, other_server: false },
            SessionState::Ready {
                user_id: user_id(),
                display_name: String::new(),
                avatar: None,
                verified: true,
                keys_missing: false,
                other_server: false,
            },
        ]
    }

    fn doubts() -> [SessionState; 4] {
        [
            left(Some("trousseau illisible"), true, None),
            left(None, true, None),
            left(None, false, Some("pas de trousseau")),
            SessionState::LoggingIn { homeserver: "exemple.invalid".into(), url: None },
        ]
    }

    /// Joue ces états de la session, et rend ce que chacun fait faire.
    fn play<'a>(states: impl IntoIterator<Item = &'a SessionState>) -> Vec<Option<Turn>> {
        let mut course = Course::default();
        states.into_iter().map(|state| course.turn(state)).collect()
    }

    /// Rien tant que le chat ne sait pas, écran de secours compris. Puis la page s'ouvre, une fois.
    #[test]
    fn sans_compte_la_page_s_ouvre_une_fois() {
        let nobody = left(None, false, None);
        let states = [SessionState::Loading, nobody.clone(), nobody.clone(), SessionState::Loading, nobody.clone()];
        assert_eq!(play(&states), [None, Some(Turn::Open), None, None, None]);
        // Plusieurs ouvertures mal finies : la question d'abord, et la page seulement après la réponse.
        let states = [SessionState::Rescue, SessionState::Rescue, SessionState::Loading, nobody];
        let wait = Some(Turn::Wait("l'écran de secours attend une réponse"));
        assert_eq!(play(&states), [wait, wait, None, Some(Turn::Open)]);
    }

    /// Un compte, ou un doute : rien ne s'ouvre, même après une déconnexion. La raison se dit une fois.
    #[test]
    fn avec_un_compte_ou_un_doute_rien_ne_s_ouvre() {
        for first in opened().into_iter().chain(doubts()) {
            let states = [SessionState::Loading, first, left(None, false, None), SessionState::Loading];
            let turns = play(&states);
            assert!(matches!(turns[..], [None, Some(Turn::Refuse(_)), None, None]), "{states:?} : {turns:?}");
        }
    }

    /// Une personne devant passe d'abord : tout ce qu'elle a pu faire avant la page l'arrête.
    #[test]
    fn une_personne_devant_passe_d_abord() {
        assert_eq!(overtaken(true, false, false, true), None);
        for (nobody, covered, loaded, enabled) in [
            (false, false, false, true),
            (true, true, false, true),
            (true, false, true, true),
            (true, false, false, false),
        ] {
            assert!(overtaken(nobody, covered, loaded, enabled).is_some());
        }
        assert!(nobody(&left(None, false, None)));
        assert!(!opened().iter().chain(&doubts()).any(nobody));
        assert!(!nobody(&SessionState::Loading) && !nobody(&SessionState::Rescue));
    }

    /// Un compte s'ouvre après la page : le chat repasse devant, une seule fois. Une connexion
    /// qui commence, ou qui échoue, ne la retire pas.
    #[test]
    fn un_compte_ouvert_ensuite_fait_revenir_le_chat() {
        for account in opened() {
            let mut states = vec![left(None, false, None)];
            states.extend(doubts());
            states.extend([account.clone(), account, left(None, false, None)]);
            let mut expected = vec![None; states.len()];
            (expected[0], expected[5]) = (Some(Turn::Open), Some(Turn::GiveWay));
            assert_eq!(play(&states), expected);
        }
        assert_eq!(Course::default(), Waiting);
    }

    /// L'ordre que l'app seule peut jouer, lu dans le source : la fenêtre se montre avant la page,
    /// qui s'ouvre par le même chemin qu'un clic ; un compte arrivé entre-temps garde la place ;
    /// et rien d'autre qu'une page ne fait entrer en plein écran.
    #[test]
    fn la_fenetre_puis_la_page_puis_le_plein_ecran() {
        let source = include_str!("lancement.rs").split("#[cfg(test)]").next().unwrap();
        let body = source.split("async fn open(").nth(1).unwrap();
        let order = [
            "sleep(ANNOUNCED)",
            "= overtaken(",
            "show_main(&app)",
            "act_or_show(",
            "if !alone() {",
            "offer_fullscreen(",
        ];
        let places: Vec<_> = order.iter().map(|step| body.find(step).unwrap()).collect();
        assert!(places.is_sorted(), "{places:?}");
        assert!(!source.contains("enter_f"));
        let shell = include_str!("../coque.rs");
        assert_eq!(shell.matches("enter_fullscreen(app, ").count(), 1);
        // Le premier appel est celui du lancement : la page du chat le fait toujours, cases ou non.
        let body = shell.split("pub async fn coque_reglages(").nth(1).unwrap();
        assert!(body.find("lancement::follow(&app);").unwrap() < body.find("return").unwrap());
        assert_eq!(shell.matches("lancement::follow(").count(), 1);
    }
}
