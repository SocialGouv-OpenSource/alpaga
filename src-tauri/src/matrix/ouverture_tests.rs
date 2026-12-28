//! Ouvrir un canal quand le serveur tarde (#1549). La base locale ne sait pas toujours
//! si un canal est chiffré : le SDK le demande alors au serveur, et insiste pendant un
//! quart d'heure. Seul ce canal attend ; le reste de l'app continue. Sur le banc
//! d'essai de `session_tests` : faux serveur Matrix, faux hôte, sans réseau.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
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
    messages_tests::received,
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
    tokio::time::sleep(Duration::from_millis(300)).await;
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
    tokio::time::sleep(Duration::from_millis(300)).await;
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
            if refus.load(Ordering::Relaxed) {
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

/// Un message envoyé pendant que son canal s'ouvre part quand même, le canal fermé
/// entre-temps. Il ne rouvre pas le canal, que personne ne regarde plus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_message_envoye_pendant_l_ouverture_part_meme_canal_ferme() {
    let essai = Essai::new().await;
    essai.serveur.mock_room_send().ok(event_id!("$envoi")).mount().await;
    let ouverture = essai.ouvrir_lent().await;
    let service = essai.bench.service.clone();
    let envoi = tokio::spawn(service.send_message(LENT.into(), None, "À demain".into(), None, Vec::new(), None));
    tokio::time::sleep(Duration::from_millis(300)).await;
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

// ---- relecture croisée avant la 0.4.29

/// Répond `reponse` aux requêtes dont le chemin contient `mot`, tant que `actif`.
async fn tant_que(essai: &Essai, mot: &'static str, actif: &Arc<AtomicBool>, reponse: ResponseTemplate) {
    let actif = actif.clone();
    Mock::given(wiremock_any())
        .and(move |requete: &Request| actif.load(Ordering::Relaxed) && requete.url.path().contains(mot))
        .respond_with(reponse)
        .with_priority(1)
        .mount(essai.serveur.server())
        .await;
}
use matrix_sdk::test_utils::wiremock::matchers::any as wiremock_any;

/// Aller à un message pendant une panne : la réponse vient en moins d'une demi-minute.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relecture_aller_au_message_pendant_une_panne() {
    let essai = Essai::new().await;
    essai.repond();
    let panne = Arc::new(AtomicBool::new(true));
    tant_que(&essai, "/context/", &panne, ResponseTemplate::new(503)).await;
    let service = &essai.bench.service;
    service.clone().timeline_open(LENT.into(), None).await.unwrap();
    let vise = tokio::spawn(service.clone().timeline_focus(LENT.into(), "$ancien".into()));
    tokio::time::sleep(Duration::from_secs(30)).await;
    let demandes = essai.recues(|requete| requete.url.path().contains("/context/")).await;
    assert!(vise.is_finished(), "toujours en attente après 30 s et {demandes} demandes, sans rien dire");
}

/// Après la déconnexion, plus rien de l'ancienne session : ni requête, ni nom en mémoire.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relecture_rien_ne_survit_a_la_deconnexion() {
    let essai = Essai::new().await;
    essai.repond();
    let panne = Arc::new(AtomicBool::new(true));
    tant_que(&essai, "/members", &panne, ResponseTemplate::new(503)).await;
    let service = &essai.bench.service;
    service.clone().timeline_open(LENT.into(), None).await.unwrap();
    let membres = |requete: &Request| requete.url.path().ends_with("/members");
    essai.attendre("membres du canal", membres).await;
    Mock::given(method("POST"))
        .and(path_regex("/logout$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(essai.serveur.server())
        .await;
    tokio::time::timeout(PATIENCE, service.clone().logout()).await.unwrap().unwrap();
    let avant = essai.recues(membres).await;
    let noms_avant = service.names.lock().unwrap().len();
    panne.store(false, Ordering::Relaxed);
    let fiche = json!({ "type": "m.room.member", "state_key": OTHER, "sender": OTHER, "event_id": "$fiche", "room_id": LENT, "origin_server_ts": 1, "content": { "membership": "join", "displayname": "Autre Membre" } });
    Mock::given(method("GET"))
        .and(path_regex("/members$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": [fiche] })))
        .mount(essai.serveur.server())
        .await;
    tokio::time::sleep(Duration::from_secs(20)).await;
    let (apres, noms) = (essai.recues(membres).await, service.names.lock().unwrap().clone());
    assert!(
        apres == avant && noms.is_empty(),
        "requêtes après la déconnexion : {}, noms : {noms_avant} puis {noms:?}",
        apres - avant
    );
}

