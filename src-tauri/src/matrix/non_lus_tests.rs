//! Prototype « Résumer les non-lus » : la lecture des vrais non-lus d'un
//! salon (`non_lus.rs`), contre un faux serveur Matrix et des salons de
//! démonstration : fils, messages modifiés ou supprimés, réactions, pièces
//! jointes, position de lecture. Puis la garde de `ia.rs` par-dessus : avec la
//! constante de l'app, une session ouverte ne laisse rien partir ; il faut
//! l'ouvrir à la main, ici, pour que les salons de démonstration se résument.
//! Sur le banc d'essai de `session_tests` ; le modèle est un second faux
//! serveur. Aucun vrai service, aucun vrai message.

use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::Result;
use matrix_sdk::test_utils::{
    mocks::MatrixMockServer,
    wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    },
};
use serde_json::{Value, json};

use super::{
    session_tests::{Bench, user_id},
    unread_tests::{OTHER, message, open_session, state, sync},
};
use crate::{
    ia::{
        Acces, Avance, Cles, Fournisseur, MESSAGES_REELS, Refus, Reglages, Salon, envoi::Limites, journal, resumer_vers,
    },
    model::SessionState,
};

/// Le 15 décembre 2026 à 9 h UTC : 10 h à l'heure de l'appareil des essais.
const T: u64 = 1_797_325_200_000;
const MINUTE: u64 = 60_000;
/// L'appareil des essais est à l'heure de Paris en hiver.
const DECALAGE: i32 = 60;

fn a(minutes: u64) -> u64 {
    T + minutes * MINUTE
}

/// Un salon de démonstration : vous et l'autre membre, sa règle d'accès de
/// Tchap (`rule`, ou aucune), ses messages et la dernière position lue.
fn salon(rule: Option<&str>, messages: Vec<Value>, lu: Option<&str>) -> Value {
    let me = user_id();
    let mut etat = vec![
        state("m.room.create", "", OTHER, "$creation", json!({ "creator": OTHER, "room_version": "10" })),
        state(
            "m.room.member",
            OTHER,
            OTHER,
            "$arrivee-autre",
            json!({ "membership": "join", "displayname": "Camille Autre" }),
        ),
        state("m.room.member", &me, &me, "$arrivee-moi", json!({ "membership": "join" })),
    ];
    if let Some(rule) = rule {
        etat.push(state("im.vector.room.access_rules", "", OTHER, "$acces", json!({ "rule": rule })));
    }
    let position: Vec<Value> =
        lu.map(|event| json!({ "type": "m.fully_read", "content": { "event_id": event } })).into_iter().collect();
    json!({
        "state": { "events": etat },
        "timeline": { "events": messages, "limited": false, "prev_batch": "p0" },
        "unread_notifications": { "notification_count": 0, "highlight_count": 0 },
        "ephemeral": { "events": [] },
        "account_data": { "events": position },
    })
}

fn evenement(kind: &str, id: &str, ts: u64, content: Value) -> Value {
    json!({ "type": kind, "sender": OTHER, "event_id": id, "origin_server_ts": ts, "content": content })
}

fn dans_le_fil(id: &str, ts: u64, racine: &str, body: &str) -> Value {
    evenement(
        "m.room.message",
        id,
        ts,
        json!({
            "msgtype": "m.text", "body": body,
            "m.relates_to": { "rel_type": "m.thread", "event_id": racine, "is_falling_back": true, "m.in_reply_to": { "event_id": racine } },
        }),
    )
}

/// La conversation de démonstration : deux messages lus, puis tout ce que le
/// lecteur doit savoir traiter.
fn conversation() -> Vec<Value> {
    let me = user_id();
    let mut supprime = message(OTHER, "$supprime", a(6), "Texte retiré par son auteur");
    supprime["unsigned"] = json!({ "redacted_because": evenement("m.room.redaction", "$suppression", a(7), json!({ "redacts": "$supprime" })) });
    supprime["content"] = json!({});
    vec![
        message(OTHER, "$ancien", a(0) - 10 * MINUTE, "Fil ouvert la veille"),
        message(OTHER, "$lu", a(0), "Message déjà lu"),
        message(OTHER, "$premier", a(1), "Premier message nouveau"),
        message(&me, "$mien", a(2), "Ma réponse"),
        evenement(
            "m.room.message",
            "$piece",
            a(3),
            json!({ "msgtype": "m.file", "body": "rapport-confidentiel.pdf", "url": "mxc://localhost/piece", "info": { "size": 1200 } }),
        ),
        message(OTHER, "$corrige", a(4), "Texte avant correction"),
        evenement(
            "m.room.message",
            "$correction",
            a(5),
            json!({
                "msgtype": "m.text", "body": "* Texte après correction",
                "m.new_content": { "msgtype": "m.text", "body": "Texte après correction" },
                "m.relates_to": { "rel_type": "m.replace", "event_id": "$corrige" },
            }),
        ),
        supprime,
        dans_le_fil("$reponse", a(8), "$premier", "Réponse dans le fil du jour"),
        dans_le_fil("$suite", a(9), "$ancien", "Suite du fil de la veille"),
        evenement(
            "m.reaction",
            "$reaction",
            a(10),
            json!({ "m.relates_to": { "rel_type": "m.annotation", "event_id": "$premier", "key": "👍" } }),
        ),
    ]
}

