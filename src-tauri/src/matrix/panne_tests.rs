//! Alpaga lancé pendant une panne du serveur (#1544). Le serveur répond, mais par
//! une erreur 503 : le SDK relance alors ses requêtes pendant un quart d'heure, là
//! où il abandonne tout de suite sans réseau. Une session vérifiée s'ouvre quand
//! même, avec ce que garde la base locale. Une session qui ne l'est pas attend : sa
//! clé de récupération est demandée avant que l'app ne s'ouvre.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use matrix_sdk::{
    Client,
    authentication::matrix::MatrixSession,
    encryption::VerificationState,
    linked_chunk::{LinkedChunkId, Update},
    ruma::{OwnedUserId, RoomId, UserId},
    test_utils::wiremock::{
        Mock, MockBuilder, Request, ResponseTemplate,
        matchers::{any, method, path_regex},
    },
};
use matrix_sdk_ui::sync_service::SyncService;
use serde_json::{Value, json};

use super::{
    first_sync, sending,
    session_tests::{Bench, FauxServeur, PATIENCE, mock_server, user_id},
    unread_tests::{channel, message, room, rooms_when, state, sync, timeline_with},
};
use crate::storage::StoredSession;

const CANAL: &str = "!canal:localhost";
/// Le nom du compte dans ce canal, que la base locale garde.
const NOM: &str = "Compte d'essai";
/// Le temps laissé à une session non vérifiée pour s'ouvrir à tort.
const ATTENTE: Duration = Duration::from_secs(5);

/// Un serveur qui tient les clés du compte, et répond 503 pendant sa panne.
struct Serveur {
    faux: FauxServeur,
    panne: Arc<AtomicBool>,
}

/// Ce que la panne touche : tout, ou les requêtes dont le chemin contient l'un de
/// ces mots.
const TOUT: &[&str] = &[""];

impl Serveur {
    /// `sauvegarde` : le compte a une sauvegarde des clés.
    async fn new(sauvegarde: bool) -> Self {
        let faux = mock_server().await;
        faux.mock_versions().ok().mount().await;
        faux.mock_crypto_endpoints_preset().await;
        // Pas `mock_room_keys_version` : elle n'accepte que le jeton par défaut du SDK.
        let version = if sauvegarde {
            ResponseTemplate::new(200).set_body_json(json!({
                "algorithm": "m.megolm_backup.v1.curve25519-aes-sha2",
                "auth_data": { "public_key": "hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo", "signatures": {} },
                "count": 1, "etag": "1", "version": "1",
            }))
        } else {
            ResponseTemplate::new(404).set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "No backup found" }))
        };
        Mock::given(method("GET"))
            .and(path_regex("/room_keys/version$"))
            .respond_with(version)
            .mount(faux.server())
            .await;
        Self { faux, panne: Arc::new(AtomicBool::new(false)) }
    }

    /// Un appareil du compte. Le faux serveur ne range les clés que d'un jeton qu'il
    /// a donné lui-même.
    async fn appareil(&self, id: &str) -> Client {
        self.faux.client_builder_for_crypto_end_to_end(&compte(), id.into()).build().await
    }

    /// La panne commence. À monter après les réponses propres à l'essai : wiremock
    /// décale les réponses qu'on retire quand leurs priorités diffèrent.
    async fn tombe(&self, touche: &'static [&'static str]) {
        self.monter_panne(touche, |reponse| {
            reponse.respond_with(ResponseTemplate::new(503).set_body_string("Service Unavailable"))
        })
        .await;
    }

    /// La panne d'une passerelle : elle attend trois secondes avant de répondre 503 (#1591).
    async fn tombe_lentement(&self, touche: &'static [&'static str]) {
        self.monter_panne(touche, |reponse| {
            reponse.respond_with(ResponseTemplate::new(503).set_delay(Duration::from_secs(3)))
        })
        .await;
    }

    /// Le réseau coupe : la connexion se ferme sans aucune réponse.
    async fn coupe(&self, touche: &'static [&'static str]) {
        self.monter_panne(touche, |reponse| {
            reponse.respond_with_err(|_: &Request| std::io::Error::from(std::io::ErrorKind::ConnectionReset))
        })
        .await;
    }

    async fn monter_panne(&self, touche: &'static [&'static str], reponse: impl FnOnce(MockBuilder) -> Mock) {
        self.panne.store(true, Ordering::Relaxed);
        let panne = self.panne.clone();
        let demande = Mock::given(any()).and(move |requete: &Request| {
            panne.load(Ordering::Relaxed) && touche.iter().any(|mot| requete.url.path().contains(mot))
        });
        reponse(demande).with_priority(1).mount(self.faux.server()).await;
    }

    fn revient(&self) {
        self.panne.store(false, Ordering::Relaxed);
    }

    /// Le serveur accepte les connexions, et ne répond plus à rien (#1548).
    async fn se_tait(&self) {
        self.panne.store(true, Ordering::Relaxed);
        let panne = self.panne.clone();
        Mock::given(any())
            .and(move |_: &Request| panne.load(Ordering::Relaxed))
            .respond_with(ResponseTemplate::new(200).set_delay(PATIENCE * 10))
            .with_priority(1)
            .mount(self.faux.server())
            .await;
    }

    /// Le nom et l'avatar du compte, changés quand `change` devient vrai.
    async fn profil(&self, change: Arc<AtomicBool>) {
        for (champ, cle, avant, apres) in [
            ("displayname", "displayname", NOM, "Nom changé ailleurs"),
            ("avatar_url", "avatar_url", "mxc://localhost/avant", "mxc://localhost/apres"),
        ] {
            let change = change.clone();
            Mock::given(method("GET"))
                .and(path_regex(format!("/profile/.*/{champ}$")))
                .respond_with(move |_: &Request| {
                    let valeur = if change.load(Ordering::Relaxed) { apres } else { avant };
                    ResponseTemplate::new(200).set_body_json(json!({ cle: valeur }))
                })
                .mount(self.faux.server())
                .await;
        }
    }

    /// Demandes du nom ou de l'avatar du compte, reçues depuis le début.
    async fn demandes_du_profil(&self) -> usize {
        let recues = self.faux.server().received_requests().await.unwrap();
        recues.iter().filter(|requete| requete.url.path().contains("/profile/")).count()
    }
}

