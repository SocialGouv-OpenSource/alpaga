//! Ouvrir un canal quand le serveur tarde (#1549). La base locale ne sait pas toujours
//! si un canal est chiffré : le SDK le demande alors au serveur, et insiste pendant un
//! quart d'heure. Seul ce canal attend ; le reste de l'app continue. Sur le banc
//! d'essai de `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU16, Ordering},
    },
    time::{Duration, Instant},
};

use matrix_sdk::{
    ruma::event_id,
    test_utils::wiremock::{
        Mock, Request, ResponseTemplate,
        matchers::{method, path_regex},
    },
};
use serde_json::{Value, json};

use super::{
    SessionTasks,
    messages_tests::received,
    outage,
    session_tests::{Bench, FauxServeur, PATIENCE, mock_server},
    unread_tests::{OTHER, message, open_session, room, sync, timeline_with},
};

/// Le canal dont le serveur ne dit pas encore s'il est chiffré, et un autre.
const LENT: &str = "!lent:localhost";
const AUTRE: &str = "!autre:localhost";

/// Une session, ses deux canaux, et le serveur qui se tait sur le premier jusqu'à
/// `repond`.
struct Essai {
    serveur: FauxServeur,
    bench: Bench,
    muet: Arc<AtomicBool>,
}

impl Essai {
    async fn new() -> Self {
        let serveur = mock_server().await;
        let bench = open_session(&serveur).await;
        let canal = |id: &str| room(vec![message(OTHER, id, 2, "Bonjour")], 0, vec![], vec![]);
        let canaux = json!({ LENT: canal("$lent"), AUTRE: canal("$autre") });
        sync(&bench, &serveur, json!({ "next_batch": "s1", "rooms": { "join": canaux } })).await;
        // Monté en dernier : wiremock décale les réponses qu'on retire quand leurs
        // priorités diffèrent, et `sync` retire la sienne.
        let muet = Arc::new(AtomicBool::new(true));
        let tait = muet.clone();
        Mock::given(method("GET"))
            .and(move |requete: &Request| tait.load(Ordering::Relaxed) && demande_chiffrement(requete, LENT))
            .respond_with(ResponseTemplate::new(503))
            .with_priority(1)
            .mount(serveur.server())
            .await;
        Self { serveur, bench, muet }
    }

    fn repond(&self) {
        self.muet.store(false, Ordering::Relaxed);
    }

    /// Les requêtes déjà reçues que retient `filtre`.
    async fn recues(&self, filtre: impl Fn(&Request) -> bool) -> usize {
        self.serveur.server().received_requests().await.unwrap().iter().filter(|requete| filtre(requete)).count()
    }