/// Un nom demandé sans réseau est redemandé à l'ouverture suivante.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relecture_nom_demande_sans_reseau_redemande() {
    const GRAND: &str = "!grand:localhost";
    const AUTEUR: &str = "@auteur:localhost";
    let essai = Essai::new().await;
    essai.repond();
    let mut grand = room(vec![message(AUTEUR, "$grand", 2, "Bonjour")], 0, vec![], vec![]);
    grand["summary"] = json!({ "m.joined_member_count": 3000 });
    sync(&essai.bench, &essai.serveur, json!({ "next_batch": "s2", "rooms": { "join": { GRAND: grand } } })).await;
    let coupe = Arc::new(AtomicBool::new(true));
    let actif = coupe.clone();
    Mock::given(method("GET"))
        .and(path_regex("/profile/.*auteur"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "displayname": "Nom de l'auteur" })))
        .mount(essai.serveur.server())
        .await;
    Mock::given(method("GET"))
        .and(move |requete: &Request| actif.load(Ordering::Relaxed) && requete.url.path().contains("/profile/"))
        .respond_with_err(|_: &Request| std::io::Error::from(std::io::ErrorKind::ConnectionReset))
        .with_priority(1)
        .mount(essai.serveur.server())
        .await;
    let service = &essai.bench.service;
    let profil = |requete: &Request| requete.url.path().contains("/profile/") && requete.url.path().contains("auteur");
    service.clone().timeline_open(GRAND.into(), None).await.unwrap();
    essai.attendre("nom de l'auteur", profil).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let avant = essai.recues(profil).await;
    coupe.store(false, Ordering::Relaxed);
    service.timeline_close(GRAND.into(), None).await;
    service.clone().timeline_open(GRAND.into(), None).await.unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    let apres = essai.recues(profil).await;
    let noms = service.names.lock().unwrap().get(AUTEUR).cloned();
    assert!(noms.is_some(), "{avant} demande(s) sans réseau, {} après son retour", apres - avant);
}

/// Fermé juste quand le message visé arrive : le canal n'est plus dit ouvert sur lui.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relecture_ferme_quand_le_message_vise_arrive() {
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

/// Qui écrivait quand on a quitté le canal ne l'écrit plus quand on y revient.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relecture_ecrit_encore_au_retour() {
    let essai = Essai::new().await;
    essai.repond();
    let service = &essai.bench.service;
    let ecrit = |lot: &str, qui: Value| json!({ "next_batch": lot, "rooms": { "join": { AUTRE: { "ephemeral": { "events": [{ "type": "m.typing", "content": { "user_ids": qui } }] } } } } });
    let dernier = || essai.bench.emitted("typing").pop();
    service.clone().timeline_open(AUTRE.into(), None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    sync(&essai.bench, &essai.serveur, ecrit("s2", json!([OTHER]))).await;
    essai.bench.until_emitted(|| dernier().is_some().then_some(()).ok_or("écrit".into())).await;
    service.timeline_close(AUTRE.into(), None).await;
    sync(&essai.bench, &essai.serveur, ecrit("s3", json!([]))).await;
    service.clone().timeline_open(AUTRE.into(), None).await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(dernier().unwrap()["names"], json!([]), "canal rouvert");
}

/// Deux envois de la même liste de messages : le plus récent part le dernier.
#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn relecture_ordre_des_envois_de_messages() {
    let essai = Essai::new().await;
    essai.repond();
    essai.autre_s_ouvre().await;
    let service = &essai.bench.service;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let mut faux = 0;
    for tour in 0..30 {
        let id = format!("$tour{tour}");
        // Un envoi en cours, celui d'un grand canal par exemple, retient les autres.
        let (pris, prise) = std::sync::mpsc::channel();
        let (libere, liberation) = std::sync::mpsc::channel::<()>();
        let tenant = {
            let service = service.clone();
            std::thread::spawn(move || {
                let _tenu = service.emitting.lock().unwrap();
                pris.send(()).unwrap();
                let _ = liberation.recv();
            })
        };
        prise.recv().unwrap();
        let ancien = {
            let service = service.clone();
            tokio::spawn(async move { service.reemit(AUTRE, None).await })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        let corps = json!({ "next_batch": format!("t{tour}"), "rooms": { "join": { AUTRE: { "timeline": { "events": [message(OTHER, &id, 10 + tour, "Suite")], "limited": false } } } } });
        sync(&essai.bench, &essai.serveur, corps).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        libere.send(()).unwrap();
        tenant.join().unwrap();
        ancien.await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let dernier =
            essai.bench.emitted("timeline").into_iter().filter(|envoi| envoi["roomId"] == AUTRE).next_back().unwrap();
        if !dernier.to_string().contains(&id) {
            faux += 1;
        }
    }
    assert_eq!(faux, 0, "le dernier message manque au dernier envoi, {faux} fois sur 30");
}