async fn synchroniser(bench: &Bench, server: &MatrixMockServer, salons: Value) {
    sync(bench, server, json!({ "next_batch": "s1", "rooms": { "join": salons } })).await;
}

/// Ce que le lecteur rend d'un salon : tout ce qui suit la position lue, fils
/// compris, avec le dernier texte des messages modifiés et sans les supprimés.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_non_lus_d_un_salon_avec_fils_modifications_et_reactions() {
    const ROOM: &str = "!demonstration:localhost";
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    synchroniser(&bench, &server, json!({ ROOM: salon(Some("restricted"), conversation(), Some("$lu")) })).await;

    let salon = bench.service.salon_ia(ROOM).await.unwrap();
    assert_eq!(salon, Salon { direct: false, externes: Some(false), chiffre: false });

    let source = bench.service.non_lus_ia(ROOM, 300, DECALAGE).await.unwrap();
    let ids: Vec<&str> = source.messages.iter().filter_map(|m| m.id.as_deref()).collect();
    assert_eq!(ids, ["$premier", "$mien", "$piece", "$corrige", "$reponse", "$suite"], "{source:#?}");
    assert!(!source.incomplet);
    assert_eq!(source.supprimes, 1);
    let de = |id: &str| source.messages.iter().find(|m| m.id.as_deref() == Some(id)).unwrap();

    let premier = de("$premier");
    assert_eq!((premier.texte.as_str(), premier.le.as_str()), ("Premier message nouveau", "2026-12-15T10:01"));
    assert_eq!((premier.auteur.as_str(), premier.nom.as_str(), premier.lecteur), (OTHER, "Camille Autre", false));
    assert_eq!(premier.reactions, [("👍".to_owned(), 1)]);
    assert!(de("$mien").lecteur);
    // Sans légende, le nom du fichier ne fait pas le texte.
    assert_eq!((de("$piece").texte.as_str(), de("$piece").piece), ("", true));
    assert_eq!((de("$corrige").texte.as_str(), de("$corrige").modifie), ("Texte après correction", true));
    assert_eq!(de("$reponse").fil.as_deref(), Some("$premier"));
    assert_eq!(de("$suite").fil.as_deref(), Some("$ancien"));
    assert!(source.messages.iter().all(|m| m.texte != "Message déjà lu" && !m.texte.contains("retiré")));
    assert_eq!(source.personnes, [(OTHER.to_owned(), "Camille Autre".to_owned())]);
}

/// Tout est lu : rien à résumer. Position inconnue du salon, ou plus ancienne
/// que ce qui se charge : le lecteur le dit au lieu de deviner.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rien_a_lire_ou_position_de_lecture_introuvable() {
    const LU: &str = "!tout-lu:localhost";
    const SANS_POSITION: &str = "!sans-position:localhost";
    const ANCIENNE: &str = "!position-ancienne:localhost";
    const A_MOI: &str = "!que-les-miens:localhost";
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    let me = user_id();
    let trois =
        |prefixe: &str| (1..=3).map(|n| message(OTHER, &format!("${prefixe}{n}"), a(n), "Message")).collect::<Vec<_>>();
    synchroniser(
        &bench,
        &server,
        json!({
            LU: salon(Some("restricted"), trois("l"), Some("$l3")),
            SANS_POSITION: salon(Some("restricted"), trois("s"), None),
            ANCIENNE: salon(Some("restricted"), trois("a"), Some("$bien-plus-ancien")),
            A_MOI: salon(
                Some("restricted"),
                vec![message(OTHER, "$m1", a(1), "Lu"), message(&me, "$m2", a(2), "Le mien")],
                Some("$m1"),
            ),
        }),
    )
    .await;

    let lu = bench.service.non_lus_ia(LU, 300, DECALAGE).await.unwrap();
    assert!(lu.messages.is_empty() && !lu.incomplet, "{lu:#?}");
    let sans = bench.service.non_lus_ia(SANS_POSITION, 300, DECALAGE).await.unwrap();
    assert!(sans.messages.is_empty() && sans.incomplet, "{sans:#?}");
    // L'historique plus ancien ne se charge pas (le faux serveur ne le sert
    // pas) : les messages connus sont rendus, marqués incomplets.
    let ancienne = bench.service.non_lus_ia(ANCIENNE, 300, DECALAGE).await.unwrap();
    assert_eq!((ancienne.messages.len(), ancienne.incomplet), (3, true), "{ancienne:#?}");
    // Rien que ses propres messages depuis la dernière lecture : rien à rattraper.
    let a_moi = bench.service.non_lus_ia(A_MOI, 300, DECALAGE).await.unwrap();
    assert!(a_moi.messages.is_empty(), "{a_moi:#?}");
}