    /// Attend que le serveur ait reçu une requête que retient `filtre`.
    async fn attendre(&self, quoi: &str, filtre: impl Fn(&Request) -> bool) {
        let limite = Instant::now() + PATIENCE;
        while self.recues(&filtre).await == 0 {
            assert!(Instant::now() < limite, "{quoi} : jamais demandé au serveur");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// L'ouverture de `LENT` commence, et attend le serveur.
    async fn ouvrir_lent(&self) -> tokio::task::JoinHandle<anyhow::Result<()>> {
        let ouverture = tokio::spawn(self.bench.service.clone().timeline_open(LENT.into(), None));
        self.attendre("chiffrement du canal lent", |requete| demande_chiffrement(requete, LENT)).await;
        ouverture
    }

    /// Attend que `combien` commandes suivent l'ouverture de `LENT` : celle qui le
    /// construit, et celles qui attendent qu'elle finisse.
    async fn ouverture_suivie(&self, combien: usize) {
        let limite = Instant::now() + PATIENCE;
        loop {
            let suivent = self
                .bench
                .service
                .active
                .lock()
                .await
                .as_ref()
                .unwrap()
                .openings
                .get(LENT)
                .map_or(0, |signal| signal.upgrade().map_or(0, |signal| signal.receiver_count()));
            if suivent >= combien {
                return;
            }
            assert!(Instant::now() < limite, "{suivent} commandes suivent l'ouverture, {combien} attendues");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// L'autre canal s'ouvre et montre son message, pendant que le serveur se tait.
    async fn autre_s_ouvre(&self) {
        tokio::time::timeout(PATIENCE, self.bench.service.clone().timeline_open(AUTRE.into(), None))
            .await
            .expect("l'autre canal attend le canal lent")
            .unwrap();
        let (messages, _) = timeline_with(&self.bench, AUTRE, None, 1).await;
        assert_eq!(messages[0].1, "$autre");
    }

    /// `LENT` est-il ouvert dans le moteur ?
    async fn lent_ouvert(&self) -> bool {
        self.bench.service.active.lock().await.as_ref().unwrap().timelines.contains_key(LENT)
    }
}

fn demande_chiffrement(requete: &Request, canal: &str) -> bool {
    let chemin = requete.url.path();
    chemin.contains(&canal[1..]) && chemin.contains("/state/m.room.encryption")
}

/// Attend la fin d'une tâche de l'essai.
async fn finie<T>(tache: tokio::task::JoinHandle<T>, quoi: &str) -> T {
    tokio::time::timeout(PATIENCE, tache).await.expect(quoi).unwrap()
}

/// Un canal attend le serveur, un autre s'ouvre pendant ce temps. Ouvert deux fois, le
/// canal qui attend n'est construit qu'une fois : sa liste de fils n'est demandée
/// qu'une fois.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_qui_attend_le_serveur_n_empeche_pas_d_en_ouvrir_un_autre() {
    let essai = Essai::new().await;
    let premiere = essai.ouvrir_lent().await;
    essai.autre_s_ouvre().await;

    let seconde = tokio::spawn(essai.bench.service.clone().timeline_open(LENT.into(), None));
    essai.ouverture_suivie(2).await;
    assert!(!premiere.is_finished() && !seconde.is_finished(), "ouvert sans la réponse du serveur");

    essai.repond();
    finie(premiere, "première ouverture").await.unwrap();
    finie(seconde, "seconde ouverture").await.unwrap();
    let (messages, _) = timeline_with(&essai.bench, LENT, None, 1).await;
    assert_eq!(messages[0].1, "$lent");
    let fils = |requete: &Request| requete.url.path().contains("lent") && requete.url.path().ends_with("/threads");
    essai.attendre("fils du canal lent", fils).await;
    // Le temps qu'une seconde construction, s'il y en avait une, demande les siens.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(essai.recues(fils).await, 1, "canal construit plus d'une fois");
}

/// Fermé pendant qu'il attend, un canal ne s'ouvre pas après coup, et ses deux
/// ouvertures s'arrêtent sans attendre le serveur. Rouvert, il attend de nouveau, puis
/// montre son message.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_ferme_pendant_son_ouverture_ne_reste_pas_ouvert() {
    let essai = Essai::new().await;
    let premiere = essai.ouvrir_lent().await;
    let seconde = tokio::spawn(essai.bench.service.clone().timeline_open(LENT.into(), None));
    essai.ouverture_suivie(2).await;
    tokio::time::timeout(PATIENCE, essai.bench.service.timeline_close(LENT.into(), None))
        .await
        .expect("la fermeture attend le serveur");
    // Le serveur se tait toujours.
    finie(premiere, "première ouverture, fermée").await.unwrap();
    finie(seconde, "seconde ouverture, fermée").await.unwrap();
    assert!(!essai.lent_ouvert().await, "fermé, puis ouvert quand même");

    let rouvert = tokio::spawn(essai.bench.service.clone().timeline_open(LENT.into(), None));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!rouvert.is_finished(), "rouvert sans la réponse du serveur");
    essai.repond();
    finie(rouvert, "réouverture").await.unwrap();
    assert!(essai.lent_ouvert().await);
    let (messages, _) = timeline_with(&essai.bench, LENT, None, 1).await;
    assert_eq!(messages[0].1, "$lent");
}

/// Un canal fermé pendant qu'on y va à un message (#1555) ne se rouvre pas autour de ce
/// message. Rouvert, on peut y aller de nouveau.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_canal_ferme_pendant_aller_au_message_ne_reste_pas_ouvert() {
    let essai = Essai::new().await;
    essai.repond();
    let service = &essai.bench.service;
    let ancien = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": "$ancien", "origin_server_ts": 1,
        "room_id": LENT, "content": { "msgtype": "m.text", "body": "Ancien" },
    });
    let autour =
        json!({ "event": ancien, "events_before": [], "events_after": [], "state": [], "start": "a", "end": "b" });
    // Le temps de fermer le canal avant la réponse.
    let reponse = ResponseTemplate::new(200).set_body_json(autour).set_delay(Duration::from_secs(1));
    Mock::given(method("GET")).and(path_regex("/context/")).respond_with(reponse).mount(essai.serveur.server()).await;

    service.clone().timeline_open(LENT.into(), None).await.unwrap();
    let vise = tokio::spawn(service.clone().timeline_focus(LENT.into(), "$ancien".into()));
    essai.attendre("messages autour de l'ancien", |requete| requete.url.path().contains("/context/")).await;
    service.timeline_close(LENT.into(), None).await;
    finie(vise, "aller au message, canal fermé").await.unwrap();
    assert!(!essai.lent_ouvert().await, "fermé, puis ouvert autour du message");
    assert!(!service.is_focused(LENT));

    service.clone().timeline_open(LENT.into(), None).await.unwrap();
    service.clone().timeline_focus(LENT.into(), "$ancien".into()).await.unwrap();
    assert!(essai.lent_ouvert().await && service.is_focused(LENT));
}