fn compte() -> OwnedUserId {
    UserId::parse(user_id()).unwrap()
}

/// Une session d'Alpaga rangée dans le trousseau, et ouverte sur ce serveur.
async fn ouvrir_session(serveur: &Serveur) -> Bench {
    let session: MatrixSession = serveur.appareil("ALPAGA").await.matrix_auth().session().unwrap();
    let bench = Bench::new();
    bench.set_stored(StoredSession {
        homeserver: serveur.faux.uri(),
        session,
        passphrase: "phrase-d-essai".into(),
        store_id: "base".into(),
        other_server: false,
    });
    bench.add_store("base");
    bench.service.clone().restore().await;
    bench
}

/// Les états de session envoyés à l'interface, dans l'ordre.
fn etats(bench: &Bench) -> Vec<String> {
    bench.emitted("session").iter().map(|etat| etat["kind"].as_str().unwrap().to_owned()).collect()
}

/// Attend un état de session, parmi ceux envoyés après les `deja` premiers.
async fn attendre_etat(bench: &Bench, deja: usize, attendu: &str) {
    bench
        .until_emitted(|| {
            let recus = etats(bench).split_off(deja);
            recus.iter().any(|etat| etat == attendu).then_some(()).ok_or(format!("{attendu} attendu : {recus:?}"))
        })
        .await;
}

/// Une session vérifiée, avec un canal chiffré et son message, puis l'app fermée. La
/// sauvegarde des clés, s'il y en a une, n'est pas ouverte sur cet appareil.
async fn session_verifiee(serveur: &Serveur) -> Bench {
    let bench = ouvrir_session(serveur).await;
    let me = user_id();
    let mut canal = room(vec![message(&me, "$bonjour", 2, "Bonjour")], 0, vec![], vec![]);
    // La synchronisation de l'app demande toujours cet état : sans lui, l'ouverture
    // du canal irait le chercher sur le serveur.
    let chiffrement = json!({ "algorithm": "m.megolm.v1.aes-sha2" });
    let etat_du_canal = canal["state"]["events"].as_array_mut().unwrap();
    etat_du_canal.push(state("m.room.encryption", "", &me, "$chiffrement", chiffrement));
    let membre = json!({ "membership": "join", "displayname": NOM });
    etat_du_canal.push(state("m.room.member", &me, &me, "$nom", membre));
    sync(&bench, &serveur.faux, json!({ "next_batch": "s1", "rooms": { "join": { CANAL: canal } } })).await;
    let client = bench.service.client().await.unwrap();
    client.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    serveur
        .faux
        .mock_sync()
        .ok_and_run(&client, |builder| {
            builder.add_change_device(&compte());
        })
        .await;
    assert_eq!(client.encryption().verification_state().get(), VerificationState::Verified);
    // Le SDK garde l'avatar lu sur le serveur, s'il y en a un.
    let _ = client.account().get_avatar_url().await;
    drop(client);
    bench.close_app().await;
    bench
}

