//! Essais de l'onglet d'appel (`appel.rs`), sans fenêtre ni réseau : ce que sa
//! déclaration ouvre, où vont les messages de la page, et comment l'appel finit.

use super::*;
use crate::coque::{
    commandes,
    declaration::Form,
    registre,
    regles::{Asked, Rules},
};
use crate::matrix::appel::essais as banc;

/// Les actions que le pilote du SDK connaît (`FromWidgetRequest`, dans
/// `matrix-sdk/src/widget/machine/from_widget.rs`). Il refuse les autres.
const DRIVER_ACTIONS: &[&str] = &[
    "supported_api_versions",
    "content_loaded",
    "get_openid",
    "org.matrix.msc2876.read_events",
    "send_event",
    "send_to_device",
    "org.matrix.msc4157.update_delayed_event",
    "org.matrix.msc4039.download_file",
    "org.matrix.msc4515.get_rtc_transports",
    "org.matrix.msc4533.rtc_livekit_get_token",
    "org.matrix.msc4533.rtc_livekit_delegate_delayed_leave",
];

fn rules() -> Rules {
    let hosts = hosts(&token_service("https://jetons.exemple.fr").unwrap(), "wss://appels.exemple.fr").unwrap();
    let files = ecran::files("https://jetons.exemple.fr");
    Rules::new(&CALL_TAB, hosts, Some(std::path::PathBuf::from("/absent")), files).unwrap()
}

fn request(action: &str, data: Value) -> Value {
    json!({ "api": "fromWidget", "widgetId": "w", "requestId": "r1", "action": action, "data": data })
}

/// Une présence écrite par la page.
fn seat(request: &str, enters: bool) -> Presence {
    Presence { request: request.into(), key: Some("cle".into()), enters }
}

// ------------------------------------------------------ rien n'est allumé

/// Tout est éteint : l'onglet d'appel n'est pas au registre, donc sans case ni
/// menu, et aucune commande n'y mène. L'interface changera cet essai.
#[test]
fn l_onglet_d_appel_est_eteint() {
    assert!(registre::all().iter().all(|(integration, _)| integration.key != CALL_TAB.key));
    let lib = include_str!("../lib.rs");
    assert!(commandes::commands(lib).iter().all(|name| !name.contains("appel")));
    assert!(!lib.contains("appel::"));
}

// ------------------------------------------------------ ce que la page reçoit

/// La déclaration est complète, et n'ouvre que ce qu'elle dit : le micro et la
/// caméra, rien d'autre ; aucune donnée gardée.
#[test]
fn la_declaration_n_ouvre_que_le_necessaire() {
    let tab = CALL_TAB;
    assert_eq!(tab.faults(), Vec::<String>::new());
    assert_eq!(tab.origin_in(Form::Scheme), "alpaga-appel://localhost");
    assert_eq!(tab.messages, ["widget", "refus"]);
    assert_eq!(tab.profile, None);
    assert_eq!(tab.longest_message, 256 * 1024);
    assert!(!tab.own_code && !tab.pinnable && !tab.opens_alone && !tab.fullscreen && tab.empty.actions.is_empty());
    assert!(tab.closing <= std::time::Duration::from_secs(2));

    let rules = rules();
    assert!(rules.permission(Asked::Microphone) && rules.permission(Asked::Camera));
    assert!(!rules.permission(Asked::Other));
    assert!(rules.features().contains("display-capture=()"));
    // Avec ses serveurs, elle garde WebRTC ; et le micro, la caméra.
    assert!(rules.has_network() && rules.media_devices());
    for elsewhere in ["https://exemple.org/", "tauri://localhost/", "ipc://localhost/session_state"] {
        assert!(!rules.navigation(elsewhere) && !rules.new_window(elsewhere) && !rules.download(elsewhere));
    }
}

