//! Essais de bout en bout contre un vrai Synapse (#489). Les autres essais du
//! moteur répondent avec un faux serveur, préparé d'avance ; ici, c'est la
//! vraie boucle de synchronisation (`SyncService`, synchronisation simplifiée)
//! contre un vrai serveur, avec deux vrais comptes :
//! - alice, dans le moteur d'Alpaga, avec son faux hôte (`session_tests`) ;
//! - bob, un simple client Matrix, qui écrit à alice.
//!
//! Ce que seul un vrai serveur montre (#845) : le chiffrement de bout en bout
//! (échange des clés, message chiffré dans les deux sens) et les vraies
//! réponses du serveur (`M_NOT_FOUND` pour un état absent). Le faux serveur
//! des autres essais ne chiffre rien.
//!
//! Marqués `#[ignore]` et nommés `reel_*` : ils ne tournent que dans le job
//! `bout-en-bout.yml` (sur les tags, et à la demande), après
//! `outils/synapse-essai.sh demarrer`, qui donne le serveur et les comptes dans
//! ALPAGA_ESSAI_SERVEUR, ALPAGA_ESSAI_UTILISATEUR_A (alice),
//! ALPAGA_ESSAI_UTILISATEUR_B (bob) et ALPAGA_ESSAI_MOT_DE_PASSE.

use std::time::{Duration, Instant};

use matrix_sdk::{
    Client, Room,
    config::SyncSettings,
    ruma::{
        EventId, OwnedEventId,
        api::client::room::{create_room::v3::Request as NewRoom, get_room_event},
        events::{
            fully_read::FullyReadEventContent,
            receipt::{ReceiptThread, ReceiptType},
            room::message::RoomMessageEventContent,
        },
    },
};
use serde_json::Value;

use super::{MatrixService, rooms_tests::channel, session_tests::Bench};
use crate::{model::NewChannel, storage::random_hex};

/// Un vrai serveur peut prendre son temps (synchronisation longue, machine de
/// GitHub chargée) : au-delà, l'essai échoue au lieu de rester bloqué.
const PATIENCE: Duration = Duration::from_secs(90);

/// Le serveur et les comptes donnés par `outils/synapse-essai.sh`.
struct Serveur {
    adresse: String,
    alice: String,
    bob: String,
    mot_de_passe: String,
}

fn serveur() -> Serveur {
    let var = |nom: &str| {
        std::env::var(nom).unwrap_or_else(|_| panic!("{nom} manque : lancer d'abord outils/synapse-essai.sh demarrer"))
    };
    Serveur {
        adresse: var("ALPAGA_ESSAI_SERVEUR"),
        alice: var("ALPAGA_ESSAI_UTILISATEUR_A"),
        bob: var("ALPAGA_ESSAI_UTILISATEUR_B"),
        mot_de_passe: var("ALPAGA_ESSAI_MOT_DE_PASSE"),
    }
}

/// Alice dans le moteur d'Alpaga : une base locale chiffrée neuve, la
/// connexion par mot de passe (l'app passe par le SSO de Tchap, que Synapse
/// n'a pas ici), puis le même démarrage que l'app après la connexion.
async fn alpaga(serveur: &Serveur) -> Bench {
    let bench = Bench::new();
    let service = bench.service.clone();
    let dir = service.stores_root().unwrap().join(random_hex(8).unwrap());
    let passphrase = random_hex(32).unwrap();
    let client = MatrixService::build_client(&serveur.adresse, &dir, &passphrase).await.unwrap();
    client
        .matrix_auth()
        .login_username(&serveur.alice, &serveur.mot_de_passe)
        .initial_device_display_name("Alpaga (essai de bout en bout)")
        .send()
        .await
        .expect("connexion d'alice");
    service.start(client, dir, passphrase).await.expect("démarrage du moteur");
    bench
}

/// Bob : un client Matrix ordinaire, sans base sur le disque.
async fn bob(serveur: &Serveur) -> Client {
    let client = Client::builder().homeserver_url(&serveur.adresse).build().await.unwrap();
    client
        .matrix_auth()
        .login_username(&serveur.bob, &serveur.mot_de_passe)
        .initial_device_display_name("Essai de bout en bout")
        .send()
        .await
        .expect("connexion de bob");
    client
}