/// Relance l'app et attend son ouverture. La durée s'écrit sans être vérifiée : elle
/// dépend de la machine. La preuve est l'ordre : la panne dure encore. Rend le nombre d'états de session et
/// d'états de synchronisation envoyés avant la relance.
async fn relancer(bench: &mut Bench) -> (usize, usize) {
    let deja = (etats(bench).len(), bench.emitted("sync-status").len());
    bench.reopen_app();
    let debut = Instant::now();
    tauri::async_runtime::spawn(bench.service.clone().restore());
    attendre_etat(bench, deja.0, "ready").await;
    // Dès cet instant l'interface ouvre un canal : la session doit être en place.
    bench.service.client().await.expect("ouverte avant que la session soit en place");
    println!("ouverte en {:?}", debut.elapsed());
    deja
}

/// Attend un état `ready` dont ces deux champs ont ces valeurs, le dernier envoyé.
async fn attendre_ouverte(bench: &Bench, verifiee: bool, sans_cles: bool) {
    bench
        .until_emitted(|| {
            let etat = bench.emitted("session").pop().unwrap();
            (etat["kind"] == "ready" && etat["verified"] == verifiee && etat["keysMissing"] == sans_cles)
                .then_some(())
                .ok_or(format!("vérifiée {verifiee}, sans clés {sans_cles} attendus : {etat}"))
        })
        .await;
}

async fn message_lisible(bench: &Bench) {
    tokio::time::timeout(PATIENCE, bench.service.clone().timeline_open(CANAL.into(), None))
        .await
        .expect("le canal attend le serveur")
        .unwrap();
    let (messages, _) = timeline_with(bench, CANAL, None, 1).await;
    assert_eq!(messages[0].1, "$bonjour");
}

/// Une session vérifiée s'ouvre sans attendre le serveur, avec ses salons et leurs
/// messages, même si sa sauvegarde des clés n'est pas ouverte ici. L'interface sait
/// que la synchronisation est en panne, puis qu'elle repart, sans relancer l'app.
/// L'ordre fait la preuve : `ready` arrive avant `revient()`, quand le serveur répond
/// encore 503 à tout.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_verifiee_lancee_pendant_une_panne() {
    let serveur = Serveur::new(true).await;
    let mut bench = session_verifiee(&serveur).await;
    serveur.tombe(TOUT).await;
    let (deja, pannes_deja) = relancer(&mut bench).await;
    attendre_ouverte(&bench, true, false).await;
    rooms_when(&bench, "canal de la base locale", |rooms| channel(rooms, CANAL).is_some()).await;

    let synchronisation = |attendu: bool| {
        let recus = bench.emitted("sync-status").split_off(pannes_deja);
        (recus.last() == Some(&json!(attendu))).then_some(()).ok_or(format!("dernier {attendu} attendu : {recus:?}"))
    };
    bench.until_emitted(|| synchronisation(false)).await;
    message_lisible(&bench).await;

    serveur.revient();
    bench.until_emitted(|| synchronisation(true)).await;
    // La sauvegarde pas ouverte ici se dit dès que le serveur la dit.
    attendre_ouverte(&bench, true, true).await;
    let sync = bench.service.active.lock().await.as_ref().unwrap().sync.clone();
    let repond = tokio::time::timeout(PATIENCE, first_sync(&sync)).await;
    assert_eq!(repond, Ok(true), "le serveur est revenu, la synchronisation non");
    assert!(!etats(&bench)[deja..].contains(&"needsRecovery".to_owned()), "{:?}", etats(&bench));
}

/// Le serveur accepte les connexions et ne répond jamais (#1548) : l'app s'ouvre sans
/// attendre le nom ni l'avatar du compte, avec ceux que l'appareil connaît. Au retour du
/// serveur, ils se corrigent sans relancer l'app.
/// L'ordre fait la preuve : à l'ouverture, les premières demandes n'ont pas abouti. Un
/// moteur qui les attend les a déjà refaites trois fois.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nom_et_avatar_du_compte_sans_attendre_le_serveur() {
    let serveur = Serveur::new(false).await;
    let change = Arc::new(AtomicBool::new(false));
    serveur.profil(change.clone()).await;
    let mut bench = session_verifiee(&serveur).await;
    serveur.se_tait().await;
    let demandes = serveur.demandes_du_profil().await;
    let (deja, _) = relancer(&mut bench).await;
    let refaites = serveur.demandes_du_profil().await - demandes;
    assert!(refaites <= 2, "ouverte après {refaites} demandes du nom et de l'avatar");
    let ouverte = bench.emitted("session").split_off(deja).into_iter().find(|etat| etat["kind"] == "ready").unwrap();
    assert_eq!((&ouverte["displayName"], &ouverte["avatar"]), (&json!(NOM), &json!("mxc://localhost/avant")));
    rooms_when(&bench, "canal de la base locale", |rooms| channel(rooms, CANAL).is_some()).await;

    change.store(true, Ordering::Relaxed);
    serveur.revient();
    bench
        .until_emitted(|| {
            let etat = bench.emitted("session").pop().unwrap();
            (etat["displayName"] == "Nom changé ailleurs" && etat["avatar"] == "mxc://localhost/apres")
                .then_some(())
                .ok_or(format!("nouveau nom et nouvel avatar attendus : {etat}"))
        })
        .await;
}

