//! Essais de bout en bout contre un vrai Synapse (#489). Les autres essais du
//! moteur répondent avec un faux serveur, préparé d'avance ; ici, c'est la
//! vraie boucle de synchronisation (`SyncService`, synchronisation simplifiée)
//! contre un vrai serveur, avec deux vrais comptes :
//! - alice, dans le moteur d'Alpaga, avec son faux hôte (`session_tests`) ;
//! - bob, un simple client Matrix, qui écrit à alice ;
//! - carole et david, pour la clé de récupération et la vérification entre
//!   sessions : ces essais donnent des clés de signature à leur compte, ce
//!   qui changerait le démarrage du moteur pour les essais d'alice ;
//! - émile, pour le profil qu'une version laisse à la suivante (#910), et pour
//!   la bannière d'un message laissé non lu (#575) ;
//! - des comptes neufs, créés par l'essai lui-même (`nouveau_compte`), pour un
//!   salon chiffré hors de Tchap (#1704).
//!
//! Ce que seul un vrai serveur montre (#845) : le chiffrement de bout en bout
//! (échange des clés, message chiffré dans les deux sens) et les vraies
//! réponses du serveur (`M_NOT_FOUND` pour un état absent). Le faux serveur
//! des autres essais ne chiffre rien.
//!
//! Marqués `#[ignore]` et nommés `reel_*` : ils ne tournent que dans le job
//! `bout-en-bout.yml` (sur les tags, et à la demande), après
//! `outils/synapse-essai.sh demarrer`, qui donne le serveur et les comptes dans
//! ALPAGA_ESSAI_SERVEUR, ALPAGA_ESSAI_UTILISATEUR_A à _E (alice, bob, carole,
//! david, émile) et ALPAGA_ESSAI_MOT_DE_PASSE.
//!
//! Les deux essais `profil_precedent_*` (#910) ne tournent pas avec les
//! autres : le même job les lance l'un après l'autre, le premier dans le code
//! de la version précédente, le second dans celui de la version candidate.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use matrix_sdk::{
    Client, Room, RoomState,
    config::SyncSettings,
    encryption::{
        identities::Device,
        verification::{Verification, VerificationRequest, VerificationRequestState},
    },
    ruma::{
        EventId, OwnedEventId, OwnedTransactionId, RoomId, RoomVersionId,
        api::client::{
            directory::get_public_rooms_filtered::v3::Request as Annuaire,
            membership::{joined_rooms, leave_room},
            room::{
                create_room::v3::{Request as NewRoom, RoomPreset},
                get_room_event,
                upgrade_room::v3::Request as Remplacer,
            },
            uiaa,
        },
        events::{
            InitialStateEvent,
            fully_read::FullyReadEventContent,
            key::verification::request::ToDeviceKeyVerificationRequestEvent,
            receipt::{ReceiptThread, ReceiptType},
            room::{encryption::RoomEncryptionEventContent, message::RoomMessageEventContent},
        },
        serde::Raw,
    },
};
use serde_json::{Value, json};

use super::{AccessRule, MatrixService, drafts::Draft, rooms_tests::channel, session_tests::Bench};
use crate::{
    model::{CreatedChannel, NewChannel},
    storage::{StoredSession, random_hex},
};

/// Un vrai serveur peut prendre son temps (synchronisation longue, machine de
/// GitHub chargée) : au-delà, l'essai échoue au lieu de rester bloqué.
const PATIENCE: Duration = Duration::from_secs(90);

/// Le serveur et les comptes donnés par `outils/synapse-essai.sh`.
struct Serveur {
    adresse: String,
    alice: String,
    bob: String,
    carole: String,
    david: String,
    emile: String,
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
        carole: var("ALPAGA_ESSAI_UTILISATEUR_C"),
        david: var("ALPAGA_ESSAI_UTILISATEUR_D"),
        emile: var("ALPAGA_ESSAI_UTILISATEUR_E"),
        mot_de_passe: var("ALPAGA_ESSAI_MOT_DE_PASSE"),
    }
}

/// Alice dans le moteur d'Alpaga.
async fn alpaga(serveur: &Serveur) -> Bench {
    alpaga_de(serveur, &serveur.alice).await
}

/// Un compte dans le moteur d'Alpaga : une base locale chiffrée neuve, la
/// connexion par mot de passe (l'app passe par le SSO de Tchap, que Synapse
/// n'a pas ici), puis le même démarrage que l'app après la connexion.
async fn alpaga_de(serveur: &Serveur, compte: &str) -> Bench {
    connecter(Bench::new(), serveur, compte).await
}

async fn connecter(bench: Bench, serveur: &Serveur, compte: &str) -> Bench {
    let service = bench.service.clone();
    let dir = service.stores_root().unwrap().join(random_hex(8).unwrap());
    let passphrase = random_hex(32).unwrap();
    let client = MatrixService::build_client(&serveur.adresse, &dir, &passphrase).await.unwrap();
    client
        .matrix_auth()
        .login_username(compte, &serveur.mot_de_passe)
        .initial_device_display_name("Alpaga (essai de bout en bout)")
        .send()
        .await
        .expect("connexion au moteur");
    service.start(client, dir, passphrase).await.expect("démarrage du moteur");
    bench
}

/// Bob : un client Matrix ordinaire, sans base sur le disque.
async fn bob(serveur: &Serveur) -> Client {
    autre_client(serveur, &serveur.bob, "Essai de bout en bout").await
}

/// Un appareil d'un compte, ailleurs que dans Alpaga : un client Matrix
/// ordinaire, sans base sur le disque, que personne n'a vérifié.
async fn autre_client(serveur: &Serveur, compte: &str, appareil: &str) -> Client {
    let client = Client::builder().homeserver_url(&serveur.adresse).build().await.unwrap();
    client
        .matrix_auth()
        .login_username(compte, &serveur.mot_de_passe)
        .initial_device_display_name(appareil)
        .send()
        .await
        .expect("connexion d'un autre client");
    client
}