/// Le serveur échoue une fois quand on va à un message (#1575). Dès qu'il répond, on peut
/// y aller : le canal s'ouvre avec ce message, dit à l'interface comme message visé.
/// Tant qu'il refuse, son erreur se dit à chaque fois.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn aller_au_message_reussit_apres_un_echec_du_serveur() {
    let essai = Essai::new().await;
    essai.repond();
    let service = &essai.bench.service;
    let evenement = |id: &str, contenu: Value| json!({ "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": 1, "room_id": LENT, "content": contenu });
    let texte = |id: &str| evenement(id, json!({ "msgtype": "m.text", "body": id }));
    // Le plus proche répond dans un fil : s'ouvrir autour de lui montrerait ce fil.
    let fil = json!({ "rel_type": "m.thread", "event_id": "$racine" });
    let en_fil = evenement("$en-fil", json!({ "msgtype": "m.text", "body": "En fil", "m.relates_to": fil }));
    let suite = [texte("$voisin"), en_fil, texte("$ancien"), texte("$apres")];
    let refuse = Arc::new(AtomicBool::new(true));
    let refus = refuse.clone();
    Mock::given(method("GET"))
        .and(path_regex("/context/"))
        .respond_with(move |requete: &Request| {
            // Pas la première demande de l'app (`reachable`, sans voisins) : celle du SDK.
            if refus.load(Ordering::Relaxed) && !requete.url.query().unwrap_or_default().contains("limit=0") {
                let erreur = json!({ "errcode": "M_FORBIDDEN", "error": "Refusé" });
                return ResponseTemplate::new(403).set_body_json(erreur);
            }
            let chemin = requete.url.path().replace("%24", "$");
            let place = suite.iter().position(|e| chemin.ends_with(e["event_id"].as_str().unwrap())).unwrap();
            let avant: Vec<_> = suite[..place].iter().rev().collect();
            let corps = json!({
                "event": suite[place], "events_before": avant, "events_after": suite[place + 1..],
                "state": [], "start": "debut", "end": "fin",
            });
            ResponseTemplate::new(200).set_body_json(corps)
        })
        .mount(essai.serveur.server())
        .await;

    service.clone().timeline_open(LENT.into(), None).await.unwrap();
    for essai in 1..=2 {
        let erreur = service.clone().timeline_focus(LENT.into(), "$ancien".into()).await.unwrap_err();
        assert!(format!("{erreur:#}").contains("M_FORBIDDEN"), "essai {essai} : {erreur:#}");
    }

    refuse.store(false, Ordering::Relaxed);
    service.clone().timeline_focus(LENT.into(), "$ancien".into()).await.unwrap();
    let timeline = service.timeline(LENT, None).await.unwrap();
    assert_eq!(service.focus_of(LENT, &timeline).unwrap().event_id, "$ancien");
    let montres: Vec<_> =
        timeline.items().await.iter().filter_map(|item| Some(item.as_event()?.event_id()?.to_string())).collect();
    assert_eq!(montres, ["$voisin", "$ancien", "$apres"]);
}