/// Le serveur répond, sauf sur la sauvegarde des clés, qui n'est pas ouverte sur cet
/// appareil. Sa réponse ne retient ni l'ouverture, ni la perte de la vérification :
/// la clé est demandée aussitôt.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verification_perdue_pendant_que_la_sauvegarde_se_tait() {
    let serveur = Serveur::new(true).await;
    coffre(&serveur).await;
    let mut bench = session_verifiee(&serveur).await;
    let autre = serveur.appareil("AUTRE").await;
    serveur.faux.mock_sync().ok_and_run(&autre, |_| {}).await;
    serveur.tombe(&["/room_keys/version"]).await;
    let (deja, _) = relancer(&mut bench).await;
    attendre_ouverte(&bench, true, false).await;

    // L'autre appareil refait les clés de signature du compte.
    autre.encryption().bootstrap_cross_signing(None).await.expect("nouvelles clés de signature");
    let client = bench.service.client().await.unwrap();
    let (cles, moi) = (client.encryption(), compte());
    tokio::time::timeout(PATIENCE, cles.request_user_identity(&moi)).await.expect("clés du compte non relues").unwrap();
    drop(client);
    attendre_etat(&bench, deja, "needsRecovery").await;
}

/// Le serveur répond, mais refuse la synchronisation à chaque reprise : l'interface
/// ne reçoit que la panne, sans retour annoncé pour une seconde.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn synchronisation_refusee_a_chaque_reprise() {
    let serveur = Serveur::new(false).await;
    let mut bench = session_verifiee(&serveur).await;
    serveur.tombe(&["/sync"]).await;
    let (_, deja) = relancer(&mut bench).await;
    let recus = || bench.emitted("sync-status").split_off(deja);
    bench
        .until_emitted(|| (recus().len() >= 3).then_some(()).ok_or(format!("trois pannes attendues : {:?}", recus())))
        .await;
    assert!(recus().iter().all(|marche| marche == &json!(false)), "{:?}", recus());
}

/// Le serveur met trois secondes à refuser chaque reprise (#1591) : plus que le temps au
/// bout duquel une reprise passe pour stable. Aucun retour n'est annoncé tant qu'il n'a
/// pas répondu ; il l'est ensuite.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn synchronisation_refusee_lentement() {
    let serveur = Serveur::new(false).await;
    let mut bench = session_verifiee(&serveur).await;
    serveur.tombe_lentement(&["/sync"]).await;
    let (_, deja) = relancer(&mut bench).await;
    trois_echecs(&bench, deja).await;
    let recus = || bench.emitted("sync-status").split_off(deja);
    assert!(recus().iter().all(|marche| marche == &json!(false)), "{:?}", recus());

    serveur.revient();
    bench
        .until_emitted(|| {
            (recus().last() == Some(&json!(true))).then_some(()).ok_or(format!("retour attendu : {:?}", recus()))
        })
        .await;
}

/// Pendant ces refus lents, les envois en pause repartent sans attendre que la
/// synchronisation réponde (#1591) : le serveur les prend peut-être.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn envois_relances_pendant_un_refus_lent() {
    let serveur = Serveur::new(false).await;
    let mut bench = session_verifiee(&serveur).await;
    serveur.tombe_lentement(&["/sync"]).await;
    let (_, deja) = relancer(&mut bench).await;
    let envois = bench.service.client().await.unwrap().send_queue();
    envois.set_enabled(false).await;
    tokio::time::timeout(PATIENCE, async {
        while !envois.is_enabled() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("envois encore en pause");
    let recus = bench.emitted("sync-status").split_off(deja);
    assert!(!recus.contains(&json!(true)), "relancés après un retour annoncé : {recus:?}");
}

/// Attend que la synchronisation ait raté trois fois : bien après les deux reprises
/// ratées qui font douter du cache.
async fn trois_echecs(bench: &Bench, deja: usize) {
    let echecs = || bench.emitted("sync-status").split_off(deja).iter().filter(|marche| **marche == false).count();
    bench.until_emitted(|| (echecs() >= 3).then_some(()).ok_or(format!("{} échec(s) sur trois", echecs()))).await;
}

/// Le serveur refuse la synchronisation (#1551) : le cache n'y est pour rien, les
/// messages gardés restent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn messages_gardes_quand_le_serveur_refuse() {
    let serveur = Serveur::new(false).await;
    let mut bench = session_verifiee(&serveur).await;
    serveur.tombe(&["/sync"]).await;
    let (_, deja) = relancer(&mut bench).await;
    trois_echecs(&bench, deja).await;
    message_lisible(&bench).await;
}