/// Un compte neuf sur le Synapse de l'essai, avec le mot de passe des autres :
/// ce qu'un essai donne à son compte (identité, sauvegarde des clés) ne change
/// rien pour les autres essais.
fn nouveau_compte(serveur: &Serveur, prenom: &str) -> String {
    let nom = std::env::var("ALPAGA_ESSAI_CONTENEUR").unwrap_or_else(|_| "alpaga-synapse-essai".to_owned());
    let compte = format!("{prenom}-{}", random_hex(4).unwrap());
    let status = std::process::Command::new("docker")
        .args(["exec", &nom, "register_new_matrix_user", "-c", "/data/homeserver.yaml", "--no-admin"])
        .args(["-u", &compte, "-p", &serveur.mot_de_passe, "http://localhost:8008"])
        .status()
        .expect("docker");
    assert!(status.success(), "compte {compte} pas créé");
    compte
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

/// Une équipe (espace) créée par bob, où il invite alice.
async fn equipe_de_bob(bob: &Client, alice: &matrix_sdk::ruma::UserId) -> Room {
    let mut demande = NewRoom::new();
    demande.name = Some(format!("Équipe {}", random_hex(4).unwrap()));
    demande.invite = vec![alice.to_owned()];
    demande.creation_content = Some(Raw::new(&json!({ "type": "m.space" })).unwrap().cast_unchecked());
    bob.create_room(demande).await.expect("équipe créée par bob")
}

/// Une invitation à une équipe (#1080) arrive par la vraie synchronisation,
/// avec le nom de l'équipe et de la personne qui invite. Acceptée, l'équipe
/// apparaît avec ses canaux à rejoindre ; refusée, l'invitation disparaît.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_invitation_a_une_equipe_acceptee_puis_refusee() {
    let serveur = serveur();
    let bench = alpaga(&serveur).await;
    let alice = bench.service.client().await.unwrap().user_id().unwrap().to_owned();
    let bob = bob(&serveur).await;
    let invitation = |salons: &Value, id: &str| -> Option<Value> {
        salons["teamInvites"].as_array()?.iter().find(|invite| invite["id"] == id).cloned()
    };
    let equipe = |salons: &Value, id: &str| {
        salons["teams"].as_array().is_some_and(|equipes| equipes.iter().any(|equipe| equipe["id"] == id))
    };

    // Une équipe avec un canal ouvert à ses membres : le serveur ne montre pas
    // un canal privé à qui n'y est pas invité.
    let acceptee = equipe_de_bob(&bob, &alice).await;
    let id = acceptee.room_id().to_string();
    let mut demande = NewRoom::new();
    demande.name = Some("Canal de l'équipe".to_owned());
    let ouvert = json!({
        "type": "m.room.join_rules",
        "state_key": "",
        "content": { "join_rule": "restricted", "allow": [{ "type": "m.room_membership", "room_id": id }] },
    });
    demande.initial_state = vec![Raw::new(&ouvert).unwrap().cast_unchecked()];
    let canal = bob.create_room(demande).await.expect("canal créé par bob");
    acceptee
        .send_state_event_raw("m.space.child", canal.room_id().as_str(), json!({ "via": ["localhost"] }))
        .await
        .expect("canal rangé dans l'équipe");
    let salons = salons_quand(&bench, "invitation à l'équipe", |salons| invitation(salons, &id).is_some()).await;
    let recue = invitation(&salons, &id).unwrap();
    assert!(recue["name"].as_str().is_some_and(|nom| nom.starts_with("Équipe ")), "{recue}");
    assert!(recue["inviter"].as_str().is_some_and(|nom| !nom.is_empty()), "{recue}");
    assert!(channel(&salons, &id).is_none(), "l'équipe est aussi dans les canaux");

    bench.service.join(id.clone(), vec![]).await.expect("invitation acceptée");
    salons_quand(&bench, "équipe rejointe", |salons| equipe(salons, &id) && invitation(salons, &id).is_none()).await;
    let canaux = bench.service.browse(id).await.expect("canaux de l'équipe");
    assert!(canaux.iter().any(|c| c.id == canal.room_id().as_str()), "canal de l'équipe absent de « Parcourir »");

    let refusee = equipe_de_bob(&bob, &alice).await.room_id().to_string();
    salons_quand(&bench, "seconde invitation", |salons| invitation(salons, &refusee).is_some()).await;
    bench.service.leave(refusee.clone()).await.expect("invitation refusée");
    let salons = salons_quand(&bench, "invitation retirée", |salons| invitation(salons, &refusee).is_none()).await;
    assert!(!equipe(&salons, &refusee));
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

/// Le serveur oublie où en était chaque synchronisation simplifiée, comme il le
/// fait après une longue absence : l'app relancée repart d'une synchronisation
/// neuve (`M_UNKNOWN_POS`).
fn positions_oubliees() {
    let nom = std::env::var("ALPAGA_ESSAI_CONTENEUR").unwrap_or_else(|_| "alpaga-synapse-essai".to_owned());
    let code = "import sqlite3; base = sqlite3.connect('/data/homeserver.db', timeout=30); \
                base.execute('PRAGMA foreign_keys = ON'); \
                n = base.execute('DELETE FROM sliding_sync_connections').rowcount; base.commit(); \
                assert n > 0, 'aucune position gardée'";
    let status =
        std::process::Command::new("docker").args(["exec", &nom, "python3", "-c", code]).status().expect("docker");
    assert!(status.success(), "positions de synchronisation de {nom}");
}

/// Un serveur Matrix ordinaire, hors Tchap (#1179) : la connexion de l'app par
/// identifiant et mot de passe, lire et écrire dans un salon non chiffré, puis
/// la relance de l'app, qui retrouve sa session. Un mauvais mot de passe d'abord.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_autre_serveur_par_mot_de_passe() {
    const DE_BOB: &str = "Bonjour depuis un serveur ordinaire";
    const D_ALICE: &str = "Bien reçu, hors Tchap";
    let serveur = serveur();
    let mut bench = Bench::new();
    let connexion = |bench: &Bench, mot_de_passe: &str| {
        let (adresse, compte) = (serveur.adresse.clone(), serveur.alice.clone());
        bench.service.clone().login_password(adresse, compte, mot_de_passe.to_owned())
    };
    let refus = connexion(&bench, "mauvais").await.unwrap_err().to_string();
    assert_eq!(refus, "Identifiant ou mot de passe refusé par le serveur.");
    connexion(&bench, &serveur.mot_de_passe).await.expect("connexion d'alice");
    let alice = bench.service.client().await.unwrap();
    let bob = bob(&serveur).await;

    let mut demande = NewRoom::new();
    demande.name = Some(format!("Ordinaire {}", random_hex(4).unwrap()));
    demande.invite = vec![alice.user_id().unwrap().to_owned()];
    let salon = bob.create_room(demande).await.expect("salon créé par bob");
    let id = salon.room_id().to_string();
    salons_quand(&bench, "invitation reçue", |salons| channel(salons, &id).is_some_and(|c| c["invited"] == true)).await;
    alice.join_room_by_id(salon.room_id()).await.expect("alice rejoint le salon");
    salon.send(RoomMessageEventContent::text_plain(DE_BOB)).await.expect("message de bob");
    salons_quand(&bench, "message compté", |salons| {
        channel(salons, &id).is_some_and(|c| c["unreadCount"].as_u64() >= Some(1))
    })
    .await;
    bench.service.clone().timeline_open(id.clone(), None).await.expect("salon ouvert");
    message_affiche(&bench, &id, DE_BOB).await;
    bench
        .service
        .clone()
        .send_message(id.clone(), None, D_ALICE.to_owned(), None, Vec::new(), None)
        .await
        .expect("message d'alice");
    message_affiche(&bench, &id, D_ALICE).await;
    let membres = bench.service.members(id.clone()).await.expect("membres");
    assert!(membres.can_invite && !membres.can_open_to_externals);

    drop(alice);
    bench.close_app().await;
    bench.reopen_app();
    bench.service.clone().restore().await;
    salons_quand(&bench, "salon retrouvé à la relance", |salons| channel(salons, &id).is_some()).await;
    bench.service.clone().logout().await.expect("déconnexion");
}

/// La connexion par « Autre serveur » à un compte qui a déjà, comme ceux
/// d'Element, une identité, une clé de récupération et une sauvegarde des clés.
/// Au retour, le moteur demande à vérifier la session.
async fn autre_serveur_a_verifier(serveur: &Serveur, compte: &str, ancien: &Client) -> Bench {
    let bench = Bench::new();
    bench
        .service
        .clone()
        .login_password(serveur.adresse.clone(), compte.to_owned(), serveur.mot_de_passe.clone())
        .await
        .expect("connexion par « Autre serveur »");
    session_quand(&bench, ancien, "le moteur demande à vérifier la session", |etat| etat["kind"] == "needsRecovery")
        .await;
    bench
}

/// Le parcours de tous les jours dans un salon chiffré hors de Tchap (#1704) :
/// la connexion par « Autre serveur », la clé de récupération créée par un autre
/// client, l'historique relu, puis des messages dans les deux sens. Jo a deux
/// appareils, dont un que personne n'a vérifié : il lit ce qu'Alpaga écrit, et
/// Alpaga lit ce qu'il écrit. Après une relance, rien n'est à refaire.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_autre_serveur_salon_chiffre_avec_la_cle_de_recuperation() {
    const AVANT: &str = "Message d'avant Alpaga";
    let serveur = serveur();
    let compte = nouveau_compte(&serveur, "camille");
    let ancien = ancien_appareil(&serveur, &compte).await;
    let cle = ancien.encryption().recovery().enable().await.expect("récupération activée par l'autre client");
    let jo = nouveau_compte(&serveur, "jo");
    let jo_verifie = ancien_appareil(&serveur, &jo).await;
    let (salon, _) = salon_avec_historique(&jo_verifie, &ancien, AVANT).await;
    let (salon_id, id) = (salon.room_id().to_owned(), salon.room_id().to_string());
    // Un second appareil de jo, que son identité n'a pas signé.
    let jo_non_verifie = autre_client(&serveur, &jo, "Appareil non vérifié (essai)").await;
    chez_bob(&jo_non_verifie, "salon vu par l'appareil non vérifié", async || jo_non_verifie.get_room(&salon_id)).await;
    let appareil = jo_non_verifie.device_id().unwrap().to_owned();
    let vu = chez_bob(&jo_verifie, "appareil non vérifié, vu par l'autre", async || {
        jo_verifie.encryption().get_device(jo_verifie.user_id().unwrap(), &appareil).await.unwrap()
    })
    .await;
    assert!(!vu.is_cross_signed_by_owner(), "le second appareil de jo est signé : l'essai ne prouve plus rien");

    // La connexion, puis la clé de récupération.
    let mut bench = autre_serveur_a_verifier(&serveur, &compte, &ancien).await;
    bench.service.recover(cle).await.expect("clé de récupération acceptée");
    let etat = session(&bench);
    assert_eq!((&etat["kind"], &etat["verified"]), (&json!("ready"), &json!(true)), "{etat}");
    assert_eq!(etat["otherServer"], true, "{etat}");
    // Pour les autres appareils aussi, la session est vérifiée.
    let alpaga = bench.service.client().await.unwrap().device_id().unwrap().to_owned();
    chez_bob(&ancien, "session d'Alpaga signée, vue par l'ancien appareil", async || {
        let appareil = ancien.encryption().get_device(ancien.user_id().unwrap(), &alpaga).await.unwrap()?;
        appareil.is_cross_signed_by_owner().then_some(())
    })
    .await;

    // L'historique d'avant cette session.
    bench.service.clone().timeline_open(id.clone(), None).await.expect("salon ouvert");
    assert_eq!(message_affiche(&bench, &id, AVANT).await.1, "text", "l'historique est resté illisible");

    // Ce qu'Alpaga écrit part chiffré, et chaque appareil le lit.
    let ecrire = async |bench: &Bench, texte: &str| {
        let envoi = bench.service.clone().send_message(id.clone(), None, texte.to_owned(), None, Vec::new(), None);
        envoi.await.expect("message envoyé par le moteur");
        let message = EventId::parse(message_affiche(bench, &id, texte).await.0).unwrap();
        assert_eq!(
            type_sur_le_serveur(&jo_verifie, &salon, &message).await,
            "m.room.encrypted",
            "« {texte} » en clair"
        );
        for (client, qui) in [
            (&jo_verifie, "l'appareil vérifié de jo"),
            (&jo_non_verifie, "l'appareil non vérifié de jo"),
            (&ancien, "l'ancien appareil"),
        ] {
            assert_eq!(dechiffre_par(client, qui, &salon_id, &message).await, texte, "{qui}");
        }
    };
    ecrire(&bench, "Bonjour, depuis Alpaga").await;

    // Ce que chacun écrit, Alpaga le lit : l'appareil non vérifié compris.
    let envoyer = async |client: &Client, texte: &str| {
        let salon = client.get_room(&salon_id).expect("salon de l'autre client");
        salon.send(RoomMessageEventContent::text_plain(texte)).await.expect("message d'un autre client");
    };
    // Lui seul est signalé (#1730).
    for (client, texte, signe) in [
        (&jo_verifie, "Réponse d'un appareil vérifié", None),
        (&jo_non_verifie, "Réponse d'un appareil non vérifié", Some("unsignedDevice")),
        (&ancien, "Écrit de mon autre appareil", None),
    ] {
        envoyer(client, texte).await;
        assert_eq!(message_affiche(&bench, &id, texte).await.1, "text", "« {texte} » est resté illisible");
        appareil_signale(&bench, &id, texte, signe).await;
    }

    // Le lendemain : l'app relancée ne redemande rien, et lit ce qui est arrivé entre-temps.
    const FERMEE: &str = "Écrit pendant qu'Alpaga était fermée";
    bench.close_app().await;
    envoyer(&jo_non_verifie, FERMEE).await;
    bench.reopen_app();
    bench.service.clone().restore().await;
    let etat = session_quand(&bench, &ancien, "session vérifiée retrouvée à la relance", |etat| {
        etat["kind"] == "ready" && etat["verified"] == true && etat["keysMissing"] == false
    })
    .await;
    assert_eq!(etat["otherServer"], true, "{etat}");
    bench.service.clone().timeline_open(id.clone(), None).await.expect("salon rouvert");
    assert_eq!(message_affiche(&bench, &id, FERMEE).await.1, "text", "« {FERMEE} » est resté illisible");
    appareil_signale(&bench, &id, FERMEE, Some("unsignedDevice")).await;
    // Jo vérifie enfin cet appareil : le signe part, sans rouvrir le salon.
    vu.verify().await.expect("appareil signé par son propriétaire");
    appareil_signale(&bench, &id, FERMEE, None).await;
    ecrire(&bench, "Bonjour, après la relance").await;
    bench.service.clone().logout().await.expect("déconnexion");
}