/// Le dernier envoi d'un événement pour `AUTRE`, une fois que plus rien ne part.
async fn dernier_envoi(essai: &Essai, nom: &str) -> Value {
    let mut compte = 0;
    loop {
        tokio::time::sleep(Duration::from_millis(150)).await;
        let envois = essai.bench.emitted(nom);
        if envois.len() == compte {
            return envois.into_iter().rfind(|envoi| envoi["roomId"] == AUTRE).unwrap_or(Value::Null);
        }
        compte = envois.len();
    }
}

/// Le canal demandé de nouveau pendant qu'un épinglé arrive : la dernière liste reçue le
/// contient.
#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn relecture_ordre_des_envois_d_epingles() {
    let essai = Essai::new().await;
    essai.repond();
    essai.autre_s_ouvre().await;
    let service = &essai.bench.service;
    let (mut vus, mut perdus) = (0, Vec::new());
    for tour in 0..150 {
        let id = format!("$epingle{tour}");
        let epingle = super::unread_tests::state(
            "m.room.pinned_events",
            "",
            OTHER,
            &format!("$etat{tour}"),
            json!({ "pinned": [&id] }),
        );
        let corps = json!({ "next_batch": format!("e{tour}"), "rooms": { "join": { AUTRE: { "timeline": { "events": [message(OTHER, &id, 10 + tour, "Suite"), epingle], "limited": false } } } } });
        let rouvre = {
            let service = service.clone();
            tokio::spawn(async move {
                for _ in 0..40 {
                    service.clone().timeline_open(AUTRE.into(), None).await.unwrap();
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            })
        };
        sync(&essai.bench, &essai.serveur, corps).await;
        rouvre.await.unwrap();
        if !dernier_envoi(&essai, "pins").await.to_string().contains(&id) {
            perdus.push(tour);
        }
        vus += usize::from(essai.bench.emitted("pins").iter().any(|envoi| envoi.to_string().contains(&id)));
    }
    println!("épinglés : {vus} vus sur 150, dernière liste sans lui aux tours {perdus:?}");
    assert!(vus > 0 && perdus.is_empty(), "épinglés : {vus} vus sur 150, dernière liste sans lui aux tours {perdus:?}");
}

/// De même pour les messages, quand les noms se rafraîchissent pendant qu'un message arrive.
#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn relecture_ordre_des_rafraichissements() {
    let essai = Essai::new().await;
    essai.repond();
    essai.autre_s_ouvre().await;
    let service = &essai.bench.service;
    let mut perdus = Vec::new();
    for tour in 0..150 {
        let id = format!("$suite{tour}");
        let corps = json!({ "next_batch": format!("r{tour}"), "rooms": { "join": { AUTRE: { "timeline": { "events": [message(OTHER, &id, 10 + tour, "Suite")], "limited": false } } } } });
        let rafraichit: Vec<_> = (0..3)
            .map(|_| {
                let service = service.clone();
                tokio::spawn(async move {
                    for _ in 0..40 {
                        service.reemit(AUTRE, None).await;
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                })
            })
            .collect();
        sync(&essai.bench, &essai.serveur, corps).await;
        for tache in rafraichit {
            tache.await.unwrap();
        }
        if !dernier_envoi(&essai, "timeline").await.to_string().contains(&id) {
            perdus.push(tour);
        }
    }
    println!("messages : dernière liste sans le dernier aux tours {perdus:?}");
    assert!(perdus.is_empty(), "messages : dernière liste sans le dernier aux tours {perdus:?}");
}