/// Le réseau de la page : le service de jetons, le serveur vidéo sous ses deux
/// schémas, et rien d'autre.
#[test]
fn le_reseau_de_la_page_se_limite_aux_serveurs_lus() {
    let policy = rules().csp(Some("abc"));
    let connect = policy.split("; ").find_map(|directive| directive.strip_prefix("connect-src ")).unwrap();
    assert_eq!(
        connect,
        "'self' data: blob: https://jetons.exemple.fr wss://appels.exemple.fr https://appels.exemple.fr"
    );
    // Le serveur vidéo donné en `https` ouvre les deux mêmes adresses.
    let service = token_service("https://jetons.exemple.fr/").unwrap();
    assert_eq!(hosts(&service, "https://appels.exemple.fr/rtc?x=1"), hosts(&service, "wss://appels.exemple.fr"));
}

/// Une adresse illisible, ou hors du moule : pas de serveurs, donc pas d'onglet.
/// Jamais de repli sur un réseau ouvert, et l'erreur ne répète pas l'adresse.
#[test]
fn sans_adresse_lisible_pas_d_onglet() {
    for address in [
        "",
        "wss://jetons.exemple.fr",
        "http://jetons.exemple.fr",
        "https://moi:secret@jetons.exemple.fr",
        "https://jetons.exemple.fr:8443",
        "https://127.0.0.1",
    ] {
        let refused = token_service(address).unwrap_err();
        assert!(refused.contains("l’appel ne s’ouvre pas") && !refused.contains("secret"), "{address}");
    }
    let service = token_service("https://jetons.exemple.fr").unwrap();
    for address in [
        "",
        "ws://appels.exemple.fr",
        "wss://appels.exemple.fr:7880",
        "wss://moi:secret@appels.exemple.fr",
        "wss://10.0.0.1",
        "appels.exemple.fr",
    ] {
        let refused = hosts(&service, address).unwrap_err();
        assert!(refused.contains("l’appel ne s’ouvre pas") && !refused.contains("secret"), "{address}");
    }
}

/// La configuration d'Element Call : le service de jetons, et rien d'autre.
#[test]
fn la_configuration_ne_donne_que_le_service_de_jetons() {
    let files = ecran::files("https://jetons.exemple.fr");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].body, br#"{"livekit":{"livekit_service_url":"https://jetons.exemple.fr"}}"#);
}

/// Le serveur d'appel ne se lit que sur « Rejoindre », après le réglage et le
/// contrôle des fichiers : une seule demande dans tout l'onglet.
#[test]
fn seul_rejoindre_lit_le_serveur_d_appel() {
    let source = include_str!("../appel.rs");
    assert_eq!(source.matches(".call_server(").count(), 1);
    let join = source.split("pub async fn join(").nth(1).unwrap().split("\n}\n").next().unwrap();
    let steps = [
        "HERE",
        "reglage::current(&app).require(",
        "index.html",
        ".call_token_service(",
        ".call_elsewhere(",
        ".call_server(",
        ".element_call(",
        "coque::open(",
    ];
    let places: Vec<usize> = steps.iter().map(|step| join.find(step).unwrap_or_else(|| panic!("{step}"))).collect();
    assert!(places.is_sorted(), "{places:?}");
}

// ------------------------------------------------------ où vont ses messages

/// Un message va à l'app, au pilote, ou nulle part.
#[test]
fn un_message_va_a_l_app_au_pilote_ou_nulle_part() {
    let heard = |action, data| match route("w", &request(action, data)) {
        Route::App { fact, .. } => fact,
        other => panic!("{action}\u{a0}: {other:?}"),
    };
    assert_eq!(heard("io.element.join", json!({})), Some(Fact::Joined));
    assert_eq!(heard(ecran::HANGUP, json!({})), Some(Fact::Left));
    assert_eq!(heard("io.element.close", json!({})), Some(Fact::Done));
    assert_eq!(heard("io.element.device_mute", json!({ "audio_enabled": false })), Some(Fact::Microphone(false)));
    assert_eq!(heard("io.element.device_mute", json!({})), None);
    assert_eq!(heard("set_always_on_screen", json!({ "value": true })), None);

    assert_eq!(route("w", &request("get_openid", json!({}))), Route::Driver(Written::Other));
    let mut reply = json!({ "api": "toWidget", "widgetId": "w", "requestId": HANGUP_REQUEST, "action": ecran::HANGUP, "response": {} });
    assert_eq!(route("w", &reply), Route::HungUp);
    reply["requestId"] = json!("pilote-1");
    assert_eq!(route("w", &reply), Route::Driver(Written::Other));

    // Un autre widget, un message qui n'est pas de la page, un message incomplet.
    assert_eq!(route("autre", &request("io.element.join", json!({}))), Route::Dropped);
    let mut echo = request("send_event", json!({}));
    echo["response"] = json!({});
    assert_eq!(route("w", &echo), Route::Dropped);
    assert_eq!(route("w", &json!({ "widgetId": "w", "action": "io.element.join" })), Route::Dropped);
}

