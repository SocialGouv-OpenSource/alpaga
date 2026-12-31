//! Essais de l'onglet d'appel (`appel.rs`), sans fenêtre ni réseau : ce que sa
//! déclaration ouvre, où vont les messages de la page, et comment l'appel finit.

use matrix_sdk::{
    ToDeviceMessage,
    deserialized_responses::{AlgorithmInfo, EncryptionInfo, VerificationLevel, VerificationState},
    ruma::{UserId, serde::Raw},
    test_utils::wiremock::{Mock, ResponseTemplate, matchers::path_regex},
};

use futures_util::StreamExt as _;

use super::*;
use crate::coque::{
    commandes,
    declaration::Form,
    registre,
    reglage::Settings,
    regles::{Asked, Rules},
};
use crate::matrix::appel::{Seen, arrivants::Arrivals, essais as banc};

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

/// En dessous du plancher ([`MACOS_MIN`]), comme hors du Mac, l'onglet n'est pas au registre :
/// ni case ni « Rejoindre », et le moteur refuse.
#[test]
fn en_dessous_du_plancher_de_macos_rien_n_est_propose() {
    assert!(!opens_on(None));
    assert!(!opens_on(Some(MACOS_MIN - 1)));
    assert!(opens_on(Some(MACOS_MIN)) && opens_on(Some(MACOS_MIN + 1)));
}

/// Éteint par défaut (ADR 0002) : l'onglet est réservé, au registre là où un appel se rejoint
/// seulement, et sans le réglage du poste il n'y a ni case ni appel.
#[test]
fn l_onglet_d_appel_est_eteint_par_defaut() {
    let registered = registre::all().into_iter().filter(|(one, _)| one.key == CALL_TAB.key).count();
    assert_eq!(registered, usize::from(here()));
    assert!(CALL_TAB.reserved && Settings::default().require(CALL_TAB.key).is_err());
    assert!(Settings::default().boxes([&CALL_TAB].into_iter()).is_empty());
}

/// Trois commandes mènent à l'appel, et une seule ouvre : elle passe par le réglage
/// ([`join`], `seul_rejoindre_lit_le_serveur_d_appel`).
#[test]
fn trois_commandes_menent_a_l_appel() {
    let calls: Vec<_> =
        commandes::commands(include_str!("../lib.rs")).into_iter().filter(|name| name.starts_with("call_")).collect();
    assert_eq!(calls, ["call_join", "call_hang_up", "call_current"]);
}

/// Ce que le chat lit du moteur.
#[test]
fn ce_que_le_chat_lit_de_l_appel() {
    let now = Current { room_id: "!salon:localhost".into(), joined: true };
    assert_eq!(serde_json::to_value(now).unwrap(), json!({ "roomId": "!salon:localhost", "joined": true }));
    assert_eq!(serde_json::to_value(Joining::SansService).unwrap(), json!({ "suite": "sansService" }));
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
    assert_eq!(connect, "'self' https://jetons.exemple.fr wss://appels.exemple.fr https://appels.exemple.fr");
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
        "wss://10.0.0.1", // gitleaks:allow : adresse privée inventée, que l'essai doit voir refusée
        "appels.exemple.fr",
    ] {
        let refused = hosts(&service, address).unwrap_err();
        assert!(refused.contains("l’appel ne s’ouvre pas") && !refused.contains("secret"), "{address}");
    }
}

/// La configuration de la page : le service de jetons, et rien d'autre.
#[test]
fn la_configuration_ne_donne_que_le_service_de_jetons() {
    let files = ecran::files("https://jetons.exemple.fr");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].body, br#"{"service":"https://jetons.exemple.fr"}"#);
}

