//! La TUI de bout en bout sur le faux serveur Matrix de matrix-sdk (#639) :
//! le vrai moteur, l'hôte de la TUI (session en mémoire, jamais le vrai
//! trousseau, ni navigateur) et l'écran dessiné sur un faux terminal. Sans
//! réseau ni compte réel.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use alpaga_moteur::{MatrixService, matrix::URL_SCHEME, model::NotifyMode, storage::random_hex};
use alpaga_tui::{
    alertes::ROOM_PERDU,
    etat::{AVIS, Action, Appli, Session, executer},
    hote::{Evenement, Hote},
    tardifs::TARDIF,
    vue,
};
use crossterm::event::KeyCode;
use matrix_sdk::{
    ruma::push::RuleKind,
    test_utils::{
        mocks::{MatrixMockServer, PushRuleIdSpec},
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path_regex},
        },
    },
};
use ratatui::{Terminal, backend::TestBackend};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use url::Url;

/// Garde-fou : au-delà, l'essai échoue au lieu de rester bloqué. La création
/// de la base chiffrée peut prendre plus de 10 s sur une machine chargée.
const PATIENCE: Duration = Duration::from_secs(120);

struct Banc {
    service: Arc<MatrixService>,
    recus: UnboundedReceiver<Evenement>,
    retour: UnboundedSender<Evenement>,
    appli: Appli,
    dossier: PathBuf,
}

impl Banc {
    fn new() -> Self {
        // Un nom tiré au hasard, pas l'heure : deux essais lancés ensemble prenaient parfois le
        // même dossier, et le premier fini effaçait la base de l'autre (#1281).
        let dossier = std::env::temp_dir().join(format!("alpaga-tui-essai-{}", random_hex(8).unwrap()));
        std::fs::create_dir_all(&dossier).unwrap();
        let (hote, recus) = Hote::essai(dossier.clone());
        let retour = hote.emetteur();
        let service = Arc::new(MatrixService::with_host(Box::new(hote), None));
        Self { service, recus, retour, appli: Appli::new(), dossier }
    }

    /// Passe les événements du moteur à l'écran jusqu'à l'état voulu.
    /// En cas d'échec, dit aussi la dernière erreur reçue, et ce qu'il y avait alors sur le
    /// disque : une base qui ne s'ouvre pas a-t-elle perdu son dossier (#1281) ?
    async fn attendre(&mut self, quoi: &str, voulu: impl Fn(&Session) -> bool) {
        let mut erreur: Option<(String, String)> = None;
        let attente = async {
            while !voulu(&self.appli.session) {
                let evenement = self.recus.recv().await.expect("moteur arrêté");
                self.appli.recevoir(&evenement.nom, &evenement.json);
                if let Session::LoggedOut { error: Some(recue), .. } = &self.appli.session
                    && erreur.as_ref().is_none_or(|(connue, _)| connue != recue)
                {
                    erreur = Some((recue.clone(), sur_le_disque(&self.dossier)));
                }
            }
        };
        if tokio::time::timeout(PATIENCE, attente).await.is_err() {
            let etat = &self.appli.session;
            let (erreur, alors) = erreur.unwrap_or_else(|| ("aucune".into(), "sans objet".into()));
            let fin = sur_le_disque(&self.dossier);
            panic!(
                "attente trop longue : {quoi} ; état : {etat:?}\n\
                 dernière erreur : {erreur}\nsur le disque à cette erreur : {alors}\nà la fin : {fin}"
            );
        }
    }

    /// Passe les événements du moteur à l'écran jusqu'à celui qui convient.
    async fn attendre_evenement(&mut self, quoi: &str, voulu: impl Fn(&Appli, &str) -> bool) {
        let attente = async {
            loop {
                let evenement = self.recus.recv().await.expect("moteur arrêté");
                self.appli.recevoir(&evenement.nom, &evenement.json);
                if voulu(&self.appli, &evenement.nom) {
                    break;
                }
            }
        };
        let fini = tokio::time::timeout(PATIENCE, attente).await;
        assert!(fini.is_ok(), "attente trop longue : {quoi}\n{}", self.ecran());
    }

    /// Le texte de l'écran, ligne par ligne.
    fn ecran(&self) -> String {
        self.ecran_de(120, 30)
    }