/// Le réseau coupe la synchronisation sans réponse (#1551) : de même.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn messages_gardes_quand_le_reseau_coupe() {
    let serveur = Serveur::new(false).await;
    let mut bench = session_verifiee(&serveur).await;
    serveur.coupe(&["/sync"]).await;
    let (_, deja) = relancer(&mut bench).await;
    trois_echecs(&bench, deja).await;
    message_lisible(&bench).await;
}

/// Le cache lui-même est abîmé (#562) : sa base refuse chaque synchronisation. Il est
/// vidé, et les nouveaux messages arrivent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cache_abime_vide_et_synchronisation_repartie() {
    let serveur = Serveur::new(false).await;
    let mut bench = session_verifiee(&serveur).await;
    let (_, deja) = relancer(&mut bench).await;
    message_lisible(&bench).await;

    // La base perd les morceaux du canal, que l'app garde encore en mémoire.
    let client = bench.service.client().await.unwrap();
    let canal = RoomId::parse(CANAL).unwrap();
    let base = client.event_cache_store().lock().await.unwrap();
    let base = base.as_clean().expect("cache d'événements");
    base.handle_linked_chunk_updates(LinkedChunkId::Room(&canal), vec![Update::Clear]).await.unwrap();
    drop((base, client));
    let nouveau = message(&user_id(), "$nouveau", 3, "Nouveau");
    let salon = json!({ "initial": false, "limited": true, "prev_batch": "p1", "timeline": [nouveau] });
    Mock::given(method("POST"))
        .and(path_regex("/sync$"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "pos": "2", "lists": {}, "rooms": { CANAL: salon }, "extensions": {} }))
                .set_delay(Duration::from_millis(300)),
        )
        .with_priority(1)
        .mount(serveur.faux.server())
        .await;

    bench
        .until_emitted(|| {
            let recus = bench.emitted("sync-status").split_off(deja);
            let repartie = recus.contains(&json!(false)) && recus.last() == Some(&json!(true));
            repartie.then_some(()).ok_or(format!("une panne puis le retour attendus : {recus:?}"))
        })
        .await;
    let (messages, _) = timeline_with(&bench, CANAL, None, 1).await;
    assert_eq!(messages.last().unwrap().1, "$nouveau");
}

/// Un compte dont un ancien appareil a créé les clés, puis la première connexion de
/// l'app, serveur en marche : la clé de récupération est demandée. L'app se ferme sans
/// qu'on y réponde.
async fn session_non_verifiee() -> (Serveur, Bench) {
    let serveur = Serveur::new(false).await;
    let autre = serveur.appareil("ANCIEN").await;
    serveur.faux.mock_sync().ok_and_run(&autre, |_| {}).await;
    autre.encryption().bootstrap_cross_signing(None).await.expect("clés de signature du compte");
    coffre(&serveur).await;
    let bench = ouvrir_session(&serveur).await;
    attendre_etat(&bench, 0, "needsRecovery").await;
    bench.close_app().await;
    (serveur, bench)
}

/// La clé tapée pendant que le réseau manque n'est pas dite incorrecte, et l'écran de la
/// clé le dit (#1610).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cle_tapee_pendant_une_panne() {
    let (serveur, mut bench) = session_non_verifiee().await;
    let deja = etats(&bench).len();
    bench.reopen_app();
    tauri::async_runtime::spawn(bench.service.clone().restore());
    attendre_etat(&bench, deja, "needsRecovery").await;
    serveur.coupe(TOUT).await;
    let cle = "EsTc LW2K PGiF wKEA 3As5 g5c4 BXwk qeeJ ZJV8 Q9fu gUMN UE4d";
    let refus = bench.service.recover(cle.into()).await.expect_err("clé acceptée sans réseau").to_string();
    assert_eq!(refus, super::key_refusal::KeyRefusal::Unreachable.message());
    let etat = bench.emitted("session").pop().unwrap();
    assert_eq!((&etat["kind"], &etat["error"]), (&json!("needsRecovery"), &json!(refus)), "{etat}");
}

/// À la première connexion, l'écran de la clé suit directement l'attente (#1547) : l'app
/// ne se montre pas entre les deux.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn premiere_connexion_la_cle_est_demandee_sans_montrer_l_app() {
    let (_serveur, bench) = session_non_verifiee().await;
    let etats = etats(&bench);
    assert!(!etats.contains(&"ready".to_owned()), "l'app s'est montrée avant l'écran de la clé : {etats:?}");
}