/// Aller à un message, serveur en panne puis réseau coupé (#1611) : la réponse vient en
/// moins d'une demi-minute, et ne dit pas le message introuvable. Canal quitté pendant
/// l'attente, rien ne se dit. Au retour du serveur, le canal ne saute pas tout seul au
/// message, et l'on peut y aller.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn aller_au_message_pendant_une_panne() {
    let essai = Essai::new().await;
    essai.repond();
    let service = &essai.bench.service;
    let texte = |id: &str| json!({ "type": "m.room.message", "sender": OTHER, "event_id": id, "origin_server_ts": 1, "room_id": LENT, "content": { "msgtype": "m.text", "body": id } });
    let autour = json!({
        "event": texte("$ancien"), "events_before": [texte("$voisin")], "events_after": [],
        "state": [], "start": "debut", "end": "fin",
    });
    let voisin = json!({
        "event": texte("$voisin"), "events_before": [], "events_after": [texte("$ancien")],
        "state": [], "start": "debut", "end": "fin",
    });
    let statut = Arc::new(AtomicU16::new(503));
    let rendu = statut.clone();
    Mock::given(method("GET"))
        .and(path_regex("/context/"))
        .respond_with(move |requete: &Request| {
            match rendu.load(Ordering::Relaxed) {
                200 => {}
                429 => {
                    let refus = json!({ "errcode": "M_LIMIT_EXCEEDED", "error": "Trop de demandes" });
                    return ResponseTemplate::new(429).set_body_json(refus);
                }
                autre => return ResponseTemplate::new(autre),
            }
            let corps = if requete.url.path().ends_with("ancien") { &autour } else { &voisin };
            ResponseTemplate::new(200).set_body_json(corps)
        })
        .mount(essai.serveur.server())
        .await;
    service.clone().timeline_open(LENT.into(), None).await.unwrap();

    let debut = Instant::now();
    let reste = service.clone().timeline_focus(LENT.into(), "$ancien".into());
    let erreur = tokio::time::timeout(Duration::from_secs(30), reste).await.expect("rien après 30 s").unwrap_err();
    assert_eq!(erreur.to_string(), outage::NO_ANSWER, "après {:?}", debut.elapsed());
    assert!(!service.is_focused(LENT));

    // Quitté pendant l'attente : l'échec ne se dit pas.
    let vise = tokio::spawn(service.clone().timeline_focus(LENT.into(), "$ancien".into()));
    tokio::time::sleep(Duration::from_millis(500)).await;
    service.timeline_close(LENT.into(), None).await;
    finie(vise, "canal quitté").await.expect("un échec dit pour un canal quitté");

    // Toujours en panne : les canaux s'ouvrent, le SDK n'en garde pas le verrou.
    for canal in [AUTRE, LENT] {
        let ouverture = service.clone().timeline_open(canal.into(), None);
        tokio::time::timeout(Duration::from_secs(30), ouverture).await.expect("plus aucun canal ne s'ouvre").unwrap();
    }
    // Trop de demandes : le message n'est pas dit introuvable.
    statut.store(429, Ordering::Relaxed);
    let erreur = service.clone().timeline_focus(LENT.into(), "$ancien".into()).await.unwrap_err();
    assert_eq!(erreur.to_string(), outage::NO_ANSWER);

    statut.store(200, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!service.is_focused(LENT), "le canal a sauté au message bien après la demande");
    service.clone().timeline_focus(LENT.into(), "$ancien".into()).await.unwrap();
    assert!(service.is_focused(LENT));
}