/// Le serveur d'appel ne se lit que sur « Rejoindre », après le réglage et le
/// contrôle des fichiers : une seule demande dans tout l'onglet.
#[test]
fn seul_rejoindre_lit_le_serveur_d_appel() {
    let source = include_str!("../appel.rs");
    assert_eq!(source.matches(".call_server(").count(), 1);
    let join = source.split("pub async fn join(").nth(1).unwrap().split("\n}\n").next().unwrap();
    let steps = [
        "here()",
        "reglage::current(&app).require(",
        "index.html",
        ".call_token_service(",
        ".call_elsewhere(",
        ".call_server(",
        ".call_page(",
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
    assert_eq!(heard("fr.gouv.social.alpaga.entre", json!({})), Some(Fact::Joined));
    assert_eq!(heard("fr.gouv.social.alpaga.quitte", json!({})), Some(Fact::Left));
    let micro = "fr.gouv.social.alpaga.micro";
    assert_eq!(heard(micro, json!({ "ouvert": false })), Some(Fact::Microphone(false)));
    assert_eq!(heard(micro, json!({})), None);
    // Une action inconnue sous notre nom, ou d'un autre éditeur, va au pilote.
    for action in ["fr.gouv.social.alpaga.ouvre", "io.element.join"] {
        assert_eq!(route("w", &request(action, json!({}))), Route::Driver(Written::Other), "{action}");
    }

    assert_eq!(route("w", &request("get_openid", json!({}))), Route::Driver(Written::Other));
    let mut reply = json!({ "api": "toWidget", "widgetId": "w", "requestId": HANGUP_REQUEST, "action": ecran::HANGUP, "response": {} });
    assert_eq!(route("w", &reply), Route::HungUp);
    reply["requestId"] = json!("pilote-1");
    assert_eq!(route("w", &reply), Route::Driver(Written::Other));
    // La réponse à la présence que le moteur a remise lui-même : le pilote n'en sait rien.
    reply["requestId"] = json!(BACK_REQUEST);
    assert_eq!(route("w", &reply), Route::Dropped);
    // De même pour l'adhésion d'un participant.
    reply["requestId"] = json!(ARRIVAL_REQUEST);
    assert_eq!(route("w", &reply), Route::Dropped);

    // Un autre widget, un message qui n'est pas de la page, un message incomplet.
    assert_eq!(route("autre", &request("fr.gouv.social.alpaga.entre", json!({}))), Route::Dropped);
    let mut echo = request("send_event", json!({}));
    echo["response"] = json!({});
    assert_eq!(route("w", &echo), Route::Dropped);
    assert_eq!(route("w", &json!({ "widgetId": "w", "action": "fr.gouv.social.alpaga.entre" })), Route::Dropped);
}

/// Toutes les commandes du moteur, présentées au canal de l'onglet d'appel : zéro
/// acceptée. La liste est lue dans `lib.rs` : une commande ajoutée demain est
/// essayée sans rien toucher ici.
#[test]
fn aucune_commande_du_moteur_ne_passe_par_le_canal_de_l_appel() {
    let commands = commandes::commands(include_str!("../lib.rs"));
    assert!(commands.len() >= 100 && commands.contains(&"send_message"), "{} commandes", commands.len());
    let rules = rules();
    let page = &format!("{}/index.html#?salon=x", CALL_TAB.origin());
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

/// Ce que le serveur dit de l'appel. `others` : quelqu'un d'autre y est. `ours` : il
/// montre encore notre présence, sous la clé des essais. Sa réponse a des événements.
fn call(others: bool, ours: bool) -> CallNow {
    let ours = ours.then(|| "cle".to_owned()).into_iter().collect();
    CallNow { others, ours, seen: Seen { events: 1, ..Seen::default() } }
}

fn arrive(progress: &mut Progress, presence: &Presence, others: bool, ours: bool) -> bool {
    progress.writes(presence, &call(others, ours))
}

/// Un événement d'état ne disparaît pas, il se vide, et l'onglet ne s'ouvre que sur un
/// appel montré : une réponse sans aucun événement est une lecture ratée, dès la première
/// entrée, et l'entrée attend au lieu de fermer.
#[test]
fn une_reponse_sans_aucun_evenement_est_une_lecture_ratee() {
    let mut progress = Progress::default();
    let entry = || Written::Presence(seat("r1", true));
    assert_eq!(progress.gate(entry(), &CallNow::default()), Gate::Refuse(UNREAD));
    assert_eq!(progress.gate(entry(), &call(false, false)), Gate::Launches);
}

/// L'erreur que le pilote rend quand le serveur répond `status`.
fn http(status: u16) -> Value {
    json!({ "error": { "message": "non", "matrix_api_error": { "http_status": status, "response": {} } } })
}

/// La réponse du pilote à cette présence : la demande recopiée, et le résultat.
fn answer(progress: &mut Progress, presence: &Presence, accepted: bool) -> Next {
    let response = if accepted { json!({ "event_id": "$presence" }) } else { http(403) };
    heard(progress, presence, response)
}

fn heard(progress: &mut Progress, presence: &Presence, response: Value) -> Next {
    let content = if presence.enters { json!({ "application": "m.call" }) } else { json!({}) };
    let data = json!({ "type": CALL_MEMBER, "state_key": presence.key, "content": content });
    let mut message = request("send_event", data);
    message["requestId"] = json!(presence.request);
    message["response"] = response;
    progress.answered(&message)
}

/// Une entrée acceptée, l'appel étant en cours.
fn entered() -> Progress {
    let mut progress = Progress::default();
    assert!(arrive(&mut progress, &seat("r1", true), true, false));
    answer(&mut progress, &seat("r1", true), true);
    progress
}

/// Notre présence, portée à la page sous l'événement `event`, avec les messages du salon
/// ou avec son état.
fn carried(action: &str, event: &str) -> Value {
    let presence = json!({ "type": CALL_MEMBER, "state_key": "cle", "event_id": event });
    let data = if action == UPDATE_STATE { json!({ "state": [presence] }) } else { presence };
    json!({ "api": "toWidget", "action": action, "data": data })
}

/// Seul l'état du salon dit à la page qu'elle est entrée : une entrée acceptée reste à
/// lui remettre tant qu'elle ne l'y a pas reçue, que la réponse arrive avant ou après.
#[test]
fn une_entree_acceptee_reste_a_remettre_tant_que_l_etat_ne_l_a_pas_portee() {
    let presence = seat("r1", true);
    let mut progress = Progress::default();
    progress.awaits("r1".to_owned(), "cle".to_owned());
    assert_eq!(progress.missing(), None, "sans réponse, rien n'est accepté");
    progress.driver_says(&carried(SEND_EVENT, "$presence"));
    progress.driver_says(&carried(UPDATE_STATE, "$ancienne"));
    answer(&mut progress, &presence, true);
    assert_eq!(progress.missing(), Some(("cle".to_owned(), "$presence".to_owned())));
    progress.driver_says(&carried(UPDATE_STATE, "$presence"));
    assert_eq!(progress.missing(), None);

    // Portée par l'état avant la réponse.
    progress.awaits("r1".to_owned(), "cle".to_owned());
    progress.driver_says(&carried(UPDATE_STATE, "$presence"));
    answer(&mut progress, &presence, true);
    assert_eq!(progress.missing(), None);

    // Refusée : il n'y a rien à remettre.
    progress.awaits("r1".to_owned(), "cle".to_owned());
    answer(&mut progress, &presence, false);
    assert_eq!(progress.missing(), None);
}

/// L'appel s'est fini pendant que la page attendait : la présence qu'elle écrirait
/// lancerait un autre appel, elle ne part pas. Sorti, il faut de nouveau quelqu'un.
#[test]
fn la_page_ne_lance_jamais_un_appel() {
    let mut progress = Progress::default();
    assert!(!arrive(&mut progress, &seat("r1", true), false, false));
    assert!(progress.seats.is_empty());

    let mut progress = entered();
    // Un retrait part toujours.
    assert!(arrive(&mut progress, &seat("r2", false), false, false));
    answer(&mut progress, &seat("r2", false), true);
    assert!(!arrive(&mut progress, &seat("r3", true), false, false));
    // Sous la nouvelle forme, sans clé d'état, la règle est la même.
    assert!(!arrive(&mut entered(), &Presence { request: "r4".into(), key: None, enters: true }, false, false));
}

/// Le pilote refuse l'entrée : on n'est pas entré, rien ne permet de la redire.
#[test]
fn apres_une_entree_refusee_plus_rien_ne_part_sans_appel() {
    let mut progress = Progress::default();
    assert!(arrive(&mut progress, &seat("r1", true), true, false));
    answer(&mut progress, &seat("r1", true), false);
    assert!(progress.seats.is_empty(), "rien à retirer d'un salon où l'on n'est pas entré");
    assert!(!arrive(&mut progress, &seat("r2", true), false, false));
    assert!(!arrive(&mut progress, &seat("r3", true), false, true));
}

/// Deux entrées parties coup sur coup, la première refusée et la seconde acceptée : on
/// est entré, et la présence sera retirée à la fin.
#[test]
fn une_entree_acceptee_apres_un_refus_reste_a_retirer() {
    let mut progress = Progress::default();
    assert!(arrive(&mut progress, &seat("r1", true), true, false));
    assert!(arrive(&mut progress, &seat("r2", true), true, false));
    answer(&mut progress, &seat("r1", true), false);
    answer(&mut progress, &seat("r2", true), true);
    assert_eq!(progress.seats.iter().collect::<Vec<_>>(), ["cle"]);
}

/// Entré, un refus de redire la présence ne fait pas oublier qu'on y est.
#[test]
fn un_refus_en_cours_d_appel_garde_la_place() {
    let mut progress = entered();
    assert!(arrive(&mut progress, &seat("r2", true), false, true));
    answer(&mut progress, &seat("r2", true), false);
    assert_eq!(progress.seats.iter().collect::<Vec<_>>(), ["cle"]);
    assert!(arrive(&mut progress, &seat("r3", true), false, true));
}

/// Pendant une coupure, le serveur a exécuté le départ programmé, et tout le monde est
/// parti : revenir lancerait un appel.
#[test]
fn apres_un_depart_programme_la_rentree_dans_un_appel_vide_est_refusee() {
    assert!(!arrive(&mut entered(), &seat("r2", true), false, false));
}

/// La même coupure, l'appel continuant sans nous : on y revient.
#[test]
fn apres_un_depart_programme_la_rentree_passe_s_il_reste_quelqu_un() {
    assert!(arrive(&mut entered(), &seat("r2", true), true, false));
}

#[test]
fn restee_seule_la_page_redit_sa_presence() {
    assert!(arrive(&mut entered(), &seat("r2", true), false, true));
}

/// Notre présence, laissée là par un appel d'avant, ne fait pas à elle seule un appel
/// à rejoindre ; ni celle de cet appareil sous son autre clé.
#[test]
fn notre_seule_presence_ne_fait_pas_un_appel() {
    assert!(!arrive(&mut Progress::default(), &seat("r1", true), false, true));
    let other = Presence { request: "r2".into(), key: Some("autre-cle".into()), enters: true };
    assert!(!arrive(&mut entered(), &other, false, true));
}

/// Une entrée programmée partirait plus tard, l'appel peut-être fini.
#[test]
fn une_entree_programmee_ne_part_pas() {
    let later = json!({ "type": CALL_MEMBER, "state_key": "cle", "content": { "a": 1 }, "delay": 8000 });
    let written = written(&request("send_event", later));
    assert!(matches!(Progress::default().gate(written, &call(true, false)), Gate::Refuse(_)));
}

/// Un envoi en tableau cacherait une entrée : le pilote le lirait comme un objet.
#[test]
fn une_presence_en_tableau_ne_part_pas() {
    // Le pilote lirait aussi un départ programmé écrit autrement.
    for data in [json!(["depart-1", "send"]), json!({ "delay_id": 3, "action": "send" })] {
        assert_eq!(written(&request("org.matrix.msc4157.update_delayed_event", data)), Written::Unreadable);
    }
    let data = json!([CALL_MEMBER, "cle", { "application": "m.call" }, null]);
    let written = written(&request("send_event", data));
    assert!(matches!(Progress::default().gate(written, &call(true, false)), Gate::Refuse(_)));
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
    // Toutes les formes : le pilote les refuse sans le droit, la file les juge aussi.
    for form in ["m.rtc.member", "m.call.member", "org.matrix.msc4143.rtc.member"] {
        assert!(write(json!({ "type": form, "content": { "a": 1 } })).unwrap().key.is_none(), "{form}");
    }
    assert_eq!(write(json!({ "type": "m.reaction", "content": { "a": 1 } })), None);
    assert_eq!(presence(&request("send_to_device", json!({ "type": CALL_MEMBER, "content": { "a": 1 } }))), None);
}

// ------------------------------------------------------ fermer, c'est raccrocher

/// La page a répondu à « raccrocher » : l'onglet attend que le serveur ait accepté le
/// départ, puis se ferme, et la vue est détruite avec le micro et la caméra.
#[test]
fn raccrocher_attend_le_depart_du_salon() {
    let mut progress = Progress::default();
    progress.hear(Fact::Joined);
    arrive(&mut progress, &seat("r1", true), true, false);
    // La page peut répondre avant d'être partie.
    assert_eq!(progress.hear(Fact::HungUp), Next::Nothing);
    arrive(&mut progress, &seat("r2", false), true, false);
    assert_eq!(
        answer(&mut progress, &seat("r1", true), true),
        Next::Nothing,
        "une entrée acceptée n'est pas un départ"
    );
    assert_eq!(answer(&mut progress, &seat("r2", false), true), Next::Close);
    assert!(progress.seats.is_empty());
}

/// Départ refusé par le serveur : la présence reste à retirer par le moteur, à la
/// fin du délai de la coque.
#[test]
fn un_depart_refuse_reste_a_faire() {
    let mut progress = Progress::default();
    arrive(&mut progress, &seat("r1", true), true, false);
    arrive(&mut progress, &seat("r2", false), true, false);
    progress.hear(Fact::HungUp);
    assert_eq!(answer(&mut progress, &seat("r2", false), false), Next::Nothing);
    assert_eq!(progress.seats.iter().collect::<Vec<_>>(), ["cle"]);
}

/// Une coupure, un délai ou une panne ne disent pas que le serveur a refusé : la
/// réponse perdue a pu être un oui. La présence reste à retirer en fin d'appel.
#[test]
fn une_reponse_perdue_ne_fait_pas_oublier_la_presence() {
    let unsure = [refusal("error sending request"), http(500), http(502), http(408), http(429)];
    for response in unsure {
        let mut progress = Progress::default();
        arrive(&mut progress, &seat("r1", true), true, false);
        heard(&mut progress, &seat("r1", true), response.clone());
        assert_eq!(progress.seats.iter().collect::<Vec<_>>(), ["cle"], "{response}");
    }
    // Le serveur, ou le pilote avant lui, a refusé : rien n'est entré.
    for response in [http(403), refusal("Not allowed to send event")] {
        let mut progress = Progress::default();
        arrive(&mut progress, &seat("r1", true), true, false);
        heard(&mut progress, &seat("r1", true), response.clone());
        assert!(progress.seats.is_empty(), "{response}");
    }
}

/// De même pour un départ : sans refus certain, la page a pu partir, et ne redit pas
/// sa présence dans un appel vide.
#[test]
fn un_depart_a_la_reponse_perdue_lache_la_place() {
    for (response, held) in [(http(500), false), (refusal("error sending request"), false), (http(403), true)] {
        let mut progress = entered();
        arrive(&mut progress, &seat("r2", false), false, true);
        heard(&mut progress, &seat("r2", false), response.clone());
        assert_eq!(arrive(&mut progress, &seat("r3", true), false, true), held, "{response}");
        assert_eq!(progress.seats.iter().collect::<Vec<_>>(), ["cle"], "{response}");
    }
}

/// Dans la salle d'attente, raccrocher ferme tout de suite.
#[test]
fn sans_etre_entre_raccrocher_ferme_tout_de_suite() {
    assert_eq!(Progress::default().hear(Fact::HungUp), Next::Close);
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

/// Seule une entrée attend le serveur ; et s'il ne répond pas, elle ne part pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_entree_attend_le_serveur_et_rien_d_autre() {
    let (server, _bench, room) = banc::room_in_a_call().await;
    let reads = || async { banc::call_reads(&server).await.len() };
    for written in [Written::Other, Written::Presence(seat("r1", false)), Written::DelayedEntry] {
        assert_eq!(call_state(&room, &written, CHECK_DELAY).await, Ok(CallNow::default()), "{written:?}");
    }
    assert_eq!(reads().await, 0);
    // Le faux serveur ne dit rien du salon : on ne se rabat pas sur la base locale.
    assert!(call_state(&room, &Written::Presence(seat("r2", true)), CHECK_DELAY).await.is_err());
    assert_eq!(reads().await, 1);
}

// ------------------------------------------------------ la file vers le pilote

use matrix_sdk::test_utils::mocks::MatrixMockServer;
use std::{
    ops::Deref,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

/// La file de l'onglet, sans fenêtre : le vrai pilote du SDK et le faux serveur.
#[derive(Clone)]
struct Window {
    room: Room,
    handle: Arc<WidgetDriverHandle>,
    progress: Arc<std::sync::Mutex<Progress>>,
    closed: Arc<AtomicUsize>,
    posted: Arc<std::sync::Mutex<Vec<Value>>>,
    patience: Patience,
}

impl Desk for Window {
    fn patience(&self) -> Patience {
        self.patience
    }

    fn room(&self) -> Option<Room> {
        Some(self.room.clone())
    }

    fn update(&self, change: impl FnOnce(&mut Progress, &WidgetDriverHandle) -> Next) {
        change(&mut self.progress.lock().unwrap(), &self.handle);
    }

    fn post(&self, message: &str) {
        self.posted.lock().unwrap().push(serde_json::from_str(message).unwrap());
    }

    fn close(&self) {
        self.closed.fetch_add(1, Ordering::SeqCst);
    }
}

struct Line<S, G> {
    server: S,
    window: Window,
    inbox: mpsc::UnboundedSender<Queued>,
    widget_id: String,
    key: String,
    asked: u32,
    _session: G,
}

/// Les patiences de l'app, avec une seconde lecture sans attendre.
const QUICK: Patience = Patience { again: Duration::from_millis(50), ..PATIENCE };

/// Le serveur dit deux fois de suite qu'il n'y a personne d'autre : la première lecture, et
/// celle qui la confirme.
async fn call_stays_empty(server: &MatrixMockServer, ours: bool) {
    for _ in 0..2 {
        banc::call_says(server, false, ours, Duration::ZERO).await;
    }
}

/// Branche la file sur le pilote, et le pilote sur la page, comme à l'ouverture.
async fn line() -> Line<impl Deref<Target = MatrixMockServer>, impl Sized> {
    line_with(QUICK).await
}

async fn line_with(patience: Patience) -> Line<impl Deref<Target = MatrixMockServer>, impl Sized> {
    let (server, handle, [widget_id, key], room, session) = banc::line_to_the_driver().await;
    let window = Window {
        room,
        handle: Arc::new(handle),
        progress: Arc::default(),
        closed: Arc::default(),
        posted: Arc::default(),
        patience,
    };
    let pump = window.clone();
    tokio::spawn(async move {
        while let Some(raw) = pump.handle.recv().await {
            let mut message: Value = serde_json::from_str(&raw).unwrap();
            pump.progress.lock().unwrap().add_unread(&mut message);
            pump.progress.lock().unwrap().driver_says(&message);
            pump.posted.lock().unwrap().push(message);
        }
    });
    let (inbox, queued) = mpsc::unbounded_channel();
    tokio::spawn(to_driver(window.clone(), queued));
    Line { server, window, inbox, widget_id, key, asked: 0, _session: session }
}

impl<S: Deref<Target = MatrixMockServer>, G> Line<S, G> {
    /// La page demande quelque chose ; rend le numéro de sa demande.
    fn ask(&mut self, action: &str, data: Value) -> String {
        self.asked += 1;
        let id = format!("file-{}", self.asked);
        let mut message = request(action, data);
        message["widgetId"] = json!(self.widget_id);
        message["requestId"] = json!(id);
        let written = written(&message);
        self.inbox.send(Queued::Driver(message, written)).unwrap();
        id
    }

    fn enter(&mut self) -> String {
        let data = json!({ "type": CALL_MEMBER, "state_key": self.key, "content": { "application": "m.call" } });
        self.ask("send_event", data)
    }

    fn leave(&mut self) -> String {
        let data = json!({ "type": CALL_MEMBER, "state_key": self.key, "content": {} });
        self.ask("send_event", data)
    }

    /// La réponse que la page a reçue à cette demande, du pilote ou de l'app.
    async fn answer(&self, id: &str) -> Value {
        for _ in 0..500 {
            let posted = self.window.posted.lock().unwrap().clone();
            if let Some(message) = posted.iter().find(|m| m["requestId"] == id && m.get("response").is_some()) {
                return message["response"].clone();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("pas de réponse à {id}");
    }

    /// La page apprend que l'appel est terminé, et son onglet reste.
    async fn told_over(&self, id: &str) {
        assert_eq!(self.answer(id).await["error"]["message"], OVER);
        assert_eq!(self.window.closed.load(Ordering::SeqCst), 0);
    }

    async fn closes(&self) {
        for _ in 0..500 {
            if self.window.closed.load(Ordering::SeqCst) > 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("l'onglet ne s'est pas fermé");
    }

    async fn presences_written(&self) -> usize {
        banc::written(&self.server, CALL_MEMBER).await.len()
    }
}

/// Une entrée attend ce que le serveur dit de l'appel : rien ne part avant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn l_entree_ne_part_qu_apres_la_lecture_des_presences() {
    let mut line = line().await;
    banc::call_says(&line.server, true, false, Duration::from_millis(600)).await;
    let entry = line.enter();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(line.presences_written().await, 0);
    assert_eq!(line.answer(&entry).await["event_id"], banc::SENT);
    assert_eq!(line.presences_written().await, 1);
    assert_eq!(line.window.closed.load(Ordering::SeqCst), 0);
}

/// Entré, l'appel étant en cours : la page tient sa place.
async fn joined_line() -> Line<impl Deref<Target = MatrixMockServer>, impl Sized> {
    let mut line = line().await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    let entry = line.enter();
    assert_eq!(line.answer(&entry).await["event_id"], banc::SENT);
    line
}

/// Une entrée suit un départ encore sans réponse : le serveur montre toujours notre
/// présence, mais elle ne la redit pas. Personne d'autre : rien ne part.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_entree_qui_suit_un_depart_sans_reponse_ne_relance_pas_l_appel() {
    let mut line = joined_line().await;
    call_stays_empty(&line.server, true).await;
    banc::slow_write(&line.server, Duration::from_millis(600)).await;
    let departure = line.leave();
    let entry = line.enter();
    line.told_over(&entry).await;
    line.answer(&departure).await;
    assert_eq!(line.presences_written().await, 2, "l'entrée et le départ, rien de plus");
}

/// Le serveur n'est lu qu'une fois les demandes précédentes répondues : avant, ce
/// qu'il dit peut encore changer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_entree_n_est_pas_jugee_avant_les_reponses_attendues() {
    let mut line = joined_line().await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    banc::slow_write(&line.server, Duration::from_millis(600)).await;
    line.leave();
    let entry = line.enter();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(banc::call_reads(&line.server).await.len(), 1, "celle de la première entrée seulement");
    assert_eq!(line.answer(&entry).await["event_id"], banc::SENT);
    assert_eq!(banc::call_reads(&line.server).await.len(), 2);
}

/// Rien ne suit une entrée avant sa réponse.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rien_ne_suit_une_entree_avant_sa_reponse() {
    let mut line = line().await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    banc::slow_write(&line.server, Duration::from_millis(600)).await;
    line.enter();
    let departure = line.leave();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(line.window.progress.lock().unwrap().leaving.is_empty(), "le départ attend son tour");
    line.answer(&departure).await;
}

/// Sans les présences du serveur, rien ne part ; mais ce n'est pas un refus. Une rentrée
/// tentée quand le réseau revient à peine se redemande, comme après une coupure.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn des_presences_illisibles_font_attendre_l_entree_sans_la_refuser() {
    for cut in [false, true] {
        let mut line = line_with(Patience { read: Duration::from_millis(500), ..QUICK }).await;
        if cut {
            banc::call_cut(&line.server).await;
        } else {
            banc::call_says(&line.server, true, false, Duration::from_secs(2)).await;
        }
        let entry = line.enter();
        let answer = line.answer(&entry).await;
        let why = answer["error"]["message"].as_str().expect("la raison");
        assert!(!why.starts_with("Alpaga "), "coupure {cut}\u{a0}: {why}");
        assert!(answer["error"].get("matrix_api_error").is_none(), "{answer}");
        assert_eq!(line.presences_written().await, 0);
    }
}

/// Sans réponse à une demande précédente, on ne sait pas ce que le serveur en a
/// fait : l'entrée est refusée, et la page la refera. La page tient pour définitif un
/// refus qui commence par « Alpaga », et arrête l'appel : celui-ci n'est qu'une attente,
/// qui se réessaie comme une coupure.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_demande_sans_reponse_fait_refuser_l_entree_suivante() {
    let mut line =
        line_with(Patience { answer: Duration::from_millis(300), late: Duration::from_secs(5), ..QUICK }).await;
    banc::slow_write(&line.server, Duration::from_millis(900)).await;
    line.leave();
    let entry = line.enter();
    let answer = line.answer(&entry).await;
    let why = answer["error"]["message"].as_str().expect("un refus");
    assert!(!why.starts_with("Alpaga "), "{why}");
    assert!(answer["error"].get("matrix_api_error").is_none(), "{answer}");
    assert_eq!(banc::call_reads(&line.server).await.len(), 0);
}

