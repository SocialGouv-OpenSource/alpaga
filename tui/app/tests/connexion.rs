//! La TUI de bout en bout sur le faux serveur Matrix de matrix-sdk (#639) :
//! le vrai moteur, l'hôte de la TUI (session en mémoire, jamais le vrai
//! trousseau, ni navigateur) et l'écran dessiné sur un faux terminal. Sans
//! réseau ni compte réel.

use std::{path::PathBuf, sync::Arc, time::Duration};

use alpaga_moteur::{MatrixService, matrix::URL_SCHEME};
use alpaga_tui::{
    etat::{Action, Appli, Session, executer},
    hote::{Evenement, Hote},
    vue,
};
use matrix_sdk::test_utils::mocks::MatrixMockServer;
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
        let nom = format!(
            "alpaga-tui-essai-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        );
        let dossier = std::env::temp_dir().join(nom);
        std::fs::create_dir_all(&dossier).unwrap();
        let (hote, recus) = Hote::essai(dossier.clone());
        let retour = hote.emetteur();
        let service = Arc::new(MatrixService::with_host(Box::new(hote), None));
        Self { service, recus, retour, appli: Appli::new(), dossier }
    }

    /// Passe les événements du moteur à l'écran jusqu'à l'état voulu.
    async fn attendre(&mut self, quoi: &str, voulu: impl Fn(&Session) -> bool) {
        let attente = async {
            while !voulu(&self.appli.session) {
                let evenement = self.recus.recv().await.expect("moteur arrêté");
                self.appli.recevoir(&evenement.nom, &evenement.json);
            }
        };
        if tokio::time::timeout(PATIENCE, attente).await.is_err() {
            panic!("attente trop longue : {quoi} ; état : {:?}", self.appli.session);
        }
    }

    /// Le texte de l'écran, ligne par ligne.
    fn ecran(&self) -> String {
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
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