/// Un état de vérification qui reste inconnu ne bloque personne (#1547) : l'app s'ouvre
/// si le serveur ne répond pas sur les clés du compte, et si le compte n'en a pas. La
/// durée s'écrit sans être vérifiée : le compte sans clés ne paie pas toute la limite.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn etat_de_verification_inconnu_l_app_s_ouvre() {
    for (cas, touche) in [("compte sans clés de signature", &[][..]), ("clés du compte sans réponse", &["/keys/query"])]
    {
        let serveur = Serveur::new(false).await;
        serveur.tombe(touche).await;
        let debut = Instant::now();
        let bench = ouvrir_session(&serveur).await;
        attendre_etat(&bench, 0, "ready").await;
        println!("{cas} : ouverte en {:?}", debut.elapsed());
        attendre_ouverte(&bench, false, false).await;
        bench.close_app().await;
    }
}

/// Sans réseau, le SDK renonce aussitôt à lire le coffre : l'app s'ouvre, personne ne
/// reste bloqué. La clé est demandée au retour du serveur (#1547).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_non_verifiee_lancee_sans_reseau() {
    let (serveur, mut bench) = session_non_verifiee().await;
    serveur.coupe(TOUT).await;
    let (deja, _) = relancer(&mut bench).await;
    assert!(!etats(&bench)[deja..].contains(&"needsRecovery".to_owned()), "{:?}", etats(&bench));
    serveur.revient();
    attendre_etat(&bench, deja, "needsRecovery").await;
}

/// Une session pas encore vérifiée ne s'ouvre pas pendant la panne : elle attend de
/// savoir s'il faut demander la clé, et la demande au retour du serveur. L'app ne
/// s'est montrée à aucun moment avant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_non_verifiee_lancee_pendant_une_panne() {
    let (serveur, mut bench) = session_non_verifiee().await;
    serveur.tombe(TOUT).await;
    let deja = etats(&bench).len();
    bench.reopen_app();
    tauri::async_runtime::spawn(bench.service.clone().restore());
    attendre_etat(&bench, deja, "syncing").await;
    tokio::time::sleep(ATTENTE).await;
    assert_eq!(etats(&bench)[deja..], ["loading", "syncing"], "l'app s'est ouverte sans demander la clé");

    serveur.revient();
    attendre_etat(&bench, deja, "needsRecovery").await;
    assert_eq!(etats(&bench)[deja..], ["loading", "syncing", "needsRecovery"]);
}

/// Le serveur répond à chaque synchronisation, sans rien de neuf.
async fn synchro_qui_repond(serveur: &Serveur) {
    let reponse = ResponseTemplate::new(200).set_body_json(json!({ "pos": "1" }));
    Mock::given(method("POST"))
        .and(path_regex("/sync$"))
        .respond_with(reponse.set_delay(Duration::from_millis(200)))
        .with_priority(2)
        .mount(serveur.faux.server())
        .await;
}