/// La réponse à une entrée tarde : le serveur a pu l'appliquer après le départ des
/// autres. S'il ne reste personne, la présence est retirée, et l'onglet reste.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_entree_tardive_dans_un_appel_vide_retire_la_presence() {
    let mut line =
        line_with(Patience { answer: Duration::from_secs(5), late: Duration::from_millis(100), ..QUICK }).await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    call_stays_empty(&line.server, true).await;
    banc::slow_write(&line.server, Duration::from_millis(600)).await;
    let entry = line.enter();
    line.answer(&entry).await;
    // La demande suivante n'est jugée qu'après le retrait.
    let next = line.leave();
    line.answer(&next).await;
    assert_eq!(line.presences_written().await, 3, "l'entrée, son retrait, puis le départ");
    assert_eq!(line.window.closed.load(Ordering::SeqCst), 0);
    assert!(line.window.progress.lock().unwrap().held.is_empty());
}

/// La réponse ne vient pas : l'entrée peut encore partir, et seul l'arrêt du pilote, avec
/// l'onglet, l'en empêche.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_entree_sans_reponse_dans_un_appel_vide_ferme_l_onglet() {
    let mut line =
        line_with(Patience { answer: Duration::from_millis(300), late: Duration::from_millis(100), ..QUICK }).await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    call_stays_empty(&line.server, true).await;
    banc::slow_write(&line.server, Duration::from_millis(600)).await;
    line.enter();
    line.closes().await;
}