/// Toutes les commandes du moteur, présentées au canal de l'onglet d'appel : zéro
/// acceptée. La liste est lue dans `lib.rs` : une commande ajoutée demain est
/// essayée sans rien toucher ici.
#[test]
fn aucune_commande_du_moteur_ne_passe_par_le_canal_de_l_appel() {
    let commands = commandes::commands(include_str!("../lib.rs"));
    assert!(commands.len() >= 100 && commands.contains(&"send_message"), "{} commandes", commands.len());
    let rules = rules();
    let page = &format!("{}/index.html#?roomId=x", CALL_TAB.origin());
    for name in &commands {
        // À son nom, ou à la façon de Tauri, nue ou glissée dans un message.
        for body in [
            json!({ "genre": name, "rang": 0, "contenu": "{}" }),
            json!({ "genre": "commande", "rang": 0, "contenu": name }),
            json!({ "cmd": name, "callback": 1, "error": 2, "payload": {} }),
            json!({ "genre": "widget", "rang": 0, "contenu": "{}", "cmd": name }),
            json!({ "genre": "widget", "rang": 0, "contenu": { "cmd": name } }),
            json!([name]),
            json!(name),
        ] {
            assert_eq!(rules.message(page, &body.to_string()), None, "{name}\u{a0}: {body}");
        }
        // Dans un message bien formé, c'est un texte de l'API des widgets : au mieux il
        // va au pilote, qui ne connaît pas ce nom.
        let action = route("w", &request(name, json!({})));
        assert_eq!(action, Route::Driver(Written::Other), "{name}");
        assert!(!DRIVER_ACTIONS.contains(name), "{name} est aussi une action de widget");
    }
}

/// Les messages de la page arrivent au pilote dans l'ordre de leur numéro ; un
/// message perdu ne bloque pas les suivants, un message rejoué est ignoré.
#[test]
fn les_messages_de_la_page_restent_dans_l_ordre() {
    let mut order = Order::default();
    assert_eq!(order.push(1, "b".into()), Vec::<String>::new());
    assert_eq!(order.push(0, "a".into()), ["a", "b"]);
    assert_eq!(order.push(0, "a".into()), Vec::<String>::new());
    // Le 2 n'arrive jamais.
    let late: Vec<String> = (3..=35).flat_map(|rank| order.push(rank, rank.to_string())).collect();
    assert_eq!(late, (3..=35).map(|rank| rank.to_string()).collect::<Vec<_>>());
}

// ------------------------------------------------------ on rejoint, on ne lance pas

/// L'appel s'est fini pendant que la page attendait : la présence qu'elle écrirait
/// lancerait un autre appel, elle ne part pas. Entré dans l'appel, on peut y rester
/// seul ; sorti, il faut de nouveau un appel en cours.
#[test]
fn la_page_ne_lance_jamais_un_appel() {
    let mut progress = Progress::default();
    assert!(!progress.writes(&seat("r1", true), false));
    assert!(progress.seats.is_empty());

    assert!(progress.writes(&seat("r2", true), true));
    assert!(progress.writes(&seat("r3", true), false), "resté seul, il redit sa présence");
    assert!(progress.writes(&seat("r4", false), false));
    progress.answered("r4", true);
    assert!(!progress.writes(&seat("r5", true), false));
    // Sous la nouvelle forme, sans clé d'état, la règle est la même.
    assert!(!progress.writes(&Presence { request: "r6".into(), key: None, enters: true }, false));
}