/// Le serveur accepte la déconnexion. Pas `mock_logout` : elle n'accepte que le jeton par
/// défaut du SDK.
async fn deconnexion_acceptee(serveur: &Serveur) {
    Mock::given(method("POST"))
        .and(path_regex("/logout$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(serveur.faux.server())
        .await;
}

/// Requêtes reçues dont le chemin finit par `fin`.
async fn recues(serveur: &Serveur, fin: &str) -> usize {
    let recues = serveur.faux.server().received_requests().await.unwrap();
    recues.iter().filter(|requete| requete.url.path().ends_with(fin)).count()
}

/// La synchronisation est arrêtée pour de bon : aucune des deux boucles ne tourne, et le
/// serveur ne reçoit plus rien pendant `calme`. Une demande partie juste avant l'arrêt peut
/// y arriver après, si la machine est chargée : le compte repart alors. Une boucle en marche,
/// elle, demande toutes les 200 ms (`synchro_qui_repond`) : le calme ne vient jamais.
async fn vraiment_arretee(serveur: &Serveur, sync: &SyncService, calme: Duration) {
    let limite = Instant::now() + calme + Duration::from_secs(10);
    let mut avant = recues(serveur, "/sync").await;
    loop {
        // La boucle du chiffrement garde ce permis tant qu'elle tourne ; un ordre d'arrêt
        // sans boucle pour l'écouter est refusé.
        assert!(sync.try_get_encryption_sync_permit().is_some(), "la boucle du chiffrement tourne encore");
        assert!(sync.room_list_service().stop_sync().is_err(), "la boucle de la liste des salons tourne encore");
        tokio::time::sleep(calme).await;
        let apres = recues(serveur, "/sync").await;
        if apres == avant {
            break;
        }
        assert!(Instant::now() < limite, "arrêtée, et demande encore");
        avant = apres;
    }
}

/// Déconnecte et attend l'écran de connexion, bien avant le quart d'heure du SDK. Rend
/// ce que cet écran affiche.
async fn deconnecter(bench: &Bench) -> Value {
    // Abandonnée avec l'essai s'il échoue : le banc l'attendrait pour se fermer.
    let mut sortie = tokio::task::JoinSet::new();
    sortie.spawn(bench.service.clone().logout());
    let finie = tokio::time::timeout(Duration::from_secs(60), sortie.join_next()).await.is_ok();
    assert!(finie, "toujours pas déconnecté, session rangée : {}", bench.stored().is_some());
    bench.emitted("session").pop().unwrap()
}

/// Se déconnecter pendant une panne (#1608) : la session quitte le trousseau avant
/// toute attente, puis la base s'efface sans l'accord du serveur, et l'écran le dit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deconnexion_pendant_une_panne() {
    let serveur = Serveur::new(false).await;
    let mut bench = session_verifiee(&serveur).await;
    relancer(&mut bench).await;
    serveur.tombe(TOUT).await;
    let service = bench.service.clone();
    // Une autre commande tient la session : la déconnexion n'en est qu'au début.
    let tenu = service.active.lock().await;
    let debut = async {
        let limite = Instant::now() + PATIENCE;
        while bench.stored().is_some() {
            assert!(Instant::now() < limite, "session toujours rangée pendant l'attente");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(etats(&bench).last().unwrap(), "ready");
        drop(tenu);
    };
    // Un second clic pendant l'attente ne retire pas l'avertissement de l'écran.
    let (_, _, ()) = tokio::join!(deconnecter(&bench), deconnecter(&bench), debut);
    let etat = bench.emitted("session").pop().unwrap();
    assert_eq!(etat["kind"], "loggedOut");
    assert!(etat["notice"].as_str().unwrap_or_default().contains("Le serveur n’a pas répondu"), "{etat}");
    assert_eq!(etat["error"], Value::Null);
    assert!(bench.stored().is_none());
    assert_eq!(bench.stores(), Vec::<String>::new(), "base gardée");
}

/// La base ne s'efface pas à la déconnexion (#1612), comme sous Windows quand un de ses
/// fichiers est encore ouvert ; ici, un dossier protégé. L'écran de connexion arrive quand
/// même, et la base part au lancement suivant, même si le trousseau ne se lit pas alors.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn base_qui_ne_s_efface_pas_a_la_deconnexion() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let serveur = Serveur::new(false).await;
    let mut bench = session_verifiee(&serveur).await;
    relancer(&mut bench).await;
    deconnexion_acceptee(&serveur).await;
    let base = bench.stores_dir().join(&bench.stores()[0]);
    let protege = base.join("protege");
    fs::create_dir(&protege).unwrap();
    fs::write(protege.join("fichier"), b"").unwrap();
    fs::set_permissions(&protege, fs::Permissions::from_mode(0o500)).unwrap();

    let etat = deconnecter(&bench).await;
    assert_eq!(etat["kind"], "loggedOut");
    let restee = base.exists();
    fs::set_permissions(&protege, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(restee, "base effacée malgré le dossier protégé : l'essai ne prouve rien");

    bench.add_store("autre-base");
    bench.lock_keyring();
    bench.reopen_app();
    bench.service.clone().restore().await;
    assert_eq!(bench.stores(), ["autre-base"], "seule la base qui devait s'effacer part");
}

/// Une recherche par e-mail attend le jeton du serveur d'identité pendant la panne : la
/// déconnexion n'attend pas ce jeton (#1608).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deconnexion_pendant_une_recherche_par_adresse() {
    let serveur = Serveur::new(false).await;
    let mut bench = session_verifiee(&serveur).await;
    relancer(&mut bench).await;
    deconnexion_acceptee(&serveur).await;
    serveur.tombe(&["/openid/"]).await;
    let (service, client) = (bench.service.clone(), bench.service.client().await.unwrap());
    let recherche = tokio::spawn(async move { service.identity_token(&client).await });
    let limite = Instant::now() + PATIENCE;
    while recues(&serveur, "/openid/request_token").await == 0 {
        assert!(Instant::now() < limite, "jeton jamais demandé");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let etat = deconnecter(&bench).await;
    assert!(!recherche.is_finished(), "la recherche n'attendait plus");
    recherche.abort();
    assert_eq!((&etat["kind"], &etat["notice"]), (&json!("loggedOut"), &Value::Null), "{etat}");
}

/// Arrêtée juste après son départ, la synchronisation s'arrête vraiment (#1609) : le SDK
/// perd ce premier ordre, Alpaga le redonne.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn synchronisation_arretee_juste_apres_son_depart() {
    let serveur = Serveur::new(false).await;
    synchro_qui_repond(&serveur).await;
    let mut bench = session_verifiee(&serveur).await;
    relancer(&mut bench).await;
    let sync = bench.service.active.lock().await.as_ref().unwrap().sync.clone();
    for tour in 0..20 {
        let arret = tokio::time::timeout(Duration::from_secs(20), sending::stop_sync(sync.clone())).await;
        assert!(arret.is_ok(), "tour {tour} : toujours pas arrêtée après 20 s");
        vraiment_arretee(&serveur, &sync, Duration::from_millis(500)).await;
        sync.start().await;
    }
}

/// L'ordre d'arrêt attend la boucle du chiffrement (#1636). Elle part ici une seconde après
/// celle de la liste des salons : donné entre les deux, l'ordre se perdait pour elle, et
/// l'arrêt ne finissait jamais.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ordre_d_arret_attend_la_boucle_du_chiffrement() {
    let serveur = Serveur::new(false).await;
    synchro_qui_repond(&serveur).await;
    let mut bench = session_verifiee(&serveur).await;
    relancer(&mut bench).await;
    let sync = bench.service.active.lock().await.as_ref().unwrap().sync.clone();
    sending::stop_sync(sync.clone()).await;

    sync.encryption_delay.store(1000, Ordering::Relaxed);
    let mut boucles = sync.loops();
    sync.start().await;
    let entre_deux = *tokio::time::timeout(PATIENCE, boucles.wait_for(|b| b.room_list)).await.unwrap().unwrap();
    assert!(!entre_deux.encryption, "le chiffrement est déjà parti : l'essai ne prouve rien");

    let arret = tokio::time::timeout(Duration::from_secs(20), sending::stop_sync(sync.clone())).await;
    assert!(arret.is_ok(), "toujours pas arrêtée après 20 s");
    vraiment_arretee(&serveur, &sync, Duration::from_millis(500)).await;
}