/// La relecture d'une entrée tardive ne dit rien de l'appel : il ne se ferme pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_entree_tardive_ne_ferme_pas_sur_une_relecture_vide() {
    let mut line =
        line_with(Patience { answer: Duration::from_secs(5), late: Duration::from_millis(100), ..QUICK }).await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    banc::call_says_nothing(&line.server).await;
    banc::slow_write(&line.server, Duration::from_millis(300)).await;
    let entry = line.enter();
    line.answer(&entry).await;
    let next = line.leave();
    line.answer(&next).await;
    assert_eq!(banc::call_reads(&line.server).await.len(), 2);
    assert_eq!(line.window.closed.load(Ordering::SeqCst), 0);
}

/// La présence revenue entre les deux lectures fait un appel : il ne se ferme pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_entree_tardive_ne_ferme_pas_si_la_presence_revient() {
    let mut line =
        line_with(Patience { answer: Duration::from_secs(5), late: Duration::from_millis(100), ..QUICK }).await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    banc::call_says(&line.server, false, true, Duration::ZERO).await;
    banc::call_says(&line.server, true, true, Duration::ZERO).await;
    banc::slow_write(&line.server, Duration::from_millis(300)).await;
    let entry = line.enter();
    line.answer(&entry).await;
    let next = line.leave();
    line.answer(&next).await;
    assert_eq!(banc::call_reads(&line.server).await.len(), 3);
    assert_eq!(line.window.closed.load(Ordering::SeqCst), 0);
}