    fn ecran_de(&self, colonnes: u16, rangees: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(colonnes, rangees)).unwrap();
        terminal.draw(|frame| vue::dessiner(frame, &self.appli)).unwrap();
        let tampon = terminal.backend().buffer();
        let largeur = usize::from(tampon.area.width);
        let cases: Vec<&str> = tampon.content().iter().map(|case| case.symbol()).collect();
        cases.chunks(largeur).map(|ligne| ligne.concat()).collect::<Vec<_>>().join("\n")
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dossier);
    }
}

/// Le dossier de l'essai existe-t-il encore, et que contient-il ? Des noms seulement.
fn sur_le_disque(dossier: &Path) -> String {
    fn noms(dossier: &Path, trouves: &mut Vec<PathBuf>) {
        for chemin in std::fs::read_dir(dossier).into_iter().flatten().flatten().map(|entree| entree.path()) {
            noms(&chemin, trouves);
            trouves.push(chemin);
        }
    }
    let mut trouves = Vec::new();
    noms(dossier, &mut trouves);
    trouves.sort();
    let trouves: Vec<_> = trouves.iter().filter_map(|chemin| chemin.strip_prefix(dossier).ok()).collect();
    format!("dossier {} {trouves:?}", if dossier.is_dir() { "présent" } else { "absent" })
}