/// Faux trousseau du modèle : rend une clé fictive, et compte les lectures.
#[derive(Default)]
struct FauxTrousseau(AtomicUsize);

impl Cles for FauxTrousseau {
    fn cle(&self, _fournisseur: &Fournisseur) -> Result<Option<String>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Some("cle-fictive-des-essais".to_owned()))
    }
}

/// Le faux modèle : un second faux serveur, qui répond au fil de l'eau.
async fn faux_modele() -> MockServer {
    let serveur = MockServer::start().await;
    let json = json!({ "choices": [{ "index": 0, "delta": { "content": "Résumé de démonstration." } }] });
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(format!("data: {json}\n\ndata: [DONE]\n\n"), "text/event-stream"),
        )
        .mount(&serveur)
        .await;
    serveur
}

fn prete() -> SessionState {
    SessionState::Ready {
        user_id: user_id(),
        display_name: "Agent".into(),
        avatar: None,
        verified: true,
        keys_missing: false,
    }
}

async fn resumer(modele: &MockServer, acces: &Acces<'_>, salon: &str) -> (Result<()>, String) {
    let mut recu = String::new();
    let base = format!("{}/v1", modele.uri());
    let resultat = resumer_vers(acces, salon, Some(&base), |avance| {
        if let Avance::Texte(texte) = avance {
            recu.push_str(texte);
        }
    })
    .await;
    (resultat, recu)
}

fn refus(resultat: &Result<()>) -> Option<Refus> {
    resultat.as_ref().err().and_then(|e| e.downcast_ref::<Refus>()).copied()
}

/// La garde par-dessus le lecteur. Avec la constante de l'app, une session
/// ouverte ne laisse rien partir, et le salon n'est même pas lu. Ouverte à la
/// main, pour l'essai : le salon de démonstration se résume, et ce qui part
/// est nettoyé comme en mode démo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn derriere_la_garde_les_salons_restent_fermes_tant_que_la_constante_est_fausse() {
    const ROOM: &str = "!demonstration:localhost";
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    synchroniser(&bench, &server, json!({ ROOM: salon(Some("restricted"), conversation(), Some("$lu")) })).await;
    let modele = faux_modele().await;
    let (session, cles) = (prete(), FauxTrousseau::default());
    let reglages = Reglages { active: true, ..Reglages::default() };
    let acces = |reels| Acces {
        essai: true,
        reels,
        session: &session,
        reglages: &reglages,
        cles: &cles,
        salons: Some(bench.service.as_ref()),
        limites: Limites::default(),
        decalage: DECALAGE,
        journal: None,
    };

    // L'app : la constante est fausse, la session ouverte est refusée.
    let (resultat, recu) = resumer(&modele, &acces(MESSAGES_REELS), ROOM).await;
    assert_eq!(refus(&resultat), Some(Refus::SessionOuverte));
    assert_eq!(recu, "");
    assert!(modele.received_requests().await.unwrap().is_empty(), "un message réel est parti");
    assert_eq!(cles.0.load(Ordering::SeqCst), 0);

    // L'essai : ouverte à la main, la lecture du salon de démonstration passe.
    let (resultat, recu) = resumer(&modele, &acces(true), ROOM).await;
    resultat.unwrap();
    assert_eq!(recu, "Résumé de démonstration.");
    let requetes = modele.received_requests().await.unwrap();
    assert_eq!(requetes.len(), 1);
    let corps: Value = serde_json::from_slice(&requetes[0].body).unwrap();
    let texte = corps["messages"][1]["content"].as_str().unwrap();
    assert!(texte.starts_with("Messages non lus (6), du mar. 15/12 10:01 au mar. 15/12 10:09."), "{texte}");
    for attendu in [
        "[mar. 15/12 10:01] Camille\u{a0}: Premier message nouveau [réactions\u{a0}: 👍 1]",
        "[mar. 15/12 10:02] @vous\u{a0}: Ma réponse",
        "[mar. 15/12 10:03] Camille\u{a0}:  [pièce jointe non transmise]",
        "[mar. 15/12 10:04] Camille\u{a0}: Texte après correction [modifié]",
        "[mar. 15/12 10:08] Camille, dans le fil ouvert par Camille à 10:01\u{a0}: Réponse dans le fil du jour",
        "[mar. 15/12 10:09] Camille, dans un fil plus ancien\u{a0}: Suite du fil de la veille",
    ] {
        assert!(texte.contains(attendu), "« {attendu} » absent de :\n{texte}");
    }
    // Ni message lu, ni texte supprimé ou remplacé, ni nom de fichier, ni
    // identifiant, ni nom de famille.
    for interdit in
        ["déjà lu", "veille\n", "retiré", "avant correction", "rapport-confidentiel", "localhost", "Autre", "$premier"]
    {
        assert!(!texte.contains(interdit), "« {interdit} » dans ce qui part :\n{texte}");
    }
}