/// Une présence retirée par son départ programmé se remet aussitôt : la seconde lecture la
/// voit, et l'entrée part.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_presence_revenue_a_la_seconde_lecture_laisse_entrer() {
    let mut line = line().await;
    banc::call_says(&line.server, false, false, Duration::ZERO).await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    let entry = line.enter();
    assert_eq!(line.answer(&entry).await["event_id"], banc::SENT);
    assert_eq!(banc::call_reads(&line.server).await.len(), 2);
    assert_eq!(line.window.closed.load(Ordering::SeqCst), 0);
}

/// Au premier « Rejoindre » aussi, une réponse sans aucun événement d'appel fait attendre
/// l'entrée : rien ne part, et l'appel n'est pas dit terminé.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_premiere_entree_attend_sur_une_reponse_sans_evenement() {
    let mut line = line().await;
    banc::call_says_nothing(&line.server).await;
    banc::call_says_nothing(&line.server).await;
    let entry = line.enter();
    let answer = line.answer(&entry).await;
    assert_eq!(answer["error"]["message"], UNREAD);
    assert_eq!(line.presences_written().await, 0);
    assert_eq!(line.window.closed.load(Ordering::SeqCst), 0);
}

/// La seconde lecture ne répond rien du salon : on ne conclut pas, et l'entrée attend.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_seconde_lecture_ratee_ne_conclut_pas() {
    let mut line = line().await;
    banc::call_says(&line.server, false, false, Duration::ZERO).await;
    let entry = line.enter();
    let answer = line.answer(&entry).await;
    let why = answer["error"]["message"].as_str().expect("la raison");
    assert!(!why.starts_with("Alpaga "), "{why}");
    assert_eq!(line.presences_written().await, 0);
    assert_eq!(line.window.closed.load(Ordering::SeqCst), 0);
}

/// Tardive, mais quelqu'un d'autre est là : l'appel continue. Et la page restée
/// seule, qui redit sa présence, n'est pas fermée pour une réponse lente.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_entree_tardive_ne_ferme_pas_un_appel_qui_continue() {
    let late = Patience { answer: Duration::from_secs(5), late: Duration::from_millis(100), ..QUICK };
    let mut line = line_with(late).await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    banc::call_says(&line.server, true, true, Duration::ZERO).await;
    banc::slow_write(&line.server, Duration::from_millis(300)).await;
    let entry = line.enter();
    line.answer(&entry).await;
    // Restée seule : la redite est lente, et ne ferme rien.
    banc::call_says(&line.server, false, true, Duration::ZERO).await;
    banc::slow_write(&line.server, Duration::from_millis(300)).await;
    let again = line.enter();
    line.answer(&again).await;
    let next = line.leave();
    line.answer(&next).await;
    assert_eq!(line.window.closed.load(Ordering::SeqCst), 0);
}

impl<S: Deref<Target = MatrixMockServer>, G> Line<S, G> {
    /// Les présences que la page a reçues du moteur, dans un état mis à jour.
    fn shown(&self) -> Vec<Value> {
        let posted = self.window.posted.lock().unwrap();
        let states = posted.iter().filter(|m| m["action"] == "update_state");
        states.flat_map(|m| m["data"]["state"].as_array().cloned().unwrap_or_default()).collect()
    }
}

/// La synchronisation de l'app n'a pas rendu notre présence : le moteur la relit et la
/// remet à la page, telle que le serveur la tient.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn notre_presence_acceptee_est_remise_a_la_page() {
    let mut line = line().await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    banc::read_back_says(&line.server, banc::SENT).await;
    let entry = line.enter();
    line.answer(&entry).await;
    let next = line.leave();
    line.answer(&next).await;
    let shown = line.shown();
    let ours: Vec<_> = shown.iter().filter(|event| event["state_key"] == line.key.as_str()).collect();
    assert_eq!(ours.len(), 1, "{shown:?}");
    assert_eq!(ours[0]["event_id"], banc::SENT);
    assert_eq!(ours[0]["type"], CALL_MEMBER);
    assert!(ours[0]["room_id"].is_string() && ours[0]["content"]["application"] == "m.call");
}

/// Le serveur montre sous notre clé un autre événement que celui qu'il vient d'accepter :
/// il n'est pas remis.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_presence_que_le_serveur_n_a_pas_acceptee_n_est_pas_remise() {
    let mut line = line().await;
    banc::call_says(&line.server, true, false, Duration::ZERO).await;
    banc::read_back_says(&line.server, "$ancienne").await;
    let entry = line.enter();
    line.answer(&entry).await;
    let next = line.leave();
    line.answer(&next).await;
    assert_eq!(line.shown().iter().filter(|event| event["state_key"] == line.key.as_str()).count(), 0);
}

const UPDATE_DELAYED: &str = "org.matrix.msc4157.update_delayed_event";

/// Le numéro d'un départ programmé finit dans l'adresse d'une demande, que le client
/// HTTP du SDK écrit au journal quand elle échoue en route : seuls partent ceux que le
/// serveur a rendus à la page pendant cet appel.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_numero_de_depart_programme_choisi_par_la_page_ne_part_pas() {
    let mut line = line().await;
    let asked = line.ask(UPDATE_DELAYED, json!({ "delay_id": FROM_THE_PAGE, "action": "restart" }));
    assert!(line.answer(&asked).await.get("error").is_some());
    assert_eq!(banc::delayed_updates(&line.server).await, Vec::<String>::new());
}

/// Envoyer tout de suite un départ programmé, c'est partir : la place n'est plus tenue.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn envoyer_tout_de_suite_un_depart_programme_est_un_depart() {
    let mut line = joined_line().await;
    banc::delayed_departures(&line.server, "depart-1").await;
    let data = json!({ "type": CALL_MEMBER, "state_key": line.key, "content": {}, "delay": 8000 });
    let programmed = line.ask("send_event", data);
    assert_eq!(line.answer(&programmed).await["delay_id"], "depart-1");
    for action in ["restart", "send"] {
        let asked = line.ask(UPDATE_DELAYED, json!({ "delay_id": "depart-1", "action": action }));
        let answer = line.answer(&asked).await;
        assert!(answer.get("error").is_none(), "{action}\u{a0}: {answer}");
    }
    assert_eq!(banc::delayed_updates(&line.server).await.len(), 2);
    // Le serveur ne montre pas encore le départ : la page ne redit pas pour autant sa présence.
    call_stays_empty(&line.server, true).await;
    let entry = line.enter();
    line.told_over(&entry).await;
}

/// Personne d'autre : la page lancerait un appel. Rien ne part, elle apprend qu'il est
/// terminé, et son onglet reste.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_entree_dans_un_appel_vide_est_dite_terminee_sans_rien_envoyer() {
    let mut line = line().await;
    call_stays_empty(&line.server, false).await;
    let entry = line.enter();
    line.told_over(&entry).await;
    assert_eq!(line.presences_written().await, 0);
}

// ------------------------------------------------------ la fin de l'appel

/// Une demande encore en file arriverait après le retrait, et remettrait la présence :
/// le pilote s'arrête d'abord.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_pilote_s_arrete_avant_le_retrait_des_presences() {
    let (server, key, service, _session) = banc::leaving_refused().await;
    banc::slow_write(&server, Duration::from_millis(600)).await;
    let late = Arc::new(AtomicUsize::new(0));
    let pending = tauri::async_runtime::spawn({
        let late = late.clone();
        async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            late.fetch_add(1, Ordering::SeqCst);
        }
    });
    end(&service, "!salon:localhost", &[key].into(), vec![pending], Duration::from_secs(5)).await;
    assert_eq!(late.load(Ordering::SeqCst), 0);
    assert_eq!(banc::written(&server, CALL_MEMBER).await.len(), 1);
}