/// Le lien de retour qu'enverrait le serveur : celui que la connexion a donné à
/// sa page, complété du jeton de connexion.
fn lien_de_retour(page: &str) -> String {
    let page = Url::parse(page).unwrap();
    let retour = page.query_pairs().find(|(cle, _)| cle == "redirectUrl").expect("lien de retour dans la page").1;
    assert!(retour.starts_with(&format!("{URL_SCHEME}://sso?state=")), "{retour}");
    format!("{retour}&loginToken=jeton-fictif")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connexion_par_le_lien_colle_puis_deconnexion() {
    let serveur = MatrixMockServer::new().await;
    serveur.mock_versions().ok().mount().await;
    serveur.mock_login().ok().expect(1).named("connexion").mount().await;
    serveur.mock_logout().ok().expect(1).named("déconnexion").mount().await;
    let mut banc = Banc::new();

    // Aucune session dans le trousseau : l'écran de connexion.
    tokio::spawn(banc.service.clone().restore());
    banc.attendre("écran de connexion", |s| matches!(s, Session::LoggedOut { .. })).await;
    assert!(banc.ecran().contains("Choisissez votre serveur Tchap"), "{}", banc.ecran());

    // Connexion : sans navigateur, l'écran donne la page à ouvrir. Lancée ici
    // plutôt que par `executer`, pour en attendre la fin : la session doit être
    // tout à fait ouverte avant la déconnexion.
    let connexion = tokio::spawn(banc.service.clone().login(serveur.uri()));
    banc.attendre("page de connexion", |s| matches!(s, Session::LoggingIn { url: Some(_), .. })).await;
    let Session::LoggingIn { url: Some(page), .. } = banc.appli.session.clone() else { unreachable!() };
    assert!(page.starts_with(&serveur.uri()), "{page}");
    let ecran = banc.ecran();
    assert!(ecran.contains("collez ici le lien de retour"), "{ecran}");
    assert!(ecran.contains(&page[..60]), "page absente de l'écran :\n{ecran}");

    // Le lien de retour, collé dans le terminal.
    let action = banc.appli.coller(&lien_de_retour(&page)).expect("lien de retour refusé");
    assert!(matches!(action, Action::Lien(_)));
    executer(&banc.service, &banc.retour, action);
    tokio::time::timeout(PATIENCE, connexion).await.expect("connexion trop longue").unwrap().unwrap();
    banc.attendre("session ouverte", |s| matches!(s, Session::Syncing { .. } | Session::Ready { .. })).await;
    let ecran = banc.ecran();
    assert!(ecran.contains("Synchronisation du compte") || ecran.contains("Connecté"), "{ecran}");

    // Déconnexion : retour à l'écran de connexion.
    executer(&banc.service, &banc.retour, Action::Deconnexion);
    banc.attendre("déconnexion", |s| matches!(s, Session::LoggedOut { error: None, .. })).await;
    assert!(banc.ecran().contains("Choisissez votre serveur Tchap"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connexion_annulee() {
    let serveur = MatrixMockServer::new().await;
    serveur.mock_versions().ok().mount().await;
    serveur.mock_login().ok().never().named("connexion").mount().await;
    let mut banc = Banc::new();

    executer(&banc.service, &banc.retour, Action::Connexion(serveur.uri()));
    banc.attendre("page de connexion", |s| matches!(s, Session::LoggingIn { url: Some(_), .. })).await;
    let action = banc
        .appli
        .touche(crossterm::event::KeyEvent::new(crossterm::event::KeyCode::Esc, crossterm::event::KeyModifiers::NONE));
    assert_eq!(action, Some(Action::AnnulerConnexion));
    executer(&banc.service, &banc.retour, action.unwrap());
    banc.attendre("connexion annulée", |s| matches!(s, Session::LoggedOut { .. })).await;
}

/// #1206 : le niveau d'un canal change, mais Tchap refuse de remettre « ignorer
/// @room », réglé dans l'app. L'écran le dit en entier, sur 80 colonnes ; un
/// réglage gardé ne dit rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ignorer_room_perdu_au_changement_de_niveau() {
    const CANAL: &str = "!canal:localhost";
    let serveur = MatrixMockServer::new().await;
    serveur.mock_versions().ok().mount().await;
    serveur.mock_login().ok().mount().await;
    serveur.mock_logout().ok().mount().await;
    for genre in [RuleKind::Override, RuleKind::Room] {
        serveur.mock_set_push_rules(genre.clone(), PushRuleIdSpec::Any).ok().mount().await;
        serveur.mock_delete_push_rules(genre, PushRuleIdSpec::Any).ok().mount().await;
    }
    let mut banc = Banc::new();
    let connexion = tokio::spawn(banc.service.clone().login(serveur.uri()));
    banc.attendre("page de connexion", |s| matches!(s, Session::LoggingIn { url: Some(_), .. })).await;
    let Session::LoggingIn { url: Some(page), .. } = banc.appli.session.clone() else { unreachable!() };
    let action = banc.appli.coller(&lien_de_retour(&page)).expect("lien de retour refusé");
    executer(&banc.service, &banc.retour, action);
    tokio::time::timeout(PATIENCE, connexion).await.expect("connexion trop longue").unwrap().unwrap();
    // Coché dans l'app.
    banc.service.set_room_mention_ignored(CANAL.into(), true).await.unwrap();

    // Un premier changement, où le réglage est gardé : sa dernière règle est reposée.
    let regler = |mode| Action::Notifier { room_id: CANAL.into(), mode };
    executer(&banc.service, &banc.retour, regler(Some(NotifyMode::All)));
    let reposee = async {
        loop {
            let recues = serveur.server().received_requests().await.unwrap_or_default();
            let mentions = |r: &&_| {
                let r: &matrix_sdk::test_utils::wiremock::Request = r;
                r.method.as_str() == "PUT" && r.url.path().contains("alpaga.user_mention.")
            };
            if recues.iter().filter(mentions).count() == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, reposee).await.expect("réglage de @room non reposé");

    // Puis Tchap refuse ces règles.
    Mock::given(method("PUT"))
        .and(path_regex(r"/pushrules/global/override/fr\.gouv\.social\.alpaga\."))
        .respond_with(ResponseTemplate::new(403).set_body_string(r#"{"errcode": "M_FORBIDDEN", "error": "Refusé."}"#))
        .with_priority(1)
        .mount(serveur.server())
        .await;
    executer(&banc.service, &banc.retour, regler(Some(NotifyMode::Mentions)));
    let avis = async {
        loop {
            let evenement = banc.recus.recv().await.expect("moteur arrêté");
            banc.appli.recevoir(&evenement.nom, &evenement.json);
            if evenement.nom == AVIS {
                break;
            }
        }
    };
    tokio::time::timeout(PATIENCE, avis).await.expect("aucun avis");
    // Le premier avis reçu est celui-ci : le changement d'avant n'a rien dit.
    assert_eq!(banc.appli.avis.as_deref(), Some(ROOM_PERDU));
    let ecran = banc.ecran_de(80, 24);
    let lu = ecran.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(lu.contains(ROOM_PERDU), "avis coupé :\n{ecran}");

    executer(&banc.service, &banc.retour, Action::Deconnexion);
    banc.attendre("déconnexion", |s| matches!(s, Session::LoggedOut { .. })).await;
}

/// #1949 : le serveur refuse un message après coup (403). L'écran le dit, avec le
/// nom du canal, et la saisie en cours ne l'efface pas. Il se renvoie, puis se retire (#1997).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn message_refuse_apres_coup() {
    const CANAL: &str = "!atelier:localhost";
    let serveur = MatrixMockServer::new().await;
    serveur.mock_versions().ok().mount().await;
    serveur.mock_login().ok().mount().await;
    serveur.mock_logout().ok().mount().await;
    serveur.mock_room_state_encryption().plain().mount().await;
    let refus = serde_json::json!({"errcode": "M_FORBIDDEN", "error": "Refusé."});
    // Le délai laisse voir « Envoi… » avant chaque refus.
    let refus = ResponseTemplate::new(403).set_body_json(refus).set_delay(Duration::from_secs(1));
    serveur.mock_room_send().respond_with(refus).mount().await;
    let mut banc = Banc::new();
    let connexion = tokio::spawn(banc.service.clone().login(serveur.uri()));
    banc.attendre("page de connexion", |s| matches!(s, Session::LoggingIn { url: Some(_), .. })).await;
    let Session::LoggingIn { url: Some(page), .. } = banc.appli.session.clone() else { unreachable!() };

    // Le compte que rend `mock_login`, et un canal qu'il a rejoint.
    let moi = "@cheeky_monkey:matrix.org"; // gitleaks:allow
    let etat = |genre: &str, cle: &str, contenu: serde_json::Value| {
        serde_json::json!({"type": genre, "state_key": cle, "sender": moi, "event_id": format!("${genre}"),
            "origin_server_ts": 1, "content": contenu})
    };
    let canal = serde_json::json!({
        "initial": true, "name": "Atelier", "joined_count": 1, "bump_stamp": 1, "timeline": [],
        "required_state": [
            etat("m.room.create", "", serde_json::json!({"room_version": "10"})),
            etat("m.room.member", moi, serde_json::json!({"membership": "join"})),
            etat("m.room.name", "", serde_json::json!({"name": "Atelier"})),
        ],
    });
    let reponse = serde_json::json!({"pos": "1", "lists": {"all_rooms": {"count": 1}}, "rooms": {CANAL: canal}});
    Mock::given(method("POST"))
        .and(path_regex("simplified_msc3575/sync$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(reponse).set_delay(Duration::from_millis(300)))
        .mount(serveur.server())
        .await;
    let action = banc.appli.coller(&lien_de_retour(&page)).expect("lien de retour refusé");
    executer(&banc.service, &banc.retour, action);
    tokio::time::timeout(PATIENCE, connexion).await.expect("connexion trop longue").unwrap().unwrap();
    banc.attendre_evenement("canal", |appli, _| appli.salons.canal(CANAL).is_some()).await;

    let envoyer = Action::Envoyer { room_id: CANAL.into(), thread_root: None, texte: "Bonjour".into(), citees: vec![] };
    executer(&banc.service, &banc.retour, envoyer);
    banc.attendre_evenement("refus", |_, nom| nom == TARDIF).await;
    banc.appli.touche(KeyCode::Down.into());
    let ecran = banc.ecran();
    let phrase = "Message non envoyé dans «\u{a0}Atelier\u{a0}»\u{a0}: le serveur l’a refusé.";
    assert!(ecran.contains(phrase), "{ecran}");

    // #1997 : renvoyé, il est refusé de nouveau ; supprimé, il quitte l'écran.
    let etat = |appli: &Appli| -> Option<String> {
        let messages = &appli.canal_ouvert.as_ref()?.timeline.items;
        messages.iter().find(|m| m.body == "Bonjour").map(|m| m.send_state.clone().unwrap_or_default())
    };
    let taper = |banc: &mut Banc, touche: KeyCode| {
        if let Some(action) = banc.appli.touche(touche.into()) {
            executer(&banc.service, &banc.retour, action);
        }
    };
    banc.attendre("session ouverte", |s| matches!(s, Session::Ready { .. })).await;
    taper(&mut banc, KeyCode::Enter);
    assert!(banc.appli.canal_ouvert.is_some(), "{}", banc.ecran());
    banc.attendre_evenement("échec affiché", |appli, _| etat(appli).as_deref() == Some("failed")).await;
    taper(&mut banc, KeyCode::Up);
    taper(&mut banc, KeyCode::Char('r'));
    banc.attendre_evenement("reparti", |appli, _| etat(appli).as_deref() == Some("sending")).await;
    banc.attendre_evenement("refusé de nouveau", |appli, _| etat(appli).as_deref() == Some("failed")).await;
    taper(&mut banc, KeyCode::Delete);
    taper(&mut banc, KeyCode::Char('o'));
    banc.attendre_evenement("message retiré", |appli, _| etat(appli).is_none()).await;
    assert_eq!(banc.appli.avis, None);

    executer(&banc.service, &banc.retour, Action::Deconnexion);
    banc.attendre("déconnexion", |s| matches!(s, Session::LoggedOut { .. })).await;
}