/// Un message envoyé pendant que son canal s'ouvre part quand même, le canal fermé
/// entre-temps. Il ne rouvre pas le canal, que personne ne regarde plus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_envoye_pendant_l_ouverture_part_meme_canal_ferme() {
    let essai = Essai::new().await;
    essai.serveur.mock_room_send().ok(event_id!("$envoi")).mount().await;
    let ouverture = essai.ouvrir_lent().await;
    let service = essai.bench.service.clone();
    let envoi = tokio::spawn(service.send_message(LENT.into(), None, "À demain".into(), None, Vec::new(), None));
    essai.ouverture_suivie(2).await;
    essai.bench.service.timeline_close(LENT.into(), None).await;
    finie(ouverture, "ouverture, fermée").await.unwrap();

    essai.repond();
    finie(envoi, "envoi").await.unwrap();
    let recus = received(&essai.serveur, "/send/m.room.message/", 1).await;
    assert_eq!(recus[0].1["body"], "À demain");
    assert!(!essai.lent_ouvert().await, "rouvert par l'envoi");
}

/// Le panneau « Fichiers » d'un canal qui attend le serveur ne retient pas les autres.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_fichiers_d_un_canal_qui_attend_ne_retiennent_pas_les_autres() {
    let essai = Essai::new().await;
    let fichiers = tokio::spawn(essai.bench.service.clone().room_files(LENT.into(), false));
    essai.attendre("chiffrement du canal lent", |requete| demande_chiffrement(requete, LENT)).await;
    essai.autre_s_ouvre().await;
    assert!(!fichiers.is_finished(), "fichiers donnés sans la réponse du serveur");
    essai.repond();
    finie(fichiers, "fichiers du canal lent").await.unwrap();
}

/// Fermé juste quand le message visé arrive (#1615) : le canal n'est plus dit ouvert sur lui.
/// Sinon, ses messages ne seraient pas marqués comme lus à la visite suivante.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn canal_ferme_quand_le_message_vise_arrive() {
    let essai = Essai::new().await;
    essai.repond();
    let service = &essai.bench.service;
    let ancien = json!({
        "type": "m.room.message", "sender": OTHER, "event_id": "$ancien", "origin_server_ts": 1,
        "room_id": LENT, "content": { "msgtype": "m.text", "body": "Ancien" },
    });
    let autour =
        json!({ "event": ancien, "events_before": [], "events_after": [], "state": [], "start": "a", "end": "b" });
    let reponse = ResponseTemplate::new(200).set_body_json(autour).set_delay(Duration::from_millis(500));
    Mock::given(method("GET")).and(path_regex("/context/")).respond_with(reponse).mount(essai.serveur.server()).await;
    service.clone().timeline_open(LENT.into(), None).await.unwrap();
    let vise = tokio::spawn(service.clone().timeline_focus(LENT.into(), "$ancien".into()));
    essai.attendre("messages autour", |requete| requete.url.path().contains("/context/")).await;
    // Une autre commande tient la session : les deux attendent leur tour, dans cet ordre.
    let tenu = service.active.lock().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let ferme = {
        let service = service.clone();
        tokio::spawn(async move { service.timeline_close(LENT.into(), None).await })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(tenu);
    finie(vise, "message visé").await.unwrap();
    finie(ferme, "fermeture").await;
    assert!(!essai.lent_ouvert().await);
    assert!(!service.is_focused(LENT), "fermé, et encore dit ouvert sur un message : ses accusés ne partiront plus");
}