/// Un serveur qui ne répond pas ne retient pas la fin de l'appel.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_retrait_des_presences_a_une_limite() {
    let (server, key, service, _session) = banc::leaving_refused().await;
    banc::slow_write(&server, Duration::from_secs(8)).await;
    let since = std::time::Instant::now();
    end(&service, "!salon:localhost", &[key].into(), Vec::new(), Duration::from_millis(300)).await;
    assert!(since.elapsed() < Duration::from_secs(3), "{:?}", since.elapsed());
}

/// La limite vaut pour l'arrêt des tâches et le retrait ensemble : une tâche qui ne
/// s'arrête pas ne retient pas la fin de l'appel.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_tache_qui_ne_s_arrete_pas_ne_retient_pas_la_fin() {
    let (server, key, service, _session) = banc::leaving_refused().await;
    let (started, running) = tokio::sync::oneshot::channel();
    let stuck = tauri::async_runtime::spawn(async move {
        let _ = started.send(());
        // Sans point d'arrêt : l'abandon ne l'atteint pas.
        std::thread::sleep(Duration::from_secs(4));
    });
    running.await.unwrap();
    let since = std::time::Instant::now();
    end(&service, "!salon:localhost", &[key].into(), vec![stuck], Duration::from_millis(300)).await;
    assert!(since.elapsed() < Duration::from_secs(3), "{:?}", since.elapsed());
    // Le pilote n'est pas arrêté : rien n'est retiré, une demande en file le remettrait.
    assert_eq!(banc::written(&server, CALL_MEMBER).await.len(), 0);
}

/// Se déconnecter pendant un appel : la page ne se ferme qu'à la fin de la
/// déconnexion, quand il n'y a plus de session pour retirer la présence. On raccroche
/// donc avant.
#[test]
fn la_deconnexion_raccroche_d_abord() {
    let lib = include_str!("../lib.rs");
    let logout = &lib[lib.find("async fn logout(").unwrap()..];
    let logout = &logout[..logout.find("\n}").unwrap()];
    let places = [logout.find("appel::hang_up("), logout.find(".logout()")];
    assert!(places.iter().all(Option::is_some) && places.is_sorted(), "{places:?}");
}

// ------------------------------------------------------ les clés d'appel et les appareils

const KEYS_KIND: &str = "io.element.call.encryption_keys";

/// Un pilote qui a ces messages à dire, et note ce qu'on lui répond à la place de la page.
#[derive(Clone, Default)]
struct Said {
    messages: Arc<std::sync::Mutex<std::collections::VecDeque<String>>>,
    answers: Arc<std::sync::Mutex<Vec<Value>>>,
}

impl Source for Said {
    async fn next(&self) -> Option<String> {
        self.messages.lock().unwrap().pop_front()
    }

    fn answer(&self, message: String) {
        self.answers.lock().unwrap().push(serde_json::from_str(&message).unwrap());
    }
}

fn key_content() -> Value {
    json!({ "room_id": "!salon:localhost", "member": { "claimed_device_id": "AUTRE" } })
}

/// La demande du pilote qui porte une clé, puis la réponse à une demande de la page.
fn key_then_answer() -> [Value; 2] {
    let data = json!({ "type": KEYS_KIND, "sender": "@autre:localhost", "content": key_content(), "encrypted": true });
    [
        json!({ "api": "toWidget", "widgetId": "w", "requestId": "cle", "action": "send_to_device", "data": data }),
        json!({ "api": "fromWidget", "widgetId": "w", "requestId": "suite", "action": "send_event", "response": {} }),
    ]
}

/// La même clé telle que le moteur la reçoit, chiffrée par un appareil signé ou en clair.
fn key_heard(encrypted: bool) -> ToDeviceMessage {
    let raw = json!({ "type": KEYS_KIND, "sender": "@autre:localhost", "content": key_content() });
    let encryption_info = encrypted.then(|| EncryptionInfo {
        sender: UserId::parse("@autre:localhost").unwrap(),
        sender_device: Some("AUTRE".into()),
        forwarder: None,
        algorithm_info: AlgorithmInfo::OlmV1Curve25519AesSha2 { curve25519_public_key_base64: "CLE".into() },
        verification_state: VerificationState::Unverified(VerificationLevel::UnverifiedIdentity),
    });
    ToDeviceMessage { raw: Raw::from_json_string(raw.to_string()).unwrap(), encryption_info }
}

/// Ce que le pilote dit à la page : ces clés, puis la réponse à une demande de la page.
fn keys_then_answer(keys: u64) -> Vec<Value> {
    let [key, answer] = key_then_answer();
    let mut said: Vec<Value> = (0..keys)
        .map(|rank| {
            let mut key = key.clone();
            key["requestId"] = json!(format!("cle{rank}"));
            key["data"]["content"]["media_key"]["index"] = json!(rank);
            key
        })
        .collect();
    said.push(answer);
    said
}

/// La clé de ce rang telle que le moteur la reçoit, chiffrée par un appareil signé.
fn key_heard_at(rank: u64) -> ToDeviceMessage {
    let mut content = key_content();
    content["media_key"]["index"] = json!(rank);
    let raw = json!({ "type": KEYS_KIND, "sender": "@autre:localhost", "content": content });
    let raw = Raw::from_json_string(raw.to_string()).unwrap();
    ToDeviceMessage { raw, ..key_heard(true) }
}

/// Les copies du moteur, arrivées dans cet ordre après un moment.
fn heard_late(ranks: Vec<u64>) -> impl futures_util::Stream<Item = ToDeviceMessage> + Send + 'static {
    futures_util::stream::once(tokio::time::sleep(Duration::from_millis(300)))
        .flat_map(move |()| futures_util::stream::iter(ranks.clone().into_iter().map(key_heard_at)))
}

/// Ce que la page reçoit, et ce qui est répondu au pilote à sa place. Avec chaque
/// message reçu, le nombre de réponses que le pilote avait déjà.
async fn relayed(
    said: Vec<Value>,
    heard: impl futures_util::Stream<Item = ToDeviceMessage> + Send + 'static,
) -> (Vec<(String, usize)>, Vec<Value>) {
    let (_server, _handle, _ids, room, _session) = banc::line_to_the_driver().await;
    let driver = Said::default();
    driver.messages.lock().unwrap().extend(said.into_iter().map(|message| message.to_string()));
    let mut shown = Vec::new();
    let arrivals = Arrivals::new(room.clone(), "w".into());
    relay(driver.clone(), Inbox::hearing(room, Box::pin(heard)), arrivals, |raw| {
        let message: Value = serde_json::from_str(raw).unwrap();
        let answered = driver.answers.lock().unwrap().len();
        shown.push((message["requestId"].as_str().unwrap().to_owned(), answered));
        true
    })
    .await;
    let answers = driver.answers.lock().unwrap().clone();
    (shown, answers)
}

fn names(shown: &[(String, usize)]) -> Vec<&str> {
    shown.iter().map(|(name, _)| name.as_str()).collect()
}

/// Seules les clés attendent un verdict : le reste passe tout de suite.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_reponse_passe_pendant_qu_une_cle_attend() {
    let (shown, answers) = relayed(keys_then_answer(1), heard_late(vec![0])).await;
    assert_eq!(names(&shown), ["suite", "cle0"]);
    assert_eq!(answers.len(), 1);
}

/// La première clé attend encore sa copie quand celle de la seconde est là : la page les
/// reçoit dans leur ordre d'arrivée.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deux_cles_gardent_leur_ordre() {
    let (shown, _) = relayed(keys_then_answer(2), heard_late(vec![1, 0])).await;
    assert_eq!(names(&shown), ["suite", "cle0", "cle1"]);
}

/// Le pilote ne garde que quinze demandes sans réponse : il a la sienne dès que la clé
/// est dans la file, sans attendre le verdict.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn plus_de_quinze_cles_en_attente_ne_perdent_rien() {
    let (shown, answers) = relayed(keys_then_answer(40), heard_late((0..40).collect())).await;
    let expected: Vec<String> = (0..40).map(|rank| format!("cle{rank}")).collect();
    assert_eq!(names(&shown)[1..], expected);
    assert_eq!(shown[1].1, 40, "réponses au pilote avant le premier verdict");
    assert_eq!(answers.len(), 40);
}