/// Le même compte sans taper sa clé (#1704) : la session d'Alpaga est vérifiée
/// par emojis avec l'autre client, qui lui envoie de quoi ouvrir la sauvegarde
/// des clés. L'historique se lit alors sans clé de récupération.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_autre_serveur_salon_chiffre_verifie_par_emojis() {
    const AVANT: &str = "Message d'avant la vérification";
    let serveur = serveur();
    let compte = nouveau_compte(&serveur, "camille");
    let ancien = ancien_appareil(&serveur, &compte).await;
    ancien.encryption().recovery().enable().await.expect("récupération activée par l'autre client");
    let bob = bob(&serveur).await;
    let (salon, _) = salon_avec_historique(&bob, &ancien, AVANT).await;
    let id = salon.room_id().to_string();

    let bench = autre_serveur_a_verifier(&serveur, &compte, &ancien).await;
    verifier_par_emojis(&bench, &ancien).await;
    bench.service.clone().timeline_open(id.clone(), None).await.expect("salon ouvert");
    // L'autre client répond aux demandes de clés en se synchronisant.
    let (_, genre) = chez_bob(&ancien, "historique lu par Alpaga", async || deja_affiche(&bench, &id, AVANT)).await;
    assert_eq!(genre, "text", "l'historique est resté illisible");
    session_quand(&bench, &ancien, "sauvegarde des clés ouverte", |etat| etat["keysMissing"] == false).await;
    bench.service.clone().logout().await.expect("déconnexion");
}