/// Une app fermée n'envoie plus rien (#1861) : la fermeture attend la tâche en plein
/// travail, que l'ordre d'arrêt n'interrompt pas. Sinon, son dernier « ready » arrive
/// pendant la relance, et l'essai croit ouverte une app qui ne l'est pas encore.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_fermeture_attend_la_fin_des_taches() {
    let serveur = Serveur::new(false).await;
    let bench = ouvrir_session(&serveur).await;
    let finie = Arc::new(AtomicBool::new(false));
    let (commence, attend) = tokio::sync::oneshot::channel();
    let fin = finie.clone();
    let tache = tauri::async_runtime::spawn(async move {
        commence.send(()).unwrap();
        // Sans rendre la main : l'arrêt demandé ne peut rien y faire.
        std::thread::sleep(Duration::from_secs(1));
        fin.store(true, Ordering::Relaxed);
    });
    bench.service.active.lock().await.as_mut().unwrap().tasks.push(tache);
    attend.await.unwrap();
    bench.close_app().await;
    assert!(finie.load(Ordering::Relaxed), "l'app est dite fermée, et l'une de ses tâches tourne encore");
}

/// Déconnecté juste après le départ de la synchronisation, le serveur répondant : il est
/// prévenu, l'écran ne montre pas d'avertissement, et plus rien ne part ensuite avec
/// l'ancien compte. L'ordre d'arrêt perdu (#1609) a son essai plus haut.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deconnexion_juste_apres_le_depart() {
    let serveur = Serveur::new(false).await;
    synchro_qui_repond(&serveur).await;
    deconnexion_acceptee(&serveur).await;
    let mut bench = session_verifiee(&serveur).await;
    relancer(&mut bench).await;
    let sync = bench.service.active.lock().await.as_ref().unwrap().sync.clone();
    sending::stop_sync(sync.clone()).await;
    sync.start().await;
    let etat = deconnecter(&bench).await;
    assert_eq!((&etat["kind"], &etat["notice"]), (&json!("loggedOut"), &Value::Null), "{etat}");
    assert_eq!(recues(&serveur, "/logout").await, 1);
    vraiment_arretee(&serveur, &sync, Duration::from_secs(3)).await;
}

/// Un coffre de secrets, dont seule la clé par défaut compte ici.
async fn coffre(serveur: &Serveur) {
    let reponse = |chemin: &str, statut: u16, corps: Value| {
        Mock::given(method("GET"))
            .and(path_regex(chemin))
            .respond_with(ResponseTemplate::new(statut).set_body_json(corps))
    };
    let cle = json!({ "algorithm": "m.secret_storage.v1.aes-hmac-sha2" });
    let absente = json!({ "errcode": "M_NOT_FOUND", "error": "Account data not found" });
    reponse("/account_data/m.secret_storage.default_key$", 200, json!({ "key": "abc" }))
        .mount(serveur.faux.server())
        .await;
    reponse("/account_data/m.secret_storage.key.abc$", 200, cle).mount(serveur.faux.server()).await;
    reponse("/account_data/", 404, absente).mount(serveur.faux.server()).await;
}