/// Un pilote qui dit ce qu'on lui envoie, tant que la ligne est ouverte.
struct Open(tokio::sync::Mutex<mpsc::UnboundedReceiver<String>>);

impl Source for Open {
    async fn next(&self) -> Option<String> {
        self.0.lock().await.recv().await
    }

    fn answer(&self, _message: String) {}
}

/// La clé d'un arrivant pas encore dans le salon attend : la page la reçoit quand la
/// synchronisation apporte son adhésion. Raccrocher jette celles qui attendent, sans les
/// attendre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_page_recoit_la_cle_quand_l_adhesion_arrive() {
    let (server, _handle, _ids, room, session) = banc::line_to_the_driver().await;
    let newcomer = "@nouveau:localhost";
    let key = |user: &str, rank: u64| {
        let [mut key, _] = key_then_answer();
        key["requestId"] = json!(format!("cle{rank}"));
        key["data"]["sender"] = json!(user);
        key["data"]["content"]["media_key"] = json!({ "index": rank });
        key.to_string()
    };
    let heard: Vec<ToDeviceMessage> = [(newcomer, 0), ("@dehors:localhost", 1)]
        .map(|(user, rank)| {
            let mut content = key_content();
            content["media_key"] = json!({ "index": rank });
            let raw = json!({ "type": KEYS_KIND, "sender": user, "content": content });
            let mut message =
                ToDeviceMessage { raw: Raw::from_json_string(raw.to_string()).unwrap(), ..key_heard(true) };
            message.encryption_info.as_mut().unwrap().sender = UserId::parse(user).unwrap();
            message
        })
        .into();
    let (driver, said) = mpsc::unbounded_channel();
    let (deliver, mut page) = mpsc::unbounded_channel();
    let keys = Inbox::hearing(room.clone(), Box::pin(futures_util::stream::iter(heard)));
    let arrivals = Arrivals::new(room.clone(), "w".into());
    let relayed = relay(Open(tokio::sync::Mutex::new(said)), keys, arrivals, move |raw| {
        let message: Value = serde_json::from_str(raw).unwrap();
        deliver.send(message["requestId"].as_str().unwrap().to_owned()).is_ok()
    });
    let script = async {
        driver.send(key(newcomer, 0)).unwrap();
        driver.send(key("@dehors:localhost", 1)).unwrap();
        let early = tokio::time::timeout(Duration::from_millis(500), page.recv()).await;
        assert!(early.is_err(), "{early:?}");
        session.joins(&server, newcomer).await;
        let shown = tokio::time::timeout(Duration::from_secs(5), page.recv()).await;
        assert_eq!(shown.expect("la clé attendue").as_deref(), Some("cle0"));
        drop(driver);
    };
    tokio::time::timeout(Duration::from_secs(10), async { tokio::join!(relayed, script) })
        .await
        .expect("la file ne se ferme pas avec une clé en attente");
    assert_eq!(page.recv().await, None);
}