/// Les exclusions valent pour un vrai salon : sans règle d'accès connue,
/// ouvert à des externes, ou en message direct, rien n'est lu ni envoyé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_exclusions_valent_pour_les_salons() {
    const SANS_REGLE: &str = "!sans-regle:localhost";
    const EXTERNES: &str = "!externes:localhost";
    const DIRECT: &str = "!direct:localhost";
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    let nouveaux = || vec![message(OTHER, "$lu", a(0), "Lu"), message(OTHER, "$nouveau", a(1), "Nouveau")];
    sync(
        &bench,
        &server,
        json!({
            "next_batch": "s1",
            "account_data": { "events": [{ "type": "m.direct", "content": { OTHER: [DIRECT] } }] },
            "rooms": { "join": {
                SANS_REGLE: salon(None, nouveaux(), Some("$lu")),
                EXTERNES: salon(Some("unrestricted"), nouveaux(), Some("$lu")),
                DIRECT: salon(Some("restricted"), nouveaux(), Some("$lu")),
            } },
        }),
    )
    .await;
    let modele = faux_modele().await;
    let (session, cles) = (prete(), FauxTrousseau::default());
    let reglages = Reglages { active: true, ..Reglages::default() };
    let acces = Acces {
        essai: true,
        reels: true,
        session: &session,
        reglages: &reglages,
        cles: &cles,
        salons: Some(bench.service.as_ref()),
        limites: Limites::default(),
        decalage: DECALAGE,
        journal: None,
    };
    for (salon, attendu) in
        [(SANS_REGLE, Refus::AccesInconnu), (EXTERNES, Refus::OuvertAuxExternes), (DIRECT, Refus::MessageDirect)]
    {
        assert_eq!(refus(&resumer(&modele, &acces, salon).await.0), Some(attendu), "{salon}");
    }
    assert!(modele.received_requests().await.unwrap().is_empty());
    assert_eq!(cles.0.load(Ordering::SeqCst), 0);
}

/// À la fin de la session, rien du résumé ne reste : ni réglages, ni salons
/// autorisés, ni journal des envois, ni clé d'API dans le trousseau.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_la_deconnexion_reglages_cle_et_journal_du_resume_sont_effaces() {
    let server = MatrixMockServer::new().await;
    let bench = open_session(&server).await;
    server.mock_logout().ok().mount().await;
    let dossier = bench.data_dir().to_owned();
    let regles = Reglages { active: true, salons_autorises: vec!["!salon:localhost".into()], ..Reglages::default() };
    regles.ecrire(&dossier).unwrap();
    let ligne = journal::Ligne {
        id: 1,
        salon: "!salon:localhost".into(),
        fournisseur: "Scaleway".into(),
        hote: "api.scaleway.ai".into(),
        modele: "modele".into(),
        messages: 3,
        caracteres: 120,
        demandes: 1,
        issue: "ok".into(),
        duree_ms: Some(900),
        erreur: None,
    };
    journal::ouvrir(&dossier, &ligne).unwrap();
    assert_eq!((Reglages::lire(&dossier), journal::lire(&dossier).len()), (regles, 1));
    assert!(bench.secrets_cleared().is_empty());

    bench.service.clone().logout().await.unwrap();

    assert!(!dossier.join("ia.json").exists() && !dossier.join("ia-envois.jsonl").exists());
    assert_eq!(Reglages::lire(&dossier), Reglages::default());
    assert!(journal::lire(&dossier).is_empty());
    // La clé de chaque fournisseur qui en demande une.
    assert_eq!(bench.secrets_cleared(), ["ia-scaleway"]);
}