/// Ce qui compte comme une présence : l'écriture elle-même, pas un départ programmé.
#[test]
fn ce_qui_est_une_presence_d_appel() {
    let write = |data| presence(&request("send_event", data));
    let own = |enters| Some(Presence { request: "r1".into(), key: Some("cle".into()), enters });
    assert_eq!(
        write(json!({ "type": CALL_MEMBER, "state_key": "cle", "content": { "application": "m.call" } })),
        own(true)
    );
    assert_eq!(write(json!({ "type": CALL_MEMBER, "state_key": "cle", "content": {} })), own(false));
    assert_eq!(write(json!({ "type": CALL_MEMBER, "state_key": "cle", "content": {}, "delay": 8000 })), None);
    // Une présence programmée lancerait aussi un appel.
    let later = json!({ "type": CALL_MEMBER, "state_key": "cle", "content": { "a": 1 }, "delay": 8000 });
    assert_eq!(write(later), own(true));
    assert!(write(json!({ "type": "m.rtc.member", "content": { "a": 1 } })).unwrap().key.is_none());
    assert_eq!(write(json!({ "type": "m.reaction", "content": { "a": 1 } })), None);
    assert_eq!(presence(&request("send_to_device", json!({ "type": CALL_MEMBER, "content": { "a": 1 } }))), None);
}

// ------------------------------------------------------ ce que la page supprime

/// Le chemin d'une demande de la page, de sa lecture à la décision.
fn gate(progress: &mut Progress, message: &Value) -> Gate {
    match route("w", message) {
        Route::Driver(written) => progress.gate(written, true),
        other => panic!("{other:?}"),
    }
}

fn redaction(target: &str) -> Value {
    json!({ "type": "m.room.redaction", "content": { "redacts": target } })
}

/// La page ne supprime que ce qu'elle a envoyé pendant cet appel : sa main levée. Un
/// message du salon, lui, reste.
#[test]
fn la_page_ne_supprime_que_ses_propres_envois() {
    let mut progress = Progress::default();
    progress.sent.insert("$main".into());
    assert_eq!(gate(&mut progress, &request("send_event", redaction("$main"))), Gate::Send);
    // Element Call nomme aussi le salon.
    let mut named = redaction("$main");
    named["room_id"] = json!("!salon:exemple.org");
    assert_eq!(gate(&mut progress, &request("send_event", named)), Gate::Send);
    for target in ["$message", "", "$main "] {
        let refused = gate(&mut progress, &request("send_event", redaction(target)));
        assert!(matches!(refused, Gate::Refuse(_)), "{target}");
    }
}

/// Une suppression qui n'a pas la forme simple est refusée, même si elle vise la main
/// levée : le pilote pourrait y lire autre chose, ou ne pas tenir compte du délai.
#[test]
fn une_suppression_d_une_autre_forme_est_refusee() {
    let mut progress = Progress::default();
    progress.sent.insert("$main".into());
    let with = |name: &str, value: Value| {
        let mut data = redaction("$main");
        data[name] = value;
        data
    };
    for data in [
        with("redacts", json!("$main")),
        with("redacts", json!("$message")),
        with("delay", json!(8000)),
        with("state_key", json!("")),
        with("sticky_duration_ms", json!(1000)),
        with("inconnu", json!(true)),
        json!({ "type": "m.room.redaction", "redacts": "$main", "content": {} }),
        json!({ "type": "m.room.redaction", "content": { "redacts": ["$main"] } }),
        json!({ "type": "m.room.redaction", "content": "$main" }),
        json!({ "type": "m.room.redaction" }),
        // Le pilote lit aussi un tableau à la place de l'objet.
        json!(["m.room.redaction", null, { "redacts": "$main" }, null]),
        json!({ "content": { "redacts": "$main" } }),
        json!(null),
    ] {
        let refused = gate(&mut progress, &request("send_event", data.clone()));
        assert!(matches!(refused, Gate::Refuse(_)), "{data}");
    }
    // Un champ vide ne change rien pour le pilote.
    assert_eq!(gate(&mut progress, &request("send_event", with("delay", Value::Null))), Gate::Send);
}

/// La même règle ferme « on ne lance pas » à un envoi en tableau.
#[test]
fn une_presence_en_tableau_ne_part_pas() {
    let data = json!([CALL_MEMBER, "cle", { "application": "m.call" }, null]);
    assert!(matches!(Progress::default().gate(written(&request("send_event", data)), false), Gate::Refuse(_)));
}