/// Un arrivant dont la synchronisation n'a pas porté l'adhésion : sa présence la fait relire,
/// la page la reçoit, et sa clé, gardée de côté, suit sans attendre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_presence_d_un_arrivant_inconnu_fait_suivre_son_adhesion_puis_sa_cle() {
    let (server, _handle, _ids, room, _session) = banc::line_to_the_driver().await;
    let newcomer = "@nouveau:localhost";
    let joined = json!({ "type": "m.room.member", "state_key": newcomer, "sender": newcomer, "event_id": "$entre",
        "origin_server_ts": 5, "room_id": "!salon:localhost", "content": { "membership": "join" } });
    Mock::given(path_regex("/members$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "chunk": [joined] })))
        .with_priority(1)
        .mount(server.server())
        .await;
    let [mut key, _] = key_then_answer();
    key["requestId"] = json!("cle");
    key["data"]["sender"] = json!(newcomer);
    let presence = json!({ "api": "toWidget", "widgetId": "w", "requestId": "presence", "action": UPDATE_STATE,
        "data": { "state": [{ "type": CALL_MEMBER, "state_key": format!("_{newcomer}_X_m.call"), "sender": newcomer,
            "event_id": "$la", "room_id": "!salon:localhost", "content": { "application": "m.call" } }] } });
    let mut heard = key_heard(true);
    let raw = json!({ "type": KEYS_KIND, "sender": newcomer, "content": key_content() });
    heard.raw = Raw::from_json_string(raw.to_string()).unwrap();
    heard.encryption_info.as_mut().unwrap().sender = UserId::parse(newcomer).unwrap();

    let (driver, said) = mpsc::unbounded_channel();
    let (deliver, mut page) = mpsc::unbounded_channel();
    let keys = Inbox::hearing(room.clone(), Box::pin(futures_util::stream::iter([heard])));
    let arrivals = Arrivals::new(room.clone(), "w".into());
    let relayed = relay(Open(tokio::sync::Mutex::new(said)), keys, arrivals, move |raw| {
        let message: Value = serde_json::from_str(raw).unwrap();
        deliver.send(message["requestId"].as_str().unwrap().to_owned()).is_ok()
    });
    let script = async {
        driver.send(key.to_string()).unwrap();
        let early = tokio::time::timeout(Duration::from_millis(500), page.recv()).await;
        assert!(early.is_err(), "{early:?}");
        driver.send(presence.to_string()).unwrap();
        for expected in ["presence", ARRIVAL_REQUEST, "cle"] {
            let shown = tokio::time::timeout(Duration::from_secs(5), page.recv()).await;
            assert_eq!(shown.expect(expected).as_deref(), Some(expected));
        }
        drop(driver);
    };
    tokio::time::timeout(Duration::from_secs(20), async { tokio::join!(relayed, script) })
        .await
        .expect("le relais ne se ferme pas");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn une_cle_ecartee_ne_va_pas_a_la_page_et_le_pilote_a_sa_reponse() {
    let heard = futures_util::stream::iter([key_heard(false)]);
    let (shown, answers) = relayed(key_then_answer().to_vec(), heard).await;
    // La page n'a pas la clé : elle apprend seulement qu'une clé a été écartée.
    assert_eq!(names(&shown), ["suite", DISCARD_REQUEST]);
    let [mut expected, _] = key_then_answer();
    expected["response"] = json!({});
    assert_eq!(answers, [expected]);
}

/// D'une clé écartée, la page apprend le compte, l'appareil et un motif d'une liste fermée.
/// Rien de la clé ; rien quand elle ne touche aucune vignette.
#[test]
fn la_page_apprend_de_qui_venait_une_cle_ecartee_et_pourquoi() {
    let [key, _] = key_then_answer();
    let raw = key.to_string();
    for (why, motif) in [
        (Discarded::Unsigned, "non_verifie"),
        (Discarded::Changed, "ecartee"),
        (Discarded::Unread, "ecartee"),
        (Discarded::Clear, "ecartee"),
    ] {
        let notice: Value = serde_json::from_str(&discard_notice(&raw, &key["data"], why).unwrap()).unwrap();
        assert_eq!(notice["action"], ecran::DISCARDED);
        assert_eq!(notice["widgetId"], "w");
        let claimed = &key["data"]["content"]["member"]["claimed_device_id"];
        assert_eq!(notice["data"], json!({ "user": "@autre:localhost", "device": claimed, "motif": motif }));
        // La réponse de la page ne va pas au pilote.
        let mut answer = notice.clone();
        answer["response"] = json!({});
        assert!(matches!(route("w", &answer), Route::Dropped));
    }
    for why in [Discarded::Own, Discarded::Room, Discarded::Stranger] {
        assert_eq!(discard_notice(&raw, &key["data"], why), None);
    }
}

/// Personne à qui écrire : la page a sa réponse, et rien ne part. Un appareil qu'on n'a pas
/// pu relire y figure parmi les manqués, pour qu'elle réessaie.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sans_destinataire_signe_la_page_a_sa_reponse_et_rien_ne_part() {
    let mut line = line().await;
    let data = json!({ "type": KEYS_KIND, "messages": { "@autre:localhost": { "AUTRE": {} } } });
    let id = line.ask("send_to_device", data);
    assert_eq!(line.answer(&id).await, json!({ "failures": { "@autre:localhost": ["AUTRE"] } }));
    assert_eq!(banc::written(&line.server, "/sendToDevice/").await.len(), 0);
}

#[test]
fn les_destinataires_pas_relus_s_ajoutent_aux_manques_du_pilote() {
    let unread = || BTreeMap::from([("@autre:exemple.fr".to_owned(), vec!["AUTRE".to_owned()])]);
    let mut progress = Progress::default();
    progress.unread.insert("envoi".into(), unread());
    let mut other = json!({ "requestId": "ailleurs", "response": {} });
    assert!(!progress.add_unread(&mut other));

    let mut answered = json!({ "requestId": "envoi", "response": { "failures": { "@autre:exemple.fr": ["SEUL"] } } });
    assert!(progress.add_unread(&mut answered));
    assert_eq!(answered["response"]["failures"], json!({ "@autre:exemple.fr": ["SEUL", "AUTRE"] }));
    // Une fois seulement.
    assert!(!progress.add_unread(&mut answered));

    progress.unread.insert("envoi".into(), unread());
    let mut clean = json!({ "requestId": "envoi", "response": {} });
    assert!(progress.add_unread(&mut clean));
    assert_eq!(clean["response"]["failures"], json!({ "@autre:exemple.fr": ["AUTRE"] }));

    // En erreur, la page renvoie déjà à tous.
    progress.unread.insert("envoi".into(), unread());
    let mut failed = json!({ "requestId": "envoi", "response": { "error": { "message": "non" } } });
    assert!(!progress.add_unread(&mut failed));
    assert!(progress.unread.is_empty());
}

/// Le pilote lit aussi un tableau à la place d'un objet : seule la forme prévue passe.
#[test]
fn un_envoi_d_appareil_d_une_autre_forme_ne_part_pas() {
    let expected = json!({ "type": KEYS_KIND, "messages": { "@autre:exemple.fr": { "AUTRE": {} } } });
    assert_eq!(written(&request("send_to_device", expected)), Written::Keys);
    for data in [
        json!([KEYS_KIND, {}]),
        json!({ "type": KEYS_KIND }),
        json!({ "type": KEYS_KIND, "messages": [] }),
        json!({ "type": KEYS_KIND, "messages": { "@autre:exemple.fr": [] } }),
    ] {
        assert_eq!(written(&request("send_to_device", data.clone())), Written::Unreadable, "{data}");
    }
}

/// L'appareil se juge avant tout onglet et toute demande au réseau ; et les clés
/// s'écoutent avant que le pilote tourne.
#[test]
fn rejoindre_juge_l_appareil_puis_ecoute_les_cles_avant_le_pilote() {
    let source = include_str!("../appel.rs");
    let join = &source[source.find("pub async fn join(").unwrap()..];
    let join = &join[..join.find("\n}").unwrap()];
    let places =
        ["call_own_device()", "call_token_service(", "call_page(", "Inbox::new(", "coque::open(", ".driver.run("]
            .map(|step| join.find(step));
    assert!(places.iter().all(Option::is_some) && places.is_sorted(), "{places:?}");
}

// ------------------------------------------------------ les erreurs ne citent pas la demande

const ASKED: &str = "http://127.0.0.1:9/_matrix/client/v3/rooms/!salon:localhost/state";

/// Une erreur du client HTTP, qui porte l'adresse demandée : rien n'écoute là.
async fn unreachable_server() -> anyhow::Error {
    let failed = matrix_sdk::reqwest::get(ASKED).await.unwrap_err();
    assert!(failed.to_string().contains("!salon"), "le cas jugé\u{a0}: {failed}");
    matrix_sdk::Error::from(matrix_sdk::HttpError::from(failed)).into()
}

/// L'adresse d'une demande porte le salon et le compte : ni le journal ni l'écran
/// n'en reçoivent rien.
#[tokio::test]
async fn une_erreur_ne_dit_ni_l_adresse_ni_le_salon() {
    let bare = unreachable_server().await;
    let told = unreachable_server().await.context("Les membres du salon n’ont pas pu être lus.");
    for error in [&bare, &told] {
        for said in [cause(error), shown(error)] {
            assert!(!said.contains("salon:") && !said.contains("127.0.0.1"), "{said}");
        }
    }
    // Nos phrases restent ; celle du SDK laisse la place à la nôtre.
    assert_eq!(shown(&told), "Les membres du salon n’ont pas pu être lus.");
    assert_eq!(shown(&bare), "L’appel n’a pas pu s’ouvrir.");
    assert_eq!(shown(&anyhow::anyhow!(NO_CALL)), NO_CALL);
    assert_eq!(cause(&anyhow::anyhow!("salon introuvable")), "salon introuvable");
}

/// Un refus du serveur : son statut et son code suffisent à comprendre.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d_un_refus_le_journal_garde_le_statut_et_le_code() {
    let (server, key, service, _session) = banc::leaving_refused().await;
    let error = service.call_leave("!salon:localhost", &key).await.unwrap_err();
    assert_eq!(cause(&error), "HTTP 403, M_FORBIDDEN");
    drop(server);
}

// ------------------------------------------------------ la page n'écrit pas dans le journal

const FROM_THE_PAGE: &str = "texte-choisi-par-la-page";

/// Détruit la page avant de juger. Depuis un autre fil : le banc s'arrête en attendant le
/// pilote, qui tourne sur le fil de l'essai.
async fn done(page: impl Send + 'static) {
    tokio::task::spawn_blocking(move || drop(page)).await.unwrap();
}

/// Une demande refusée par le pilote : sa réponse recopie la demande, et son erreur
/// peut la citer.
#[tokio::test]
async fn un_refus_ne_recopie_pas_la_page_au_journal() {
    let (journal, _guard) = crate::journal_tests::Captured::of_the_app();
    let (server, mut page) = banc::page_in_call(&[]).await;
    let response = page.ask(FROM_THE_PAGE, json!({})).await;
    note_failure(&json!({ "action": FROM_THE_PAGE, "response": response }));
    done((page, server)).await;
    // La réponse du pilote cite bien la page : c'est le cas jugé.
    assert!(response["error"]["message"].as_str().unwrap().contains(FROM_THE_PAGE), "{response}");
    let text = journal.text();
    assert!(text.contains("refusé"), "{text}");
    assert!(!text.contains(FROM_THE_PAGE), "{text}");
}

/// Un droit que la page demande sous un nom de son choix, et qu'elle n'aura pas.
#[tokio::test]
async fn un_droit_refuse_ne_met_pas_son_nom_au_journal() {
    let (journal, _guard) = crate::journal_tests::Captured::of_the_app();
    let wanted = format!("org.matrix.msc2762.send.event:{FROM_THE_PAGE}");
    done(banc::page_in_call(&[&wanted]).await).await;
    let text = journal.text();
    assert!(text.contains("droits accordés"), "{text}");
    assert!(!text.contains(FROM_THE_PAGE), "{text}");
}

/// Une réponse que le pilote du SDK ne sait pas lire : il la cite dans son journal, que
/// le nôtre coupe. Le premier passage prouve que l'essai la verrait.
#[tokio::test]
async fn une_reponse_illisible_n_est_pas_citee_par_le_pilote() {
    for (filter, quoted) in [("matrix_sdk::widget=warn", true), (crate::JOURNAL_PAR_DEFAUT, false)] {
        let (journal, _guard) = crate::journal_tests::Captured::keeping(filter);
        let (server, mut page) = banc::page_before_rights().await;
        page.reply("capabilities", json!({ "capabilities": FROM_THE_PAGE })).await;
        // Le pilote a fini de la lire quand il répond à la demande suivante.
        page.ask("supported_api_versions", json!({})).await;
        done((page, server)).await;
        let text = journal.text();
        assert_eq!(text.contains(FROM_THE_PAGE), quoted, "{filter}\u{a0}: {text}");
    }
}