/// Un canal quitté depuis un autre appareil sort de la liste (#1095) : app
/// ouverte, app fermée au moment du départ, et app fermée assez longtemps pour
/// que le serveur ait oublié où elle en était. Dans ce dernier cas, il ne
/// reparle plus du canal quitté : la base locale le croyait toujours rejoint,
/// et il restait dans la liste jusqu'à ce qu'on l'ouvre.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
#[allow(clippy::disallowed_methods)] // Le départ vient ici d'un autre client, pas d'Alpaga.
async fn reel_canal_quitte_depuis_un_autre_appareil() {
    async fn canal(telephone: &Client, nom: &str) -> (String, Room) {
        let mut demande = NewRoom::new();
        demande.name = Some(format!("{nom} {}", random_hex(4).unwrap()));
        let salon = telephone.create_room(demande).await.expect("canal créé au téléphone");
        (salon.room_id().to_string(), salon)
    }
    /// Relance l'app, puis attend qu'un canal créé entre-temps arrive : la
    /// synchronisation a eu lieu. Le canal quitté doit alors disparaître.
    async fn relance(bench: &mut Bench, telephone: &Client, quitte: &str) -> bool {
        let (temoin, _) = canal(telephone, "Témoin").await;
        bench.reopen_app();
        bench.service.clone().restore().await;
        salons_quand(bench, "canal témoin après la relance", |salons| channel(salons, &temoin).is_some()).await;
        parti(bench, quitte).await
    }
    async fn parti(bench: &Bench, id: &str) -> bool {
        let limite = Instant::now() + Duration::from_secs(20);
        while Instant::now() < limite {
            if channel(&serde_json::to_value(bench.service.rooms_snapshot()).unwrap(), id).is_none() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        false
    }

    let serveur = serveur();
    let mut bench = Bench::new();
    let store_id = random_hex(8).unwrap();
    let dir = bench.service.stores_root().unwrap().join(&store_id);
    let passphrase = random_hex(32).unwrap();
    let client = MatrixService::build_client(&serveur.adresse, &dir, &passphrase).await.unwrap();
    client.matrix_auth().login_username(&serveur.alice, &serveur.mot_de_passe).send().await.expect("connexion");
    bench.set_stored(StoredSession {
        homeserver: serveur.adresse.clone(),
        session: client.matrix_auth().session().expect("session après la connexion"),
        passphrase: passphrase.clone(),
        store_id,
        other_server: false,
    });
    bench.service.clone().start(client, dir, passphrase).await.expect("démarrage du moteur");
    let telephone = Client::builder().homeserver_url(&serveur.adresse).build().await.unwrap();
    telephone
        .matrix_auth()
        .login_username(&serveur.alice, &serveur.mot_de_passe)
        .send()
        .await
        .expect("connexion du téléphone");

    let (ouverte, salon_ouverte) = canal(&telephone, "App ouverte").await;
    let (fermee, salon_fermee) = canal(&telephone, "App fermée").await;
    let (oubliee, salon_oubliee) = canal(&telephone, "Position oubliée").await;
    salons_quand(&bench, "les trois canaux dans la liste", |salons| {
        [&ouverte, &fermee, &oubliee].iter().all(|id| channel(salons, id).is_some())
    })
    .await;

    salon_ouverte.leave().await.expect("canal quitté, app ouverte");
    let app_ouverte = parti(&bench, &ouverte).await;

    bench.close_app().await;
    salon_fermee.leave().await.expect("canal quitté, app fermée");
    let app_fermee = relance(&mut bench, &telephone, &fermee).await;

    bench.close_app().await;
    salon_oubliee.leave().await.expect("canal quitté, app fermée longtemps");
    positions_oubliees();
    let position_oubliee = relance(&mut bench, &telephone, &oubliee).await;

    let mut au_clic = None;
    if !position_oubliee {
        // Ce que la recette a vu : l'ouvrir le fait disparaître.
        let ouverture = bench.service.clone().timeline_open(oubliee.clone(), None).await;
        au_clic = Some((ouverture.is_ok(), parti(&bench, &oubliee).await));
    }
    assert!(
        app_ouverte && app_fermee && position_oubliee,
        "sorti de la liste : app ouverte {app_ouverte}, app fermée {app_fermee}, position oubliée \
         {position_oubliee} ; au clic (ouvert, parti) {au_clic:?}"
    );
}

/// Des invitations qui n'existent plus sortent de la liste à la relance, même
/// quand le serveur a oublié où en était l'app (#1169) : refusée, ou reprise par
/// la personne qui invitait. Celle qui attend toujours reste. Pas d'essai pour
/// une invitation refusée puis oubliée ailleurs : Synapse n'en dit plus rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_invitation_refusee_app_fermee() {
    async fn inviter(bob: &Client, alice: &matrix_sdk::ruma::UserId, nom: &str) -> Room {
        let mut demande = NewRoom::new();
        demande.name = Some(format!("{nom} {}", random_hex(4).unwrap()));
        demande.invite = vec![alice.to_owned()];
        bob.create_room(demande).await.expect("canal créé par bob")
    }

    let serveur = serveur();
    let mut bench = Bench::new();
    let store_id = random_hex(8).unwrap();
    let dir = bench.service.stores_root().unwrap().join(&store_id);
    let passphrase = random_hex(32).unwrap();
    let client = MatrixService::build_client(&serveur.adresse, &dir, &passphrase).await.unwrap();
    client.matrix_auth().login_username(&serveur.alice, &serveur.mot_de_passe).send().await.expect("connexion");
    bench.set_stored(StoredSession {
        homeserver: serveur.adresse.clone(),
        session: client.matrix_auth().session().expect("session après la connexion"),
        passphrase: passphrase.clone(),
        store_id,
        other_server: false,
    });
    let alice = client.user_id().unwrap().to_owned();
    bench.service.clone().start(client, dir, passphrase).await.expect("démarrage du moteur");
    let telephone = Client::builder().homeserver_url(&serveur.adresse).build().await.unwrap();
    telephone
        .matrix_auth()
        .login_username(&serveur.alice, &serveur.mot_de_passe)
        .send()
        .await
        .expect("connexion du téléphone");
    let bob = bob(&serveur).await;

    let refusee = inviter(&bob, &alice, "Refusée").await;
    let reprise = inviter(&bob, &alice, "Reprise").await;
    let attendue = inviter(&bob, &alice, "En attente").await;
    let ids = [&refusee, &reprise, &attendue].map(|salon| salon.room_id().to_string());
    salons_quand(&bench, "les trois invitations", |salons| ids.iter().all(|id| channel(salons, id).is_some())).await;

    bench.close_app().await;
    telephone.send(leave_room::v3::Request::new(refusee.room_id().to_owned())).await.expect("invitation refusée");
    reprise.kick_user(&alice, None).await.expect("invitation reprise");
    positions_oubliees();
    bench.reopen_app();
    bench.service.clone().restore().await;

    // Au-delà des trois demandes de l'app, ce qui reste ne partira plus.
    let limite = Instant::now() + Duration::from_secs(45);
    let restees = loop {
        let salons = serde_json::to_value(bench.service.rooms_snapshot()).unwrap();
        let restees = [0, 1, 2].map(|n| channel(&salons, &ids[n]).is_some());
        if restees == [false, false, true] || Instant::now() > limite {
            break restees;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert_eq!(restees, [false, false, true], "restées : refusée, reprise, en attente");
}

/// Où est un canal dans la liste du moteur : « listé », « listé, vers X », « remplacé
/// par X » ou « absent ».
fn place(bench: &Bench, id: &str) -> String {
    let liste = serde_json::to_value(bench.service.rooms_snapshot()).unwrap();
    let vers = |canal: &Value| canal["replacedBy"].as_str().map(str::to_owned);
    if let Some(canal) = channel(&liste, id) {
        return vers(canal).map_or("listé".to_owned(), |vers| format!("listé, vers {vers}"));
    }
    match liste["replaced"].as_array().unwrap().iter().find(|canal| canal["id"] == id) {
        Some(canal) => format!("remplacé par {}", vers(canal).unwrap()),
        None => "absent".to_owned(),
    }
}

/// Un canal remplacé par une nouvelle version (#1139), par la vraie demande
/// `/upgrade` : la nouvelle version rejointe, pas rejointe, puis quittée, app
/// ouverte et app relancée. Deux salons qui se disent liés à tort à un
/// canal, l'un remplacé par lui, l'autre qui le remplace, ne masquent rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_canal_remplace_par_une_nouvelle_version() {
    async fn canal(client: &Client, nom: &str, remplace: Option<&str>) -> Room {
        let mut demande = NewRoom::new();
        demande.name = Some(format!("{nom} {}", random_hex(4).unwrap()));
        demande.preset = Some(RoomPreset::PublicChat);
        if let Some(ancien) = remplace {
            let creation = json!({ "predecessor": { "room_id": ancien, "event_id": "$invente" } });
            demande.creation_content = Some(Raw::new(&creation).unwrap().cast_unchecked());
        }
        client.create_room(demande).await.expect("canal créé")
    }
    async fn remplacer(client: &Client, salon: &Room) -> String {
        let demande = Remplacer::new(salon.room_id().to_owned(), RoomVersionId::V11);
        client.send(demande).await.expect("salon remplacé").replacement_room.to_string()
    }
    /// Attend que chaque canal soit à sa place, puis qu'un canal créé après arrive :
    /// la synchronisation est passée, et rien n'a bougé.
    async fn en_place(bench: &Bench, telephone: &Client, moment: &str, attendu: &[(&str, &str, String)]) {
        let limite = Instant::now() + PATIENCE;
        let ecarts = || {
            let faux = |(nom, id, voulu): &&(&str, &str, String)| {
                let vu = place(bench, id);
                (vu != *voulu).then(|| format!("{nom} : {vu}, au lieu de {voulu}"))
            };
            attendu.iter().filter_map(|cas| faux(&cas)).collect::<Vec<_>>()
        };
        while !ecarts().is_empty() {
            assert!(Instant::now() < limite, "{moment} : {:?}", ecarts());
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let temoin = canal(telephone, "Témoin", None).await.room_id().to_string();
        salons_quand(bench, "canal témoin", |liste| channel(liste, &temoin).is_some()).await;
        assert!(ecarts().is_empty(), "{moment}, après le témoin : {:?}", ecarts());
        println!("REMPLACE | {moment} : en place");
    }

    let serveur = serveur();
    let mut bench = Bench::new();
    let store_id = random_hex(8).unwrap();
    let dir = bench.service.stores_root().unwrap().join(&store_id);
    let passphrase = random_hex(32).unwrap();
    let client = MatrixService::build_client(&serveur.adresse, &dir, &passphrase).await.unwrap();
    client.matrix_auth().login_username(&serveur.alice, &serveur.mot_de_passe).send().await.expect("connexion");
    bench.set_stored(StoredSession {
        homeserver: serveur.adresse.clone(),
        session: client.matrix_auth().session().expect("session après la connexion"),
        passphrase: passphrase.clone(),
        store_id,
        other_server: false,
    });
    bench.service.clone().start(client, dir, passphrase).await.expect("démarrage du moteur");
    let telephone = Client::builder().homeserver_url(&serveur.adresse).build().await.unwrap();
    telephone.matrix_auth().login_username(&serveur.alice, &serveur.mot_de_passe).send().await.expect("téléphone");
    let bob = bob(&serveur).await;

    // Remplacé par alice, elle entre d'office dans la nouvelle version ; par bob, non.
    let par_alice = canal(&telephone, "Par alice", None).await;
    let par_bob = canal(&bob, "Par bob", None).await;
    let ferme_alice = canal(&telephone, "App fermée, par alice", None).await;
    let ferme_bob = canal(&bob, "App fermée, par bob", None).await;
    let vivant = canal(&bob, "Vivant", None).await;
    let se_dit_remplace = canal(&bob, "Se dit remplacé", None).await;
    let dit_remplacer = canal(&bob, "Dit remplacer", Some(vivant.room_id().as_str())).await;
    for salon in [&par_bob, &ferme_bob, &vivant, &se_dit_remplace, &dit_remplacer] {
        telephone.join_room_by_id(salon.room_id()).await.expect("alice entre");
    }
    let [par_alice_id, par_bob_id, ferme_alice_id, ferme_bob_id, vivant_id, se_dit_remplace_id, dit_remplacer_id] =
        [&par_alice, &par_bob, &ferme_alice, &ferme_bob, &vivant, &se_dit_remplace, &dit_remplacer]
            .map(|salon| salon.room_id().to_string());
    let liste = || "listé".to_owned();
    en_place(
        &bench,
        &telephone,
        "avant",
        &[
            ("par alice", &par_alice_id, liste()),
            ("par bob", &par_bob_id, liste()),
            ("app fermée, par alice", &ferme_alice_id, liste()),
            ("app fermée, par bob", &ferme_bob_id, liste()),
            ("vivant", &vivant_id, liste()),
            ("se dit remplacé", &se_dit_remplace_id, liste()),
            ("dit remplacer", &dit_remplacer_id, liste()),
        ],
    )
    .await;

    // App ouverte.
    let annonce = json!({ "body": "Remplacé", "replacement_room": vivant_id });
    se_dit_remplace.send_state_event_raw("m.room.tombstone", "", annonce).await.expect("salon qui se dit remplacé");
    let suite_alice = remplacer(&telephone, &par_alice).await;
    let suite_bob = remplacer(&bob, &par_bob).await;
    let mut sans_lien = vec![
        ("vivant", vivant_id.as_str(), liste()),
        ("se dit remplacé", se_dit_remplace_id.as_str(), liste()),
        ("dit remplacer", dit_remplacer_id.as_str(), liste()),
    ];
    let mut attendu = sans_lien.clone();
    attendu.extend([
        ("par alice", par_alice_id.as_str(), format!("remplacé par {suite_alice}")),
        ("suite d'alice", suite_alice.as_str(), liste()),
        ("par bob", par_bob_id.as_str(), format!("listé, vers {suite_bob}")),
        ("suite de bob", suite_bob.as_str(), "absent".to_owned()),
    ]);
    en_place(&bench, &telephone, "app ouverte", &attendu).await;
    let moteur = bench.service.client().await.unwrap();
    assert!(
        moteur.get_room(se_dit_remplace.room_id()).unwrap().is_tombstoned(),
        "le salon n'est pas annoncé comme remplacé"
    );

    // « Aller au nouveau canal », puis le quitter : l'ancien laisse sa place, et la reprend.
    bench.service.join(suite_bob.clone(), Vec::new()).await.expect("nouvelle version rejointe");
    attendu.truncate(sans_lien.len() + 2);
    let mut rejoint = attendu.clone();
    rejoint.push(("par bob", &par_bob_id, format!("remplacé par {suite_bob}")));
    rejoint.push(("suite de bob", &suite_bob, liste()));
    en_place(&bench, &telephone, "nouvelle version rejointe", &rejoint).await;
    bench.service.leave(suite_bob.clone()).await.expect("nouvelle version quittée");
    attendu.push(("par bob", &par_bob_id, format!("listé, vers {suite_bob}")));
    attendu.push(("suite de bob", &suite_bob, "absent".to_owned()));
    en_place(&bench, &telephone, "nouvelle version quittée", &attendu).await;

    // Remplacés pendant que l'app est fermée.
    drop(moteur);
    bench.close_app().await;
    let suite_ferme_alice = remplacer(&telephone, &ferme_alice).await;
    let suite_ferme_bob = remplacer(&bob, &ferme_bob).await;
    bench.reopen_app();
    bench.service.clone().restore().await;
    attendu.extend([
        ("app fermée, par alice", ferme_alice_id.as_str(), format!("remplacé par {suite_ferme_alice}")),
        ("suite, app fermée, d'alice", suite_ferme_alice.as_str(), liste()),
        ("app fermée, par bob", ferme_bob_id.as_str(), format!("listé, vers {suite_ferme_bob}")),
        ("suite, app fermée, de bob", suite_ferme_bob.as_str(), "absent".to_owned()),
    ]);
    en_place(&bench, &telephone, "app relancée", &attendu).await;

    // Relancée après une longue absence : la synchronisation repart de zéro.
    bench.close_app().await;
    positions_oubliees();
    bench.reopen_app();
    bench.service.clone().restore().await;
    en_place(&bench, &telephone, "app relancée, position oubliée", &attendu).await;

    // Les anciens canaux n'ont jamais été quittés : le serveur le dit.
    let rejoints = telephone.send(joined_rooms::v3::Request::new()).await.expect("salons rejoints").joined_rooms;
    sans_lien.retain(|(_, id, _)| !rejoints.iter().any(|salon| salon == id));
    assert!(sans_lien.is_empty(), "canaux quittés : {sans_lien:?}");
    for salon in [&par_alice, &par_bob, &ferme_alice, &ferme_bob] {
        assert!(rejoints.iter().any(|id| id == salon.room_id()), "ancien canal quitté par Alpaga");
    }
}

/// Un canal d'équipe remplacé (#1139) : le serveur ne range pas la nouvelle version dans
/// l'équipe. L'ancien reste donc dans la liste, jusqu'à ce qu'on l'y range.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_canal_d_equipe_remplace() {
    let serveur = serveur();
    let bench = alpaga(&serveur).await;
    let alice = bench.service.client().await.unwrap();
    let mut demande = NewRoom::new();
    demande.name = Some(format!("Équipe {}", random_hex(4).unwrap()));
    demande.creation_content = Some(Raw::new(&json!({ "type": "m.space" })).unwrap().cast_unchecked());
    let equipe = alice.create_room(demande).await.expect("équipe créée");
    let equipe_id = equipe.room_id().to_string();
    let mut demande = NewRoom::new();
    demande.name = Some(format!("Projet {}", random_hex(4).unwrap()));
    let ancien = alice.create_room(demande).await.expect("canal créé").room_id().to_owned();
    let ranger = async |canal: &RoomId| {
        let lien = json!({ "via": ["localhost"] });
        equipe.send_state_event_raw("m.space.child", canal.as_str(), lien).await.expect("canal rangé dans l'équipe");
    };
    let dans_l_equipe = |liste: &Value, id: &RoomId| {
        let equipes = channel(liste, id.as_str()).map(|canal| canal["teamIds"].clone());
        equipes.is_some_and(|equipes| equipes.as_array().unwrap().iter().any(|id| *id == equipe_id))
    };
    ranger(&ancien).await;
    salons_quand(&bench, "canal dans l'équipe", |liste| dans_l_equipe(liste, &ancien)).await;

    let remplacer = Remplacer::new(ancien.clone(), RoomVersionId::V11);
    let nouveau = alice.send(remplacer).await.expect("canal remplacé").replacement_room;
    let liste = salons_quand(&bench, "les deux canaux", |liste| {
        channel(liste, nouveau.as_str()).is_some()
            && channel(liste, ancien.as_str()).is_none_or(|canal| canal["replacedBy"] == nouveau.as_str())
    })
    .await;
    assert!(!dans_l_equipe(&liste, &nouveau), "le serveur range la suite dans l'équipe : l'essai ne prouve rien");
    assert!(
        dans_l_equipe(&liste, &ancien),
        "l'ancien canal a disparu de son équipe : {}",
        place(&bench, ancien.as_str())
    );

    ranger(&nouveau).await;
    let liste =
        salons_quand(&bench, "ancien canal hors de la liste", |liste| channel(liste, ancien.as_str()).is_none()).await;
    assert!(dans_l_equipe(&liste, &nouveau), "la nouvelle version n'est pas dans l'équipe");
    assert_eq!(place(&bench, ancien.as_str()), format!("remplacé par {nouveau}"));
}

/// Quitter un canal ou une équipe, ou refuser une invitation, ne quitte que lui
/// (#1153), contre un vrai serveur : chacun est la suite d'un même canal.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_quitter_un_canal_ne_quitte_que_lui() {
    let serveur = serveur();
    let bench = alpaga(&serveur).await;
    let moteur = bench.service.client().await.unwrap();
    let alice = moteur.user_id().unwrap().to_owned();
    let bob = bob(&serveur).await;
    let rejoints = async || moteur.send(joined_rooms::v3::Request::new()).await.expect("salons rejoints").joined_rooms;

    let mut demande = NewRoom::new();
    demande.name = Some(format!("Remplacé {}", random_hex(4).unwrap()));
    demande.preset = Some(RoomPreset::PublicChat);
    let ancien = bob.create_room(demande).await.expect("canal créé par bob");
    let ancien_id = ancien.room_id().to_string();
    bench.service.join(ancien_id.clone(), vec![]).await.expect("ancien canal rejoint");
    let remplacer = Remplacer::new(ancien.room_id().to_owned(), RoomVersionId::V11);
    let nouveau = bob.send(remplacer).await.expect("canal remplacé").replacement_room;
    bench.service.join(nouveau.to_string(), vec![]).await.expect("nouvelle version rejointe");
    let connu = Instant::now() + PATIENCE;
    while moteur.get_room(&nouveau).and_then(|salon| salon.predecessor_room()).is_none() {
        assert!(Instant::now() < connu, "la nouvelle version ne dit pas d'où elle vient");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    bench.service.leave(nouveau.to_string()).await.expect("nouvelle version quittée");
    salons_quand(&bench, "nouvelle version hors de la liste", |liste| channel(liste, nouveau.as_str()).is_none()).await;
    let reste = rejoints().await;
    assert!(!reste.contains(&nouveau), "la nouvelle version n'est pas quittée");
    assert!(reste.iter().any(|id| id == ancien.room_id()), "l'ancien canal est quitté aussi");

    // Une invitation à un canal, une à une équipe, puis une équipe rejointe et quittée.
    for (cas, equipe, rejointe) in [
        ("invitation à un canal", false, false),
        ("invitation à une équipe", true, false),
        ("équipe quittée", true, true),
    ] {
        let mut demande = NewRoom::new();
        demande.name = Some(format!("Suite {}", random_hex(4).unwrap()));
        demande.invite = vec![alice.clone()];
        let mut creation = json!({ "predecessor": { "room_id": ancien_id, "event_id": "$fin" } });
        if equipe {
            creation["type"] = json!("m.space");
        }
        demande.creation_content = Some(Raw::new(&creation).unwrap().cast_unchecked());
        let suite = bob.create_room(demande).await.expect("suite créée par bob").room_id().to_owned();
        let etat = || moteur.get_room(&suite).map(|salon| salon.state());
        let etat_quand = async |voulu: RoomState| {
            let limite = Instant::now() + PATIENCE;
            while etat() != Some(voulu) {
                assert!(Instant::now() < limite, "{cas} : {:?}, au lieu de {voulu:?}", etat());
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        etat_quand(RoomState::Invited).await;
        // Le SDK crée l'invitation avant d'en enregistrer le contenu : d'où elle vient
        // se sait un instant après.
        let limite = Instant::now() + PATIENCE;
        while moteur.get_room(&suite).and_then(|salon| salon.predecessor_room()).is_none() {
            assert!(Instant::now() < limite, "{cas} : l'invitation ne dit pas d'où elle vient, l'essai ne prouve rien");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if rejointe {
            bench.service.join(suite.to_string(), vec![]).await.expect("équipe rejointe");
            etat_quand(RoomState::Joined).await;
        }
        bench.service.leave(suite.to_string()).await.expect(cas);
        // Dès la réponse : l'équipe est quittée, l'invitation oubliée.
        assert_eq!(etat(), rejointe.then_some(RoomState::Left), "{cas}");
        let reste = rejoints().await;
        assert!(!reste.contains(&suite), "{cas} : toujours rejoint");
        assert!(reste.iter().any(|id| id == ancien.room_id()), "{cas} : l'ancien canal est quitté aussi");
    }
    let liste = serde_json::to_value(bench.service.rooms_snapshot()).unwrap();
    assert!(channel(&liste, &ancien_id).is_some(), "ancien canal sorti de la liste");
}

/// Le texte d'un message du salon, tel que le moteur l'a envoyé à l'interface :
/// son identifiant sur le serveur et son genre (`text`, ou `utd` s'il est
/// resté illisible).
async fn message_affiche(bench: &Bench, salon: &str, texte: &str) -> (String, String) {
    let limite = Instant::now() + PATIENCE;
    loop {
        if let Some(trouve) = deja_affiche(bench, salon, texte) {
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

/// Attend que ce message porte ce signe sur l'appareil qui l'a chiffré, ou aucun.
async fn appareil_signale(bench: &Bench, salon: &str, texte: &str, attendu: Option<&str>) {
    let limite = Instant::now() + PATIENCE;
    loop {
        let message = bench.emitted("timeline").into_iter().rev().find(|maj| maj["roomId"] == salon).and_then(|maj| {
            maj["items"].as_array()?.iter().find(|m| m["body"] == texte && m["eventId"].is_string()).cloned()
        });
        if message.as_ref().is_some_and(|message| message["deviceWarning"].as_str() == attendu) {
            return;
        }
        assert!(Instant::now() < limite, "« {texte} », signe attendu {attendu:?} : {message:#?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Le même, sans attendre : rien si l'interface ne l'a pas encore reçu.
fn deja_affiche(bench: &Bench, salon: &str, texte: &str) -> Option<(String, String)> {
    bench.emitted("timeline").iter().rev().find_map(|maj| {
        if maj["roomId"] != salon {
            return None;
        }
        let message = maj["items"].as_array()?.iter().find(|m| m["body"] == texte && m["eventId"].is_string())?;
        Some((message["eventId"].as_str()?.to_owned(), message["kind"].as_str()?.to_owned()))
    })
}

/// Le texte d'un message chiffré, une fois qu'un autre client l'a déchiffré.
async fn dechiffre_par(client: &Client, qui: &str, salon: &RoomId, message: &EventId) -> String {
    chez_bob(client, &format!("message déchiffré par {qui}"), async || {
        let event = client.get_room(salon)?.event(message, None).await.ok()?;
        let clair: Value = serde_json::from_str(event.raw().json().get()).ok()?;
        (event.encryption_info().is_some() && clair["type"] == "m.room.message")
            .then(|| clair["content"]["body"].as_str().unwrap_or_default().to_owned())
    })
    .await
}

/// L'événement tel que le serveur le garde, sans déchiffrement : son type.
async fn type_sur_le_serveur(client: &Client, salon: &Room, event: &EventId) -> String {
    let demande = get_room_event::v3::Request::new(salon.room_id().to_owned(), event.to_owned());
    let reponse = client.send(demande).await.expect("événement lu sur le serveur");
    let brut: Value = serde_json::from_str(reponse.event.json().get()).expect("événement en JSON");
    brut["type"].as_str().unwrap_or_default().to_owned()
}

/// Un canal chiffré créé par le moteur, où bob est entré : son identifiant, et
/// le salon vu par bob.
async fn canal_chiffre_avec_bob(bench: &Bench, bob: &Client) -> (String, Room) {
    let bob_id = bob.user_id().unwrap().to_owned();
    // Bob publie les clés de son appareil : sans elles, le moteur n'aurait personne à qui chiffrer.
    bob.sync_once(SyncSettings::default().timeout(Duration::from_secs(1)))
        .await
        .expect("première synchronisation de bob");

    // Le canal est créé comme l'interface le fait : chiffré, sur invitation.
    let canal = NewChannel {
        team_id: None,
        name: format!("Chiffré {}", random_hex(4).unwrap()),
        topic: String::new(),
        access: "invite".to_owned(),
        external: false,
    };
    let id = bench.service.create_channel(canal).await.expect("canal créé par le moteur").id;
    salons_quand(bench, "canal chiffré dans la liste du moteur", |salons| {
        channel(salons, &id).is_some_and(|c| c["encrypted"] == true)
    })
    .await;
    bench.service.invite(id.clone(), Some(bob_id.to_string()), None).await.expect("bob invité par le moteur");
    let salon_id = matrix_sdk::ruma::RoomId::parse(&id).unwrap();
    chez_bob(bob, "invitation reçue par bob", async || bob.get_room(&salon_id)).await;
    bob.join_room_by_id(&salon_id).await.expect("bob rejoint le canal");
    let salon = chez_bob(bob, "canal rejoint par bob, chiffré", async || {
        let salon = bob.get_room(&salon_id)?;
        (salon.state() == RoomState::Joined && salon.encryption_state().is_encrypted()).then_some(salon)
    })
    .await;
    salons_quand(bench, "bob dans le canal", |salons| channel(salons, &id).is_some_and(|c| c["memberCount"] == 2))
        .await;
    (id, salon)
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
    let (id, salon) = canal_chiffre_avec_bob(&bench, &bob).await;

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
    assert_eq!(dechiffre_par(&bob, "bob", salon.room_id(), &envoye).await, D_ALICE);

    // De bob vers alice : le moteur l'affiche en clair, pas « message illisible ».
    const DE_BOB: &str = "Bonjour alice, réponse chiffrée de bob";
    let reponse =
        salon.send(RoomMessageEventContent::text_plain(DE_BOB)).await.expect("message de bob").response.event_id;
    assert_eq!(type_sur_le_serveur(&bob, &salon, &reponse).await, "m.room.encrypted", "le message de bob est en clair");
    let (recu, genre) = message_affiche(&bench, &id, DE_BOB).await;
    assert_eq!(recu, reponse.as_str());
    assert_eq!(genre, "text", "le message de bob est resté illisible");
}

/// La bannière d'un message chiffré, d'un bout à l'autre (#575) : il arrive par
/// la vraie synchronisation, le SDK le déchiffre et le juge avec les vraies
/// règles du compte, et l'app demande la bannière au système, en clair, avec
/// son canal. Ce qui n'a pas de bannière est vu par `alerts_tests`. L'affichage
/// lui-même, par macOS, Windows ou Linux, reste à la recette.
///
/// Émile, et non alice : le message reste non lu, et la pastille d'alice est
/// comptée par un autre essai. Avec bob seul, le canal n'a que deux membres :
/// pour Matrix, chaque message y notifie comme un message direct.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_banniere_d_un_message_chiffre() {
    let serveur = serveur();
    let (bench, bureau) = Bench::with_alerts();
    let bench = connecter(bench, &serveur, &serveur.emile).await;
    let bob = bob(&serveur).await;
    let (id, salon) = canal_chiffre_avec_bob(&bench, &bob).await;

    // Un premier message, jusqu'à l'écran : la clé de bob est arrivée.
    const PREMIER: &str = "Bonjour émile";
    const MESSAGE: &str = "Tu as une minute ?";
    bench.service.clone().timeline_open(id.clone(), None).await.expect("canal ouvert");
    salon.send(RoomMessageEventContent::text_plain(PREMIER)).await.expect("premier message de bob");
    message_affiche(&bench, &id, PREMIER).await;
    let envoye =
        salon.send(RoomMessageEventContent::text_plain(MESSAGE)).await.expect("message de bob").response.event_id;
    assert_eq!(type_sur_le_serveur(&bob, &salon, &envoye).await, "m.room.encrypted", "le message est en clair");

    let limite = Instant::now() + PATIENCE;
    let banniere = loop {
        let bannieres = bureau.banners.lock().unwrap().clone();
        if let Some(banniere) = bannieres.iter().find(|b| b.body.contains(MESSAGE)) {
            break banniere.clone();
        }
        assert!(Instant::now() < limite, "le message n'a pas eu sa bannière : {bannieres:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert_eq!(banniere.body, format!("bob\u{a0}: {MESSAGE}"));
    assert!(banniere.title.starts_with("Chiffré "), "le titre est le canal : {banniere:?}");
    assert_eq!(banniere.room_id.as_deref(), Some(id.as_str()), "un clic ouvre le canal du message");
}

/// Un forum créé par le moteur dans une équipe (#1750) : le serveur accepte ses réglages, le
/// publie dans l'annuaire et le range dans l'équipe ; bob, qui n'est pas de l'équipe, le
/// rejoint sans invitation et lit en clair ce qui a été écrit avant son arrivée.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_forum_cree_dans_une_equipe() {
    let serveur = serveur();
    let bench = alpaga(&serveur).await;
    let alice = bench.service.client().await.unwrap();
    let bob = bob(&serveur).await;
    let mut demande = NewRoom::new();
    demande.name = Some(format!("Équipe {}", random_hex(4).unwrap()));
    demande.creation_content = Some(Raw::new(&json!({ "type": "m.space" })).unwrap().cast_unchecked());
    let equipe = alice.create_room(demande).await.expect("équipe créée").room_id().to_string();
    salons_quand(&bench, "équipe créée", |salons| {
        salons["teams"].as_array().is_some_and(|equipes| equipes.iter().any(|e| e["id"] == equipe.as_str()))
    })
    .await;

    let nom = format!("Forum {}", random_hex(4).unwrap());
    let forum = NewChannel {
        team_id: Some(equipe.clone()),
        name: nom.clone(),
        topic: "Questions et réponses".to_owned(),
        access: "forum".to_owned(),
        external: false,
    };
    let CreatedChannel { id, filed, .. } = bench.service.create_channel(forum).await.expect("forum créé par le moteur");
    assert!(filed, "rangé dans l'équipe");
    salons_quand(&bench, "forum dans l'équipe, non chiffré", |salons| {
        channel(salons, &id).is_some_and(|c| {
            c["kind"] == "forum" && c["encrypted"] == false && c["teamIds"] == json!([equipe.as_str()])
        })
    })
    .await;
    let salon_id = RoomId::parse(&id).unwrap();
    let salon = alice.get_room(&salon_id).unwrap();
    let avant = salon.send(RoomMessageEventContent::text_plain("Écrit avant bob")).await.expect("message envoyé");
    let avant = avant.response.event_id;

    // Synapse crée le salon même quand il refuse de le publier : c'est l'annuaire qui le dit.
    // Par la recherche, comme Tchap web : la simple lecture part sans connexion, et Synapse la refuse.
    let annuaire = bob.public_rooms_filtered(Annuaire::new()).await.expect("annuaire lu par bob");
    let publie = annuaire.chunk.iter().find(|salon| salon.room_id == salon_id).expect("forum dans l'annuaire");
    assert_eq!(publie.name.as_deref(), Some(nom.as_str()));

    let chez_bob = bob.join_room_by_id(&salon_id).await.expect("bob rejoint le forum sans invitation");
    assert_eq!(type_sur_le_serveur(&bob, &chez_bob, &avant).await, "m.room.message");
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
    let ouvert = bench.service.create_channel(canal).await.expect("canal créé par le moteur").id;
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
        if gardees.get(&id) == Some(&AccessRule::Absent) && gardees.get(&ouvert) == Some(&AccessRule::External) {
            break;
        }
        assert!(Instant::now() < limite, "règles gardées : {gardees:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Un appareil déjà connecté du compte, comme Tchap sur le téléphone : un
/// client Matrix simple, qui donne au compte ses clés de signature. Le serveur
/// redemande le mot de passe pour les publier.
async fn ancien_appareil(serveur: &Serveur, compte: &str) -> Client {
    let client = autre_client(serveur, compte, "Ancien appareil (essai)").await;
    // Ses propres clés d'appareil d'abord.
    client.sync_once(SyncSettings::default().timeout(Duration::from_secs(1))).await.expect("première synchronisation");
    if let Err(e) = client.encryption().bootstrap_cross_signing(None).await {
        let demande = e.as_uiaa_response().expect("le serveur demande le mot de passe");
        let mut mot_de_passe = uiaa::Password::new(
            uiaa::UserIdentifier::Matrix(uiaa::MatrixUserIdentifier::new(compte.to_owned())),
            serveur.mot_de_passe.clone(),
        );
        mot_de_passe.session = demande.session.clone();
        client
            .encryption()
            .bootstrap_cross_signing(Some(uiaa::AuthData::Password(mot_de_passe)))
            .await
            .expect("clés de signature du compte publiées");
    }
    client
}

/// L'état de la session du moteur, tel que l'interface le reçoit.
fn session(bench: &Bench) -> Value {
    serde_json::to_value(bench.service.session_state()).unwrap()
}

/// Attend un état de session du moteur ; `autre` se synchronise pendant ce temps.
async fn session_quand(bench: &Bench, autre: &Client, quoi: &str, pret: impl Fn(&Value) -> bool) -> Value {
    let limite = Instant::now() + PATIENCE;
    loop {
        let etat = session(bench);
        if pret(&etat) {
            return etat;
        }
        assert!(Instant::now() < limite, "{quoi} : {etat}");
        autre.sync_once(SyncSettings::default().timeout(Duration::from_secs(1))).await.expect("synchronisation");
    }
}

/// Un salon chiffré créé par `hote`, où `ancien` est entré, et un message de
/// `hote` : l'ancien appareil le déchiffre, puis sauvegarde sa clé si son compte
/// a une sauvegarde. Une session ouverte ensuite n'a jamais reçu cette clé.
async fn salon_avec_historique(hote: &Client, ancien: &Client, texte: &str) -> (Room, OwnedEventId) {
    let compte = ancien.user_id().unwrap().to_owned();
    // Son créateur publie d'abord les clés de son appareil.
    hote.sync_once(SyncSettings::default().timeout(Duration::from_secs(1))).await.expect("première synchronisation");
    let mut demande = NewRoom::new();
    demande.name = Some(format!("Historique {}", random_hex(4).unwrap()));
    demande.invite = vec![compte.clone()];
    demande.initial_state = vec![
        InitialStateEvent::with_empty_state_key(RoomEncryptionEventContent::with_recommended_defaults()).to_raw_any(),
    ];
    let salon = hote.create_room(demande).await.expect("salon chiffré créé");
    chez_bob(ancien, "invitation reçue par l'ancien appareil", async || ancien.get_room(salon.room_id())).await;
    ancien.join_room_by_id(salon.room_id()).await.expect("l'ancien appareil rejoint le salon");
    chez_bob(hote, "entrée dans le salon, vue par son créateur", async || {
        let membre = salon.get_member_no_sync(&compte).await.ok().flatten()?;
        (*membre.membership() == matrix_sdk::ruma::events::room::member::MembershipState::Join).then_some(())
    })
    .await;
    let message = salon.send(RoomMessageEventContent::text_plain(texte)).await.expect("message envoyé");
    let message = message.response.event_id;
    assert_eq!(dechiffre_par(ancien, "l'ancien appareil", salon.room_id(), &message).await, texte);
    ancien.encryption().backups().wait_for_steady_state().await.expect("clés sauvegardées par l'ancien appareil");
    (salon, message)
}

/// Une session neuve relit l'historique chiffré avec la clé de récupération
/// (#845). Carole a un ancien appareil, qui active la récupération et reçoit
/// un message chiffré de bob. Elle se connecte ensuite dans Alpaga : le moteur
/// demande la clé, l'accepte, et le message d'avant cette session, dont elle
/// n'a jamais reçu la clé, s'affiche en clair, relu dans la sauvegarde des clés.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_session_neuve_relit_l_historique_avec_la_cle_de_recuperation() {
    let serveur = serveur();
    let ancien = ancien_appareil(&serveur, &serveur.carole).await;
    let cle = ancien.encryption().recovery().enable().await.expect("récupération activée sur l'ancien appareil");
    let bob = bob(&serveur).await;

    // Un salon chiffré de bob, où carole entre par son ancien appareil, et le
    // message d'avant la nouvelle session.
    const AVANT: &str = "Message d'avant la nouvelle session";
    let (salon, message) = salon_avec_historique(&bob, &ancien, AVANT).await;
    let id = salon.room_id().to_string();

    // La nouvelle session, dans Alpaga : le moteur demande la clé de récupération.
    let bench = alpaga_de(&serveur, &serveur.carole).await;
    session_quand(&bench, &ancien, "le moteur demande la clé de récupération", |etat| {
        etat["kind"] == "needsRecovery"
    })
    .await;
    bench.service.recover(cle).await.expect("clé de récupération acceptée");
    let etat = session(&bench);
    assert_eq!((etat["kind"].as_str(), etat["verified"].as_bool()), (Some("ready"), Some(true)), "{etat}");

    // L'historique : le message d'avant cette session, en clair.
    bench.service.clone().timeline_open(id.clone(), None).await.expect("salon ouvert");
    let (recu, genre) = message_affiche(&bench, &id, AVANT).await;
    assert_eq!(recu, message.as_str());
    assert_eq!(genre, "text", "le message d'avant la session est resté illisible");
}

/// La vérification par emojis entre deux sessions (#845). David a un ancien
/// appareil, avec les clés de signature du compte. Il se connecte dans Alpaga
/// et lance la vérification : l'ancien appareil l'accepte, les deux affichent
/// les mêmes emojis, chacun confirme, et la session d'Alpaga est vérifiée.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_verification_par_emojis_entre_deux_sessions() {
    let serveur = serveur();
    let ancien = ancien_appareil(&serveur, &serveur.david).await;
    let bench = alpaga_de(&serveur, &serveur.david).await;
    verifier_par_emojis(&bench, &ancien).await;
}

/// Alpaga demande la vérification à l'ancien appareil du compte, qui l'accepte ;
/// au retour, la session d'Alpaga est vérifiée.
async fn verifier_par_emojis(bench: &Bench, ancien: &Client) {
    let compte = ancien.user_id().unwrap().to_owned();
    connaitre_alpaga(bench, ancien).await;
    // L'ancien appareil note la demande de vérification qu'il reçoit.
    let recue = Arc::new(Mutex::new(None::<OwnedTransactionId>));
    ancien.add_event_handler({
        let recue = recue.clone();
        move |demande: ToDeviceKeyVerificationRequestEvent| {
            let recue = recue.clone();
            async move {
                *recue.lock().unwrap() = Some(demande.content.transaction_id);
            }
        }
    });

    // Alpaga demande ; l'ancien appareil accepte.
    bench.service.clone().verification_start().await.expect("demande de vérification envoyée par le moteur");
    let demande = chez_bob(ancien, "demande reçue par l'ancien appareil", async || {
        let id = recue.lock().unwrap().clone()?;
        ancien.encryption().get_verification_request(&compte, id.as_str()).await
    })
    .await;
    demande.accept().await.expect("demande acceptée par l'ancien appareil");
    comparer_les_emojis(bench, ancien, &demande).await;
}

/// La session d'Alpaga, ouverte et pas encore vérifiée, est connue de l'ancien appareil.
async fn connaitre_alpaga(bench: &Bench, ancien: &Client) -> Device {
    let compte = ancien.user_id().unwrap().to_owned();
    let etat = session_quand(bench, ancien, "session du moteur ouverte, pas encore vérifiée", |etat| {
        etat["kind"] == "ready" || etat["kind"] == "needsRecovery"
    })
    .await;
    assert_ne!(etat["verified"], true, "la session est vérifiée avant toute comparaison : {etat}");

    // Un appareil écarte la demande d'une session qu'il ne connaît pas encore
    // (#1138) : l'ancien apprend d'abord celle d'Alpaga, comme un Tchap ouvert.
    let alpaga = bench.service.client().await.unwrap().device_id().unwrap().to_owned();
    chez_bob(ancien, "session d'Alpaga connue de l'ancien appareil", async || {
        ancien.encryption().get_device(&compte, &alpaga).await.unwrap()
    })
    .await
}

/// La demande est acceptée : la comparaison va jusqu'à une session d'Alpaga vérifiée.
async fn comparer_les_emojis(bench: &Bench, ancien: &Client, demande: &VerificationRequest) {
    // Le moteur lance la comparaison ; l'ancien appareil la suit.
    let comparaison = chez_bob(ancien, "comparaison d'emojis lancée", async || match demande.state() {
        VerificationRequestState::Transitioned { verification: Verification::SasV1(sas) } => Some(sas),
        _ => None,
    })
    .await;
    comparaison.accept().await.expect("comparaison acceptée par l'ancien appareil");
    let attendus: Vec<String> = chez_bob(ancien, "emojis de l'ancien appareil", async || comparaison.emoji())
        .await
        .iter()
        .map(|emoji| emoji.symbol.to_owned())
        .collect();

    // Les emojis envoyés à l'interface sont les mêmes.
    let limite = Instant::now() + PATIENCE;
    let affiches: Vec<String> = loop {
        let etapes = bench.emitted("verification");
        if let Some(emojis) = etapes.iter().find(|etape| etape["stage"] == "emojis") {
            break emojis["emojis"]
                .as_array()
                .unwrap()
                .iter()
                .map(|emoji| emoji["symbol"].as_str().unwrap().to_owned())
                .collect();
        }
        assert!(Instant::now() < limite, "le moteur n'a jamais montré d'emojis : {etapes:?}");
        ancien.sync_once(SyncSettings::default().timeout(Duration::from_secs(1))).await.expect("synchronisation");
    };
    assert_eq!(affiches, attendus, "les deux sessions ne montrent pas les mêmes emojis");

    // Chacun confirme : la session d'Alpaga est vérifiée.
    comparaison.confirm().await.expect("confirmation de l'ancien appareil");
    bench.service.verification_confirm().await.expect("confirmation du moteur");
    let etat = session_quand(bench, ancien, "session du moteur vérifiée", |etat| {
        etat["kind"] == "ready" && etat["verified"] == true
    })
    .await;
    assert_eq!(etat["verified"], true);
    let etapes = bench.emitted("verification");
    assert!(etapes.iter().any(|etape| etape["stage"] == "done"), "{etapes:?}");
    assert!(!etapes.iter().any(|etape| etape["stage"] == "cancelled"), "{etapes:?}");
    chez_bob(ancien, "comparaison finie sur l'ancien appareil", async || comparaison.is_done().then_some(())).await;
}

/// Le dossier du profil qu'une version laisse à la suivante (#910), donné par
/// le job dans ALPAGA_ESSAI_PROFIL.
fn profil() -> PathBuf {
    let dossier = std::env::var("ALPAGA_ESSAI_PROFIL")
        .expect("ALPAGA_ESSAI_PROFIL manque : le dossier du profil à écrire, puis à relire");
    PathBuf::from(dossier)
}

/// La session « du trousseau », écrite comme `storage.rs` l'écrit.
const SESSION_DU_PROFIL: &str = "session.json";
/// Ce que la version suivante doit retrouver : `salon`, `messages` et
/// `brouillon`. La version qui relit n'est pas celle qui écrit : ces trois
/// noms ne changent plus.
const CONTENU_DU_PROFIL: &str = "essai.json";

/// Mise à jour, premier temps (#910) : ce qu'une version laisse sur l'appareil.
/// Le job lance cet essai dans le code de la version **précédente**. Émile se
/// connecte dans le moteur, crée un canal chiffré, y écrit, y reçoit un message
/// de bob et y laisse un brouillon. Le moteur se ferme sans se déconnecter :
/// restent la session, la base locale chiffrée et ses clés.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse et dossier de profil : job bout-en-bout.yml"]
async fn profil_precedent_ecrit() {
    let serveur = serveur();
    let racine = profil();
    assert!(!racine.join(SESSION_DU_PROFIL).exists(), "ce profil est déjà écrit : {}", racine.display());
    let bench = Bench::sur(racine.clone());
    let service = bench.service.clone();
    let store_id = random_hex(8).unwrap();
    let dir = service.stores_root().unwrap().join(&store_id);
    let passphrase = random_hex(32).unwrap();
    let client = MatrixService::build_client(&serveur.adresse, &dir, &passphrase).await.unwrap();
    client
        .matrix_auth()
        .login_username(&serveur.emile, &serveur.mot_de_passe)
        .initial_device_display_name("Alpaga (version précédente)")
        .send()
        .await
        .expect("connexion au moteur");
    // Ce que l'app range dans le trousseau à la connexion (`login_inner`).
    let rangee = StoredSession {
        homeserver: serveur.adresse.clone(),
        session: client.matrix_auth().session().expect("session après la connexion"),
        passphrase: passphrase.clone(),
        store_id,
        other_server: false,
    };
    service.clone().start(client, dir, passphrase).await.expect("démarrage du moteur");

    let bob = bob(&serveur).await;
    let (id, salon) = canal_chiffre_avec_bob(&bench, &bob).await;
    const D_EMILE: &str = "Avant la mise à jour, d'émile";
    const DE_BOB: &str = "Avant la mise à jour, de bob";
    const BROUILLON: &str = "Réponse commencée avant la mise à jour";
    service.clone().timeline_open(id.clone(), None).await.expect("canal ouvert");
    service
        .clone()
        .send_message(id.clone(), None, D_EMILE.to_owned(), None, Vec::new(), None)
        .await
        .expect("message d'émile envoyé par le moteur");
    let (_, genre) = message_affiche(&bench, &id, D_EMILE).await;
    assert_eq!(genre, "text");
    salon.send(RoomMessageEventContent::text_plain(DE_BOB)).await.expect("message de bob");
    let (_, genre) = message_affiche(&bench, &id, DE_BOB).await;
    assert_eq!(genre, "text", "le message de bob est resté illisible");
    service
        .clone()
        .draft_save(id.clone(), None, Some(Draft { text: BROUILLON.to_owned(), html: None }))
        .await
        .expect("brouillon rangé");

    // L'app se ferme, puis le profil est déclaré écrit : un premier temps en
    // échec ne laisse pas de session, et le second le dit.
    bench.close_app().await;
    let contenu = json!({ "salon": id, "messages": [D_EMILE, DE_BOB], "brouillon": BROUILLON });
    fs::write(racine.join(CONTENU_DU_PROFIL), contenu.to_string()).unwrap();
    fs::write(racine.join(SESSION_DU_PROFIL), serde_json::to_string(&rangee).unwrap()).unwrap();
}

/// Mise à jour, second temps (#910) : la version **candidate** rouvre le profil
/// laissé par la précédente, par le même chemin que l'app à son lancement
/// (`restore`). La session reprend sans reconnexion, les messages chiffrés
/// d'avant se lisent encore, le brouillon est là, et le chiffrement marche
/// toujours dans les deux sens. Une base locale ou une session que la nouvelle
/// version ne relit plus déconnecterait chaque agent à la mise à jour : cet
/// essai échoue alors avant la publication.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse et dossier de profil : job bout-en-bout.yml"]
async fn profil_precedent_relu() {
    let serveur = serveur();
    let racine = profil();
    let lire = |nom: &str| {
        fs::read_to_string(racine.join(nom))
            .unwrap_or_else(|e| panic!("{nom} manque : la version précédente n'a pas fini d'écrire le profil ({e})"))
    };
    let rangee: StoredSession = serde_json::from_str(&lire(SESSION_DU_PROFIL))
        .expect("la session rangée par la version précédente ne se relit plus");
    let contenu: Value = serde_json::from_str(&lire(CONTENU_DU_PROFIL)).expect("contenu du profil illisible");
    let id = contenu["salon"].as_str().expect("salon du profil").to_owned();
    let base = racine.join("stores").join(&rangee.store_id);

    let bench = Bench::sur(racine);
    bench.set_stored(rangee);
    bench.service.clone().restore().await;
    let etat = session(&bench);
    assert!(
        matches!(etat["kind"].as_str(), Some("syncing" | "ready")),
        "la session de la version précédente n'a pas repris : {etat}"
    );
    assert!(base.is_dir(), "la base locale de la version précédente a été supprimée");

    // Ce qui était là avant la mise à jour.
    salons_quand(&bench, "canal de la version précédente dans la liste", |salons| {
        channel(salons, &id).is_some_and(|c| c["encrypted"] == true)
    })
    .await;
    bench.service.clone().timeline_open(id.clone(), None).await.expect("canal ouvert");
    for texte in contenu["messages"].as_array().expect("messages du profil") {
        let texte = texte.as_str().expect("texte d'un message");
        let (_, genre) = message_affiche(&bench, &id, texte).await;
        assert_eq!(genre, "text", "« {texte} », lu avant la mise à jour, ne se lit plus");
    }
    let brouillon = bench.service.clone().draft_load(id.clone(), None).await.expect("lecture du brouillon");
    assert_eq!(
        brouillon.map(|brouillon| brouillon.text).as_deref(),
        contenu["brouillon"].as_str(),
        "le brouillon d'avant la mise à jour"
    );

    // Ce qui arrive après : bob écrit depuis un nouvel appareil, le moteur le lit.
    let bob = bob(&serveur).await;
    let salon_id = matrix_sdk::ruma::RoomId::parse(&id).unwrap();
    let salon = chez_bob(&bob, "canal retrouvé par bob, chiffré", async || {
        let salon = bob.get_room(&salon_id)?;
        (salon.state() == RoomState::Joined && salon.encryption_state().is_encrypted()).then_some(salon)
    })
    .await;
    const DE_BOB: &str = "Après la mise à jour, de bob";
    let recu = salon.send(RoomMessageEventContent::text_plain(DE_BOB)).await.expect("message de bob").response.event_id;
    assert_eq!(type_sur_le_serveur(&bob, &salon, &recu).await, "m.room.encrypted", "le message de bob est en clair");
    let (_, genre) = message_affiche(&bench, &id, DE_BOB).await;
    assert_eq!(genre, "text", "le message reçu après la mise à jour est resté illisible");

    // Et le moteur écrit encore, chiffré.
    const D_EMILE: &str = "Après la mise à jour, d'émile";
    bench
        .service
        .clone()
        .send_message(id.clone(), None, D_EMILE.to_owned(), None, Vec::new(), None)
        .await
        .expect("message d'émile envoyé après la mise à jour");
    let (envoye, genre) = message_affiche(&bench, &id, D_EMILE).await;
    assert_eq!(genre, "text");
    let envoye = EventId::parse(&envoye).unwrap();
    assert_eq!(type_sur_le_serveur(&bob, &salon, &envoye).await, "m.room.encrypted", "le message d'émile est en clair");
}

/// La vérification part de l'autre appareil (#1725) : Alpaga montre la demande, l'accepte, et
/// la session est vérifiée. Une seconde, dans la session vérifiée, se retire quand l'autre
/// appareil l'annule.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job bout-en-bout.yml"]
async fn reel_verification_demandee_par_l_autre_appareil() {
    let serveur = serveur();
    let compte = nouveau_compte(&serveur, "camille");
    let ancien = ancien_appareil(&serveur, &compte).await;
    ancien.encryption().recovery().enable().await.expect("récupération activée par l'autre client");
    let bench = autre_serveur_a_verifier(&serveur, &compte, &ancien).await;
    let etapes = |etape: &str| bench.emitted("verification").iter().filter(|e| e["stage"] == etape).count();

    let alpaga = connaitre_alpaga(&bench, &ancien).await;
    let demande = alpaga.request_verification().await.expect("demande de l'ancien appareil");
    chez_bob(&ancien, "demande montrée par Alpaga", async || (etapes("received") == 1).then_some(())).await;
    assert_eq!(bench.emitted("verification")[0]["device"], "Ancien appareil (essai)");
    bench.service.verification_accept().expect("demande acceptée dans Alpaga");
    comparer_les_emojis(&bench, &ancien, &demande).await;

    // La première, finie, est oubliée : le SDK n'en veut qu'une à la fois.
    ancien.sync_once(SyncSettings::default().timeout(Duration::from_secs(1))).await.expect("synchronisation");
    let seconde = alpaga.request_verification().await.expect("seconde demande de l'ancien appareil");
    chez_bob(&ancien, "seconde demande montrée", async || (etapes("received") == 2).then_some(())).await;
    seconde.cancel().await.expect("annulée par l'ancien appareil");
    chez_bob(&ancien, "seconde demande retirée", async || (etapes("cancelled") == 1).then_some(())).await;
    bench.service.verification_accept().expect_err("la demande retirée ne s'accepte plus");
    bench.service.clone().logout().await.expect("déconnexion");
}