/// Un envoi de la page est retenu sur la réponse du pilote, et elle seule.
#[test]
fn seule_la_reponse_du_pilote_dit_ce_que_la_page_a_envoye() {
    let answer = |action, data, response: Value| {
        let mut message = request(action, data);
        message["response"] = response;
        sent(&message)
    };
    let id = || json!({ "event_id": "$main" });
    let reaction = || json!({ "type": "m.reaction", "content": {} });
    assert_eq!(answer("send_event", reaction(), id()).as_deref(), Some("$main"));
    assert_eq!(answer("send_event", reaction(), refusal("non")), None);
    assert_eq!(answer("send_event", reaction(), json!({ "delay_id": "d", "event_id": null })), None);
    assert_eq!(answer("org.matrix.msc2876.read_events", reaction(), id()), None);
    assert_eq!(answer("send_event", redaction("$autre"), id()), None);
    assert_eq!(answer("send_event", json!({ "type": CALL_MEMBER, "state_key": "cle", "content": {} }), id()), None);
}

/// Avec le vrai pilote du SDK, qui a reçu le droit de supprimer. Lever puis baisser la
/// main passe ; supprimer un message d'un autre, sous toutes les formes, ne part pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_pilote_ne_recoit_que_la_suppression_de_la_main_levee() {
    let (server, mut page) = banc::page_in_call(&[
        "org.matrix.msc2762.send.event:m.reaction",
        "org.matrix.msc2762.send.event:m.room.redaction",
        "org.matrix.msc4157.send.delayed_event",
    ])
    .await;
    let mut progress = Progress::default();

    // Le chemin de `from_page` et de `from_driver`, sans fenêtre.
    async fn ask(page: &mut banc::FakePage, progress: &mut Progress, data: Value) -> Result<Value, &'static str> {
        let message = json!({
            "api": "fromWidget", "widgetId": page.widget_id, "requestId": "r", "action": "send_event", "data": data,
        });
        let Route::Driver(written) = route(&page.widget_id, &message) else { panic!("{message}") };
        match progress.gate(written, true) {
            Gate::Send => {
                let response = page.ask("send_event", data.clone()).await;
                let mut answer = message;
                answer["response"] = response.clone();
                progress.sent.extend(sent(&answer));
                Ok(response)
            }
            Gate::Refuse(why) => Err(why),
            Gate::Launches => panic!("une suppression ne lance rien"),
        }
    }

    // La main n'est pas encore levée.
    assert!(ask(&mut page, &mut progress, redaction(banc::SENT)).await.is_err());
    let hand = json!({ "type": "m.reaction", "content": { "m.relates_to": {
        "rel_type": "m.annotation", "event_id": "$presence", "key": "🖐️",
    } } });
    assert_eq!(ask(&mut page, &mut progress, hand).await.unwrap()["event_id"], banc::SENT);

    let mut later = redaction("$message");
    later["delay"] = json!(8000);
    for data in [redaction("$message"), later, json!(["m.room.redaction", null, { "redacts": "$message" }, null])] {
        assert!(ask(&mut page, &mut progress, data.clone()).await.is_err(), "{data}");
    }
    let lowered = ask(&mut page, &mut progress, redaction(banc::SENT)).await.unwrap();
    assert!(lowered.get("error").is_none(), "{lowered}");
    let removed = banc::written(&server, "/redact/").await;
    assert_eq!(removed.len(), 1, "{removed:?}");

    // La contre-épreuve : sans notre règle, le pilote supprimerait, même « plus tard »
    // et même en tableau.
    let mut later = redaction("$message");
    later["delay"] = json!(8000);
    for data in [later, json!(["m.room.redaction", null, { "redacts": "$message" }, null])] {
        let answer = page.ask("send_event", data.clone()).await;
        assert!(answer.get("error").is_none(), "{data}\u{a0}: {answer}");
    }
    assert_eq!(banc::written(&server, "/redact/").await.len(), 3);
}

// ------------------------------------------------------ fermer, c'est raccrocher