/// Attend que la liste des salons du moteur soit comme `pret` le veut.
async fn salons_quand(bench: &Bench, quoi: &str, pret: impl Fn(&Value) -> bool) -> Value {
    let limite = Instant::now() + PATIENCE;
    loop {
        let salons = serde_json::to_value(bench.service.rooms_snapshot()).unwrap();
        if pret(&salons) {
            return salons;
        }
        assert!(Instant::now() < limite, "{quoi} : {salons:#}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Attend, côté serveur, ce que `lire` trouve dans le salon de bob : bob se
/// resynchronise tant qu'il ne le voit pas.
async fn chez_bob<T>(bob: &Client, quoi: &str, mut lire: impl AsyncFnMut() -> Option<T>) -> T {
    let limite = Instant::now() + PATIENCE;
    loop {
        if let Some(trouve) = lire().await {
            return trouve;
        }
        assert!(Instant::now() < limite, "{quoi} : rien sur le serveur");
        bob.sync_once(SyncSettings::default().timeout(Duration::from_secs(2))).await.expect("synchronisation de bob");
    }
}

/// Accusé de lecture d'alice vu par bob : celui de la conversation principale,
/// ou un accusé sans fil, selon ce que le moteur envoie.
async fn accuse(salon: &Room, alice: &matrix_sdk::ruma::UserId) -> Option<OwnedEventId> {
    for fil in [ReceiptThread::Main, ReceiptThread::Unthreaded] {
        if let Ok(Some((event, _))) = salon.load_user_receipt(ReceiptType::Read, &fil, alice).await {
            return Some(event);
        }
    }
    None
}

/// La chaîne entière : bob écrit dans un salon où il a invité alice ; le
/// message arrive par la vraie synchronisation, le salon passe non lu dans la
/// liste et compte dans la pastille ; la lecture est enregistrée sur le
/// serveur (accusé `m.read` vu par bob, `m.fully_read` dans le compte
/// d'alice), et le salon redevient lu.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_message_recu_compte_puis_lu() {
    let serveur = serveur();
    let bench = alpaga(&serveur).await;
    let alice = bench.service.client().await.unwrap();
    let alice_id = alice.user_id().unwrap().to_owned();
    let bob = bob(&serveur).await;

    // Un salon neuf à chaque lancement, sans chiffrement : l'essai porte sur la
    // synchronisation, pas sur l'échange des clés.
    let mut demande = NewRoom::new();
    demande.name = Some(format!("Essai {}", random_hex(4).unwrap()));
    demande.invite = vec![alice_id.clone()];
    let salon = bob.create_room(demande).await.expect("salon créé par bob");
    let id = salon.room_id().to_string();

    salons_quand(&bench, "invitation reçue par alice", |salons| {
        channel(salons, &id).is_some_and(|c| c["invited"] == true)
    })
    .await;
    alice.join_room_by_id(salon.room_id()).await.expect("alice rejoint le salon");
    salons_quand(&bench, "salon rejoint", |salons| channel(salons, &id).is_some_and(|c| c["invited"] == false)).await;

    // Bob écrit : le message arrive, le salon est non lu, avec son nombre.
    let envoi = salon.send(RoomMessageEventContent::text_plain("Bonjour, essai de bout en bout")).await;
    let message = envoi.expect("message de bob").response.event_id;
    salons_quand(&bench, "message reçu, salon non lu", |salons| {
        channel(salons, &id).is_some_and(|c| c["unread"] == true && c["unreadCount"].as_u64() >= Some(1))
    })
    .await;
    assert!(
        bench.badges().last().is_some_and(|pastille| pastille.messages >= 1),
        "la pastille ne compte pas le message : {:?}",
        bench.badges().last().map(|pastille| pastille.messages)
    );

    // Alice ouvre le salon et le lit, comme l'interface le fait.
    bench.service.clone().timeline_open(id.clone(), None).await.expect("salon ouvert");
    bench.service.clone().mark_read(id.clone(), None).await.expect("accusé de lecture");
    salons_quand(&bench, "salon lu", |salons| {
        channel(salons, &id).is_some_and(|c| c["unread"] == false && c["unreadCount"] == 0)
    })
    .await;
    assert!(bench.badges().last().is_some_and(|pastille| pastille.messages == 0), "la pastille garde le message");

    // Sur le serveur : l'accusé d'alice, vu par bob, est sur le message.
    let lu = chez_bob(&bob, "accusé de lecture d'alice", async || {
        accuse(&salon, &alice_id).await.filter(|event| *event == message)
    })
    .await;
    assert_eq!(lu, message);

    // Quitter le salon avance la dernière position lue (`m.fully_read`), dans
    // le compte d'alice : le serveur la renvoie à sa synchronisation.
    bench.service.timeline_close(id.clone(), None).await;
    let salon_alice = alice.get_room(salon.room_id()).expect("salon d'alice");
    let limite = Instant::now() + PATIENCE;
    loop {
        let repere = salon_alice
            .account_data_static::<FullyReadEventContent>()
            .await
            .ok()
            .flatten()
            .and_then(|raw| raw.deserialize().ok())
            .map(|event| event.content.event_id);
        if repere.as_ref() == Some(&message) {
            break;
        }
        assert!(Instant::now() < limite, "m.fully_read pas sur le message : {repere:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Le conteneur de Synapse lancé par `outils/synapse-essai.sh` : `docker stop`
/// puis `docker start` font une vraie coupure, le serveur injoignable, puis
/// son retour avec les mêmes comptes et les mêmes salons.
fn synapse(action: &str) {
    let nom = std::env::var("ALPAGA_ESSAI_CONTENEUR").unwrap_or_else(|_| "alpaga-synapse-essai".to_owned());
    let status = std::process::Command::new("docker").args([action, &nom]).status().expect("docker introuvable");
    assert!(status.success(), "docker {action} {nom}");
}

/// Attend que le serveur réponde de nouveau (`/versions`), comme le moteur.
async fn serveur_de_retour(serveur: &Serveur) {
    let limite = Instant::now() + PATIENCE;
    let versions = format!("{}/_matrix/client/versions", serveur.adresse);
    while !std::process::Command::new("curl")
        .args(["-fsS", "-o", "/dev/null", &versions])
        .status()
        .is_ok_and(|status| status.success())
    {
        assert!(Instant::now() < limite, "Synapse ne revient pas");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Une coupure du réseau, puis son retour (#489, #159) : la synchronisation
/// reprend seule, sans relancer l'app, et le message écrit après la coupure
/// arrive.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_reprise_apres_une_coupure() {
    let serveur = serveur();
    let bench = alpaga(&serveur).await;
    let alice = bench.service.client().await.unwrap();
    let bob = bob(&serveur).await;

    let mut demande = NewRoom::new();
    demande.name = Some(format!("Coupure {}", random_hex(4).unwrap()));
    demande.invite = vec![alice.user_id().unwrap().to_owned()];
    let salon = bob.create_room(demande).await.expect("salon créé par bob");
    let id = salon.room_id().to_string();
    salons_quand(&bench, "invitation reçue par alice", |salons| {
        channel(salons, &id).is_some_and(|c| c["invited"] == true)
    })
    .await;
    alice.join_room_by_id(salon.room_id()).await.expect("alice rejoint le salon");
    salon.send(RoomMessageEventContent::text_plain("Avant la coupure")).await.expect("premier message de bob");
    salons_quand(&bench, "premier message reçu", |salons| {
        channel(salons, &id).is_some_and(|c| c["unreadCount"].as_u64() >= Some(1))
    })
    .await;

    // La coupure : le serveur disparaît le temps que la synchronisation tombe.
    synapse("stop");
    tokio::time::sleep(Duration::from_secs(10)).await;
    synapse("start");
    serveur_de_retour(&serveur).await;

    // Bob écrit après la coupure ; son client a pu perdre ses connexions.
    let limite = Instant::now() + PATIENCE;
    loop {
        match salon.send(RoomMessageEventContent::text_plain("Après la coupure")).await {
            Ok(_) => break,
            Err(e) => {
                assert!(Instant::now() < limite, "bob n'écrit plus : {e}");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
    salons_quand(&bench, "message d'après la coupure reçu, sans relancer l'app", |salons| {
        channel(salons, &id).is_some_and(|c| c["unreadCount"].as_u64() >= Some(2))
    })
    .await;
}

/// Le texte d'un message du salon, tel que le moteur l'a envoyé à l'interface :
/// son identifiant sur le serveur et son genre (`text`, ou `utd` s'il est
/// resté illisible).
async fn message_affiche(bench: &Bench, salon: &str, texte: &str) -> (String, String) {
    let limite = Instant::now() + PATIENCE;
    loop {
        let trouve = bench.emitted("timeline").iter().rev().find_map(|maj| {
            if maj["roomId"] != salon {
                return None;
            }
            let message = maj["items"].as_array()?.iter().find(|m| m["body"] == texte && m["eventId"].is_string())?;
            Some((message["eventId"].as_str()?.to_owned(), message["kind"].as_str()?.to_owned()))
        });
        if let Some(trouve) = trouve {
            return trouve;
        }
        let genres: Vec<Value> = bench
            .emitted("timeline")
            .last()
            .and_then(|maj| maj["items"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .map(|m| m["kind"].clone())
            .collect();
        assert!(Instant::now() < limite, "« {texte} » jamais affiché par le moteur ; messages du salon : {genres:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// L'événement tel que le serveur le garde, sans déchiffrement : son type.
async fn type_sur_le_serveur(client: &Client, salon: &Room, event: &EventId) -> String {
    let demande = get_room_event::v3::Request::new(salon.room_id().to_owned(), event.to_owned());
    let reponse = client.send(demande).await.expect("événement lu sur le serveur");
    let brut: Value = serde_json::from_str(reponse.event.json().get()).expect("événement en JSON");
    brut["type"].as_str().unwrap_or_default().to_owned()
}

/// Le chiffrement de bout en bout, dans les deux sens (#845). Alice crée un
/// canal par le moteur d'Alpaga, chiffré comme tous ceux de Tchap, et y invite
/// bob. Son message part chiffré : le serveur ne garde qu'un `m.room.encrypted`,
/// et bob le lit en clair. Celui de bob arrive chiffré, et le moteur l'affiche
/// en clair. Une régression de l'échange des clés laisse l'un des deux
/// illisible, et l'essai échoue.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_salon_chiffre_messages_dans_les_deux_sens() {
    let serveur = serveur();
    let bench = alpaga(&serveur).await;
    let bob = bob(&serveur).await;
    let bob_id = bob.user_id().unwrap().to_owned();
    // Bob publie les clés de son appareil : sans elles, alice n'aurait personne à qui chiffrer.
    bob.sync_once(SyncSettings::default().timeout(Duration::from_secs(1)))
        .await
        .expect("première synchronisation de bob");

    // Alice crée le canal comme l'interface le fait : chiffré, sur invitation.
    let canal = NewChannel {
        team_id: None,
        name: format!("Chiffré {}", random_hex(4).unwrap()),
        topic: String::new(),
        access: "invite".to_owned(),
        external: false,
    };
    let id = bench.service.create_channel(canal).await.expect("canal créé par le moteur");
    salons_quand(&bench, "canal chiffré dans la liste d'alice", |salons| {
        channel(salons, &id).is_some_and(|c| c["encrypted"] == true)
    })
    .await;
    bench.service.invite(id.clone(), Some(bob_id.to_string()), None).await.expect("bob invité par le moteur");
    let salon_id = matrix_sdk::ruma::RoomId::parse(&id).unwrap();
    chez_bob(&bob, "invitation reçue par bob", async || bob.get_room(&salon_id)).await;
    bob.join_room_by_id(&salon_id).await.expect("bob rejoint le canal");
    let salon = chez_bob(&bob, "canal rejoint par bob, chiffré", async || {
        let salon = bob.get_room(&salon_id)?;
        (salon.state() == matrix_sdk::RoomState::Joined && salon.encryption_state().is_encrypted()).then_some(salon)
    })
    .await;
    salons_quand(&bench, "bob dans le canal", |salons| channel(salons, &id).is_some_and(|c| c["memberCount"] == 2))
        .await;

    // D'alice vers bob, par le moteur.
    const D_ALICE: &str = "Bonjour bob, message chiffré d'alice";
    bench.service.clone().timeline_open(id.clone(), None).await.expect("canal ouvert");
    bench
        .service
        .clone()
        .send_message(id.clone(), None, D_ALICE.to_owned(), None, Vec::new(), None)
        .await
        .expect("message d'alice envoyé par le moteur");
    let (envoye, genre) = message_affiche(&bench, &id, D_ALICE).await;
    assert_eq!(genre, "text");
    let envoye = EventId::parse(&envoye).unwrap();
    // Sur le serveur, rien de lisible.
    assert_eq!(type_sur_le_serveur(&bob, &salon, &envoye).await, "m.room.encrypted", "le message d'alice est en clair");
    // Bob, lui, le déchiffre.
    let lu = chez_bob(&bob, "message d'alice déchiffré par bob", async || {
        let event = salon.event(&envoye, None).await.ok()?;
        let clair: Value = serde_json::from_str(event.raw().json().get()).ok()?;
        (event.encryption_info().is_some() && clair["type"] == "m.room.message")
            .then(|| clair["content"]["body"].as_str().unwrap_or_default().to_owned())
    })
    .await;
    assert_eq!(lu, D_ALICE);

    // De bob vers alice : le moteur l'affiche en clair, pas « message illisible ».
    const DE_BOB: &str = "Bonjour alice, réponse chiffrée de bob";
    let reponse =
        salon.send(RoomMessageEventContent::text_plain(DE_BOB)).await.expect("message de bob").response.event_id;
    assert_eq!(type_sur_le_serveur(&bob, &salon, &reponse).await, "m.room.encrypted", "le message de bob est en clair");
    let (recu, genre) = message_affiche(&bench, &id, DE_BOB).await;
    assert_eq!(recu, reponse.as_str());
    assert_eq!(genre, "text", "le message de bob est resté illisible");
}

/// La règle d'accès Tchap d'un salon, contre un vrai serveur (#845, #735) :
/// posée à la création par le moteur, elle se lit et s'affiche ; absente d'un
/// salon créé par un autre client, le serveur répond `M_NOT_FOUND`, et le
/// moteur garde cette absence au lieu de la redemander.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_regle_d_acces_posee_puis_absente() {
    let serveur = serveur();
    let bench = alpaga(&serveur).await;
    let alice = bench.service.client().await.unwrap();
    let bob = bob(&serveur).await;

    // Posée : un canal ouvert aux externes, créé par le moteur.
    let canal = NewChannel {
        team_id: None,
        name: format!("Externes {}", random_hex(4).unwrap()),
        topic: String::new(),
        access: "invite".to_owned(),
        external: true,
    };
    let ouvert = bench.service.create_channel(canal).await.expect("canal créé par le moteur");
    // La règle se lit sur le serveur, puis l'interface en est prévenue (`room-meta`) : la
    // liste des salons, elle, ne la porte qu'à son prochain calcul.
    bench
        .until_emitted(|| {
            let metas = bench.emitted("room-meta");
            if metas.iter().any(|meta| meta["roomId"] == ouvert.as_str() && meta["external"] == true) {
                Ok(())
            } else {
                Err(format!("règle du canal ouvert aux externes jamais lue : {metas:?}"))
            }
        })
        .await;

    // Absente : un salon créé par bob, qui n'écrit pas de règle d'accès.
    let mut demande = NewRoom::new();
    demande.name = Some(format!("Sans règle {}", random_hex(4).unwrap()));
    demande.invite = vec![alice.user_id().unwrap().to_owned()];
    let salon = bob.create_room(demande).await.expect("salon créé par bob");
    let id = salon.room_id().to_string();
    salons_quand(&bench, "invitation reçue par alice", |salons| {
        channel(salons, &id).is_some_and(|c| c["invited"] == true)
    })
    .await;
    alice.join_room_by_id(salon.room_id()).await.expect("alice rejoint le salon");
    salons_quand(&bench, "salon rejoint", |salons| channel(salons, &id).is_some_and(|c| c["invited"] == false)).await;
    // Le serveur a répondu « introuvable » : l'absence est gardée, la règle posée aussi.
    let limite = Instant::now() + PATIENCE;
    loop {
        let gardees = bench.service.kept_access_rules().await;
        if gardees.get(&id) == Some(&None) && gardees.get(&ouvert) == Some(&Some(true)) {
            break;
        }
        assert!(Instant::now() < limite, "règles gardées : {gardees:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}