/// La liste des membres, demandée à l'ouverture d'un canal, arrive après la déconnexion
/// (#1612) : aucun nom n'en reste pour la session suivante, et rien n'est redemandé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rien_d_un_canal_ne_survit_a_la_deconnexion() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let essai = Essai::new().await;
    essai.repond();
    let membre = json!({
        "type": "m.room.member", "state_key": OTHER, "sender": OTHER, "event_id": "$membre", "room_id": LENT,
        "origin_server_ts": 1, "content": { "membership": "join", "displayname": "Autre Membre" },
    });
    // Le faux serveur ne sait pas retenir une réponse : il renvoie vers cette écoute, que
    // l'essai ne laisse répondre qu'une fois la déconnexion finie.
    let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ailleurs = format!("http://{}/membres", ecoute.local_addr().unwrap());
    Mock::given(method("GET"))
        .and(path_regex("/members$"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", ailleurs))
        .with_priority(1)
        .mount(essai.serveur.server())
        .await;
    Mock::given(method("POST"))
        .and(path_regex("/logout$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(essai.serveur.server())
        .await;
    let service = &essai.bench.service;
    service.clone().timeline_open(LENT.into(), None).await.unwrap();
    let (mut demande, _) = tokio::time::timeout(PATIENCE, ecoute.accept()).await.expect("membres demandés").unwrap();
    assert!(demande.read(&mut [0; 4096]).await.unwrap() > 0, "demande vide");

    tokio::time::timeout(PATIENCE, service.clone().logout()).await.expect("déconnexion sans fin").unwrap();
    let membres = |requete: &Request| requete.url.path().ends_with("/members");
    let avant = essai.recues(membres).await;
    let corps = json!({ "chunk": [membre] }).to_string();
    let reponse = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{corps}",
        corps.len()
    );
    // Personne ne l'écoute plus : l'écriture a le droit d'échouer.
    let _ = demande.write_all(reponse.as_bytes()).await;
    // Le temps qu'une tâche restée en vie, s'il y en avait une, range les noms ou redemande.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(*service.names.lock().unwrap(), Default::default(), "noms de la session fermée");
    assert_eq!(essai.recues(membres).await, avant, "membres redemandés après la déconnexion");
}

/// Prévient quand elle est lâchée.
struct Temoin(Arc<AtomicBool>);

impl Drop for Temoin {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Les tâches d'une session (#1612) : arrêtées et lâchées quand `end` rend la main. Ce qui
/// garde l'ancienne session (ses gestionnaires d'événements) ne lance plus rien, et celles
/// de la session suivante tournent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_taches_s_arretent_avec_leur_session() {
    let ancienne = SessionTasks::new();
    let lachee = Arc::new(AtomicBool::new(false));
    let temoin = Temoin(lachee.clone());
    ancienne.spawn(async move {
        let _temoin = temoin;
        std::future::pending::<()>().await;
    });
    ancienne.end().await;
    assert!(lachee.load(Ordering::Relaxed), "tâche encore en vie après la fin de la session");

    let lance = |taches: &SessionTasks| {
        let (dire, attendre) = tokio::sync::oneshot::channel();
        taches.spawn(async move { dire.send(()).unwrap() });
        tokio::time::timeout(PATIENCE, attendre)
    };
    assert!(lance(&ancienne).await.expect("tâche ni lancée ni lâchée").is_err(), "lancée après la fin de sa session");
    assert!(lance(&SessionTasks::new()).await.unwrap().is_ok(), "la session suivante ne lance plus rien");
}