/// La page a répondu à « raccrocher » : l'onglet attend que le serveur ait accepté le
/// départ, puis se ferme, et la vue est détruite avec le micro et la caméra.
#[test]
fn raccrocher_attend_le_depart_du_salon() {
    let mut progress = Progress::default();
    progress.hear(Fact::Joined);
    progress.writes(&seat("r1", true), true);
    // La page peut répondre avant d'être partie.
    assert_eq!(progress.hear(Fact::HungUp), Next::Nothing);
    progress.writes(&seat("r2", false), true);
    assert_eq!(progress.answered("r1", true), Next::Nothing, "une entrée acceptée n'est pas un départ");
    assert_eq!(progress.answered("r2", true), Next::Close);
    assert!(progress.seats.is_empty());
}

/// Départ refusé par le serveur : la présence reste à retirer par le moteur, à la
/// fin du délai de la coque.
#[test]
fn un_depart_refuse_reste_a_faire() {
    let mut progress = Progress::default();
    progress.writes(&seat("r1", true), true);
    progress.writes(&seat("r2", false), true);
    progress.hear(Fact::HungUp);
    assert_eq!(progress.answered("r2", false), Next::Nothing);
    assert_eq!(progress.seats.iter().collect::<Vec<_>>(), ["cle"]);
}

/// Dans la salle d'attente, raccrocher ferme tout de suite ; et la page qui a fini
/// ferme toujours l'onglet, dans tous les états.
#[test]
fn la_page_qui_a_fini_ferme_l_onglet() {
    assert_eq!(Progress::default().hear(Fact::HungUp), Next::Close);
    for before in [None, Some(Fact::Joined), Some(Fact::Left)] {
        let mut progress = Progress::default();
        before.map(|fact| progress.hear(fact));
        assert_eq!(progress.hear(Fact::Done), Next::Close, "{before:?}");
    }
}

/// Ce que l'onglet dit de l'appel : la salle d'attente n'occupe pas, un appel rejoint
/// oui, un appel quitté non plus.
#[test]
fn ce_que_l_onglet_dit_de_l_appel() {
    let mut progress = Progress::default();
    let said = |progress: &Progress| {
        let Status { busy, detail, alert } = progress.describe();
        (busy, detail.unwrap(), alert)
    };
    progress.hear(Fact::Microphone(true));
    assert_eq!(progress.refused(), Next::Nothing, "avant d'entrer, personne n'est injoignable");
    assert_eq!(said(&progress), (false, "salle d’attente".into(), None));
    assert_eq!(progress.hear(Fact::Joined), Next::Tell);
    assert_eq!(said(&progress), (true, "en cours, micro ouvert".into(), None));
    progress.hear(Fact::Microphone(false));
    assert_eq!((progress.refused(), progress.refused()), (Next::Tell, Next::Nothing));
    let unreachable = "un participant injoignable";
    assert_eq!(said(&progress), (true, format!("en cours, micro coupé, {unreachable}"), Some(unreachable.into())));
    progress.hear(Fact::Left);
    assert_eq!(said(&progress), (false, "appel quitté".into(), None));
}

/// Un participant est injoignable quand la page se voit refuser un serveur, pas quand
/// elle essaie les protocoles de l'app. Du refus, il ne reste que le serveur.
#[test]
fn un_serveur_refuse_n_est_pas_un_protocole_de_l_app() {
    assert_eq!(
        server_refused("connect-src wss://autre.exemple.fr/rtc?access_token=secret").as_deref(),
        Some("wss://autre.exemple.fr")
    );
    for refusal in
        ["connect-src ipc", "connect-src ipc://localhost", "img-src https://exemple.fr", "", "https://exemple.fr"]
    {
        assert_eq!(server_refused(refusal), None, "{refusal}");
    }
}

/// Ce que l'interface recevra, sous ces noms-là.
#[test]
fn ce_que_rejoindre_repond() {
    let told = |joining: Joining| serde_json::to_value(joining).unwrap();
    assert_eq!(told(Joining::Ouvert), json!({ "suite": "ouvert" }));
    assert_eq!(told(Joining::DejaOuvert), json!({ "suite": "dejaOuvert" }));
    assert_eq!(told(Joining::AutreService { participants: 3 }), json!({ "suite": "autreService", "participants": 3 }));
}
