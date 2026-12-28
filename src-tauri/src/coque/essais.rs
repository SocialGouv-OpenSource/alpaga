//! Essais de la coque avec des intégrations qui n'existent qu'ici.
//!
//! La preuve que le contrat est générique : l'une n'a ni micro, ni réseau, ni
//! profil ; une autre demande tout cela. Elles passent par les mêmes règles, les
//! mêmes fichiers et le même état, sans une ligne de plus dans la coque.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::json;
use tauri::AppHandle;

use super::{
    Behaviour, CHAT, EmptyState, Followup, MAX_WAITING, OpenError, Pending, Phase, SHELL, Shell, Status, can_listen,
    commandes,
    declaration::{
        Action, Closing, Empty, Icon, Integration, MAX_CLOSING, MAX_MESSAGE, Network, OPEN_ACTION, ORDINARY_MESSAGE,
        Permission, SHELL_GENRE,
    },
    epingles::Pins,
    front_told, once_loaded,
    registre::{self, Registered},
    reglage::Settings,
    regles::{Asked, FOCUS_END, FOCUS_START, FULLSCREEN_OFF, FULLSCREEN_ON, Generated, Message, Rules},
    reseau::Host,
    suits, zoom_told,
};

/// Une intégration de test : un bloc-notes, sans micro ni réseau.
const NOTES: Integration = {
    let mut integration = Integration::new("notes", "alpaga-notes");
    integration.own_code = true;
    integration.folder = Some("notes");
    integration.messages = &["note"];
    integration.title = "Notes";
    integration.setting.title = "Notes";
    integration.icon = Icon::Message;
    integration.pinnable = true;
    integration.empty =
        Empty { phrase: "Aucune note ouverte.", actions: &[Action { id: "nouvelle", label: "Nouvelle note" }] };
    integration
};

/// Ce que l'intégration de test fait de son onglet : elle retient ses messages.
#[derive(Default)]
struct Notes(Mutex<Vec<String>>);

impl Behaviour for Notes {
    fn message(&self, _app: &AppHandle, message: Message) {
        self.0.lock().unwrap().push(message.contenu);
    }
    fn closing(&self, _app: &AppHandle, _why: &str) {}
    fn closed(&self, _app: &AppHandle) {}
    fn exit(&self, _app: &AppHandle) {}
    fn empty(&self, _app: &AppHandle) -> Pending<EmptyState> {
        Box::pin(async { EmptyState::default() })
    }
    fn act(&self, _app: &AppHandle, _action: String, _dark: bool) -> Pending<Result<Followup, String>> {
        Box::pin(async { Ok(Followup::default()) })
    }
}

fn notes() -> Arc<dyn Behaviour> {
    Arc::new(Notes::default())
}

/// Une intégration qui s'ouvre seule, sans contexte, et peut demander tout l'écran.
const TABLEAU: Integration = {
    let mut integration = Integration::new("tableau", "alpaga-tableau");
    integration.own_code = true;
    integration.title = "Tableau";
    integration.setting.title = "Tableau";
    integration.icon = Icon::Grid;
    integration.opens_alone = true;
    integration.pinnable = true;
    integration.fullscreen = true;
    integration.empty = Empty {
        phrase: "Le tableau n'est pas ouvert.",
        actions: &[Action { id: OPEN_ACTION, label: "Ouvrir le tableau" }],
    };
    integration
};

/// Un onglet qui ne s'épingle pas : une seconde intégration de test.
const MEMO: Integration = {
    let mut integration = Integration::new("memo", "alpaga-memo");
    integration.own_code = true;
    integration.title = "Mémo";
    integration.setting.title = "Mémo";
    integration.empty.phrase = "Aucun mémo.";
    integration
};

/// Une intégration qui demande beaucoup : micro, caméra, serveurs, données
/// gardées, et une fermeture qui entraîne quelque chose.
const STUDIO: Integration = {
    let mut integration = Integration::new("studio", "alpaga-studio");
    integration.permissions = &[Permission::Microphone, Permission::Camera];
    integration.network = Network::ReadBeforeOpening { max: 3 };
    integration.messages = &["fiche", "journal"];
    integration.profile = Some(*b"alpaga-studio-01");
    integration.title = "Studio";
    integration.setting.title = "Studio";
    integration.icon = Icon::Video;
    integration.pinnable = true;
    integration.empty.phrase = "Aucune séance en cours.";
    integration.busy_closing = Some(Closing { gesture: "et arrêter", done: "enregistrement arrêté" });
    integration
};

/// Un registre comme en aurait une app avec ces intégrations.
pub fn registry() -> Vec<Registered> {
    vec![(&NOTES, notes()), (&STUDIO, notes()), (&MEMO, notes()), (&TABLEAU, notes())]
}

fn ids(shell: &Shell) -> Vec<&'static str> {
    shell.state().onglets.iter().map(|tab| tab.id).collect()
}

fn rules() -> Rules {
    Rules::new(&NOTES, Vec::new(), Some(std::env::temp_dir().join("alpaga-notes-absent")), Vec::new()).unwrap()
}

/// La page des notes, à l'adresse de ce système.
fn page() -> String {
    format!("{}/index.html", NOTES.origin())
}

/// Une déclaration vide n'a droit à rien, et doit encore tout.
#[test]
fn une_declaration_vide_n_a_droit_a_rien() {
    const EMPTY: Integration = Integration::new("vide", "alpaga-vide");
    let empty = EMPTY;
    assert_eq!(empty.folder, None);
    assert!(empty.generated.is_empty() && empty.permissions.is_empty() && empty.messages.is_empty());
    assert_eq!(empty.longest_message, ORDINARY_MESSAGE);
    assert_eq!(empty.network, Network::None);
    assert_eq!(empty.profile, None);
    assert!(!empty.page.wasm && !empty.page.inline_styles && !empty.page.local_data);
    assert!(!empty.allows(Permission::Microphone) && !empty.allows(Permission::Camera));
    // Ce qu'elle doit encore : un titre et un état vide. Sans eux, pas d'onglet.
    assert_eq!(
        empty.faults(),
        [
            "code d'un autre éditeur, sans droit au micro",
            "titre absent",
            "état vide sans phrase",
            "case des réglages sans titre"
        ]
    );
    assert!(Rules::new(&EMPTY, Vec::new(), None, Vec::new()).is_err());

    // Une fois son dû donné, elle n'a toujours droit à rien.
    const OWED: Integration = {
        let mut integration = Integration::new("vide", "alpaga-vide");
        integration.own_code = true;
        integration.title = "Vide";
        integration.setting.title = "Vide";
        integration.empty.phrase = "Rien.";
        integration
    };
    let rules = Rules::new(&OWED, Vec::new(), None, Vec::new()).unwrap();
    for asked in [Asked::Microphone, Asked::Camera, Asked::Other] {
        assert!(!rules.permission(asked), "{asked:?}");
    }
    for genre in ["fiche", "journal", "note", "vide", ""] {
        let body = json!({ "genre": genre, "rang": 0, "contenu": "{}" }).to_string();
        assert_eq!(rules.message(&format!("{}/", OWED.origin()), &body), None, "{genre}");
    }
    assert!(!rules.navigation("https://exemple.org/") && !rules.new_window("alpaga-vide://localhost/"));
    assert!(!rules.download("alpaga-vide://localhost/a.zip"));
    assert!(rules.csp(Some("abc")).contains("connect-src 'self';"));
}

/// Ce qu'une déclaration doit, et ce qui la rend mal formée.
#[test]
fn ce_qu_une_declaration_doit() {
    assert_eq!(NOTES.faults(), Vec::<String>::new());
    let faulty = |change: fn(&mut Integration)| {
        let mut integration = NOTES;
        change(&mut integration);
        integration.faults()
    };
    assert_eq!(faulty(|i| i.title = "  "), ["titre absent"]);
    assert_eq!(faulty(|i| i.empty.phrase = ""), ["état vide sans phrase"]);
    assert_eq!(faulty(|i| i.closing = Duration::from_secs(3)), ["fermeture non bornée à 2 s"]);
    assert_eq!(faulty(|i| i.closing = Duration::ZERO), ["fermeture non bornée à 2 s"]);
    assert_eq!(
        faulty(|i| i.scheme = "tauri"),
        ["le schéma ne commence pas par «\u{a0}alpaga-\u{a0}»", "schéma déjà tenu par l'app ou le système"]
    );
    assert_eq!(faulty(|i| i.scheme = "alpaga-media"), ["schéma déjà tenu par l'app ou le système"]);
    assert_eq!(
        faulty(|i| i.scheme = "Alpaga-Notes"),
        ["schéma absent ou mal formé", "le schéma ne commence pas par «\u{a0}alpaga-\u{a0}»"]
    );
    assert_eq!(faulty(|i| i.folder = Some("../ailleurs")), ["dossier servi mal formé"]);
    assert_eq!(faulty(|i| i.folder = Some("/etc")), ["dossier servi mal formé"]);
    assert_eq!(faulty(|i| i.generated = &["../config.json"]), ["fichier écrit par le moteur mal nommé"]);
    assert_eq!(faulty(|i| i.messages = &["send message"]), ["genre de message mal formé"]);
    let beyond = ["plafond des messages hors des bornes de la coque"];
    assert_eq!(faulty(|i| i.longest_message = MAX_MESSAGE), Vec::<String>::new());
    assert_eq!(faulty(|i| i.longest_message = MAX_MESSAGE + 1), beyond);
    assert_eq!(faulty(|i| i.longest_message = ORDINARY_MESSAGE - 1), beyond);
    assert_eq!(faulty(|i| i.network = Network::ReadBeforeOpening { max: 0 }), ["réseau demandé sans serveur"]);
    assert_eq!(
        faulty(|i| i.empty.actions = &[Action { id: "", label: "Sans identifiant" }]),
        ["action de l'état vide sans identifiant ou sans libellé"]
    );
    assert_eq!(MAX_CLOSING, Duration::from_secs(2));
}

/// Le code d'un autre éditeur n'ouvre pas d'onglet sans droit au micro : sur Mac, il lui
/// resterait un détour pour faire poser la question du système. La caméra n'y change rien.
#[test]
fn le_code_d_un_tiers_sans_droit_au_micro_n_ouvre_rien() {
    assert!(!Integration::new("vide", "alpaga-vide").own_code);
    for (own_code, permissions, opens) in [
        (true, &[] as &[Permission], true),
        (true, &[Permission::Microphone], true),
        (false, &[Permission::Microphone], true),
        (false, &[], false),
        (false, &[Permission::Camera], false),
    ] {
        let mut integration = MEMO;
        integration.own_code = own_code;
        integration.permissions = permissions;
        let expected: &[&str] = if opens { &[] } else { &["code d'un autre éditeur, sans droit au micro"] };
        assert_eq!(integration.faults(), expected, "{own_code} {permissions:?}");
        let integration: &'static Integration = Box::leak(Box::new(integration));
        let rules = Rules::new(integration, Vec::new(), None, Vec::new());
        assert_eq!(rules.is_ok(), opens, "{own_code} {permissions:?}");
    }
}

/// Deux intégrations n'ont jamais la même clé, le même schéma ni le même profil.
#[test]
fn chaque_integration_a_son_origine_et_son_profil() {
    assert_eq!(STUDIO.faults(), Vec::<String>::new());
    assert_ne!(NOTES.key, STUDIO.key);
    assert_ne!(NOTES.scheme, STUDIO.scheme);
    assert_ne!(NOTES.origin(), STUDIO.origin());
    assert!(STUDIO.profile.is_some() && NOTES.profile != STUDIO.profile);
}

/// Micro et caméra refusés à une intégration qui ne les demande pas.
#[test]
fn micro_et_camera_refuses_sans_declaration() {
    let rules = rules();
    for asked in [Asked::Microphone, Asked::Camera, Asked::Other] {
        assert!(!rules.permission(asked), "{asked:?}");
    }
    // Chacune séparément : le micro ne donne pas la caméra.
    const MICRO: Integration = {
        let mut integration = NOTES;
        integration.permissions = &[Permission::Microphone];
        integration
    };
    let rules = Rules::new(&MICRO, Vec::new(), Some("/absent".into()), Vec::new()).unwrap();
    assert!(rules.permission(Asked::Microphone));
    assert!(!rules.permission(Asked::Camera) && !rules.permission(Asked::Other));
}

/// Navigation, nouvelle fenêtre, téléchargement : refusés. L'origine d'une
/// autre intégration n'est pas la sienne.
#[test]
fn navigation_fenetre_et_telechargement_refuses() {
    let rules = rules();
    assert!(rules.navigation(&page()));
    for url in [
        "https://exemple.org/",
        "alpaga-studio://localhost/",
        "tauri://localhost/",
        "ipc://localhost/x",
        "file:///etc/passwd",
        "about:blank",
    ] {
        assert!(!rules.navigation(url) && !rules.new_window(url) && !rules.download(url), "{url}");
    }
    assert!(!rules.new_window(&page()) && !rules.download(&page()));
}

/// Un genre de message non déclaré est refusé, même s'il est celui d'une autre
/// intégration ; une autre origine aussi, même avec le bon genre.
#[test]
fn le_canal_ne_prend_que_ses_genres_et_son_origine() {
    let rules = rules();
    let note = json!({ "genre": "note", "rang": 0, "contenu": "à garder" }).to_string();
    assert_eq!(rules.message(&page(), &note), Some(Message { genre: "note", rang: 0, contenu: "à garder".into() }));
    for genre in ["fiche", "journal", "commande", "Note", "note ", ""] {
        let body = json!({ "genre": genre, "rang": 0, "contenu": "{}" }).to_string();
        assert_eq!(rules.message(&page(), &body), None, "{genre}");
    }
    for source in
        ["alpaga-studio://localhost/index.html", "tauri://localhost/", "https://exemple.org/", "about:blank", ""]
    {
        assert_eq!(rules.message(source, &note), None, "{source}");
    }
}

/// Sans réseau déclaré : aucun serveur à l'ouverture, et `'self'` seul dans la
/// politique de contenu. Un fichier écrit non déclaré est refusé.
#[test]
fn ni_reseau_ni_fichier_hors_de_la_declaration() {
    let host = Host::parse("https://exemple.fr").unwrap();
    assert!(Rules::new(&NOTES, vec![host], Some("/absent".into()), Vec::new()).is_err());
    let file = Generated { path: "config.json", body: Vec::new() };
    assert!(Rules::new(&NOTES, Vec::new(), Some("/absent".into()), vec![file]).is_err());
    assert!(Rules::new(&NOTES, Vec::new(), None, Vec::new()).is_err());
    let policy = rules().csp(Some("abc"));
    assert!(policy.contains("connect-src 'self';") && policy.contains("script-src 'self' 'nonce-abc';"));
    assert!(policy.contains("style-src 'self';") && !policy.contains("blob:") && !policy.contains("wasm"));
}

/// Toutes les commandes du moteur, présentées au canal de l'onglet de test
/// sous toutes les formes plausibles : zéro acceptée, y compris enveloppées
/// dans un message « fiche », que cette intégration ne déclare pas.
#[test]
fn aucune_commande_du_moteur_ne_passe_par_le_canal() {
    let commands = commandes::commands(include_str!("../lib.rs"));
    assert!(commands.len() >= 100, "{} commandes lues dans lib.rs", commands.len());
    let unique: std::collections::BTreeSet<&str> = commands.iter().copied().collect();
    assert_eq!(unique.len(), commands.len(), "une commande est lue deux fois");
    let rules = rules();
    let mut accepted = Vec::new();
    for name in &commands {
        let wrapped = json!({ "cmd": name, "callback": 1, "error": 2, "payload": {} }).to_string();
        let forms = [
            json!({ "genre": name, "rang": 0, "contenu": "{}" }),
            json!({ "genre": "commande", "rang": 0, "contenu": name }),
            json!({ "genre": format!("plugin:{name}"), "rang": 0, "contenu": "{}" }),
            json!({ "cmd": name, "callback": 1, "error": 2, "payload": {} }),
            json!({ "cmd": name, "callback": 1, "error": 2, "payload": {}, "options": {}, "__TAURI_INVOKE_KEY__": "x" }),
            json!({ "genre": "note", "rang": 0, "contenu": "{}", "cmd": name }),
            json!({ "genre": "note", "rang": 0, "contenu": { "cmd": name } }),
            json!({ "genre": "fiche", "rang": 0, "contenu": wrapped }),
            json!([name]),
            json!(name),
        ];
        for body in forms {
            if rules.message(&page(), &body.to_string()).is_some() {
                accepted.push(format!("{name}\u{a0}: {body}"));
            }
        }
        // Aucun genre déclaré ne porte le nom d'une commande.
        assert!(!NOTES.messages.contains(name) && !STUDIO.messages.contains(name), "{name}");
    }
    assert_eq!(accepted, Vec::<String>::new());
}

/// La lecture de la liste des commandes : le dernier mot de chaque ligne.
#[test]
fn la_liste_des_commandes_se_lit_dans_lib_rs() {
    let source = "avant\n.invoke_handler(tauri::generate_handler![\n    session_state,\n    // un commentaire\n    matrix::edits::message_edit, // en fin de ligne\n    #[cfg(desktop)]\n    updates::check_update,\n    a::b, c::d,\n])\naprès, autre_chose,";
    assert_eq!(commandes::commands(source), ["session_state", "message_edit", "check_update", "b", "d"]);
    assert_eq!(commandes::commands("sans bloc"), Vec::<&str>::new());
}

/// La page rend le focus à la barre par le genre de la coque : depuis son
/// origine, et en deux mots. Aucune intégration ne peut déclarer ce genre.
#[test]
fn le_genre_de_la_coque_ne_dit_que_ses_mots() {
    let rules = rules();
    for (contenu, accepted) in [
        (FOCUS_START, true),
        (FOCUS_END, true),
        ("chat", false),
        ("notes", false),
        ("coque_activer", false),
        ("", false),
    ] {
        let body = json!({ "genre": SHELL_GENRE, "rang": 0, "contenu": contenu }).to_string();
        assert_eq!(rules.message(&page(), &body).is_some(), accepted, "{contenu}");
        assert!(rules.message("alpaga-studio://localhost/", &body).is_none());
    }
    let mut claiming = NOTES;
    claiming.messages = &[SHELL_GENRE];
    assert_eq!(claiming.faults(), ["genre de message réservé à la coque"]);
}

/// Le plein écran ne se demande que si la déclaration y a droit.
#[test]
fn le_plein_ecran_se_declare() {
    let asks = |integration: &'static Integration, source: &str| {
        let root = integration.folder.map(|_| "/absent".into());
        let rules = Rules::new(integration, Vec::new(), root, Vec::new()).unwrap();
        [FULLSCREEN_ON, FULLSCREEN_OFF].map(|word| {
            rules.message(source, &json!({ "genre": SHELL_GENRE, "rang": 0, "contenu": word }).to_string()).is_some()
        })
    };
    assert_eq!(asks(&TABLEAU, &format!("{}/index.html", TABLEAU.origin())), [true, true]);
    assert_eq!(asks(&TABLEAU, "https://exemple.org/"), [false, false]);
    assert_eq!(asks(&NOTES, &page()), [false, false]);
}

/// L'écoute d'ordres : ouverte sur demande pour l'onglet devant, et coupée par
/// la coque dès qu'il n'y est plus. La page n'a pas voix au chapitre.
#[test]
fn l_ecoute_ne_tient_que_devant() {
    use super::{NotListening, Stop};
    const EAR: Integration = {
        let mut integration = NOTES;
        integration.key = "oreille";
        integration.scheme = "alpaga-oreille";
        integration.permissions = &[Permission::Microphone];
        integration.listens = true;
        integration
    };
    assert_eq!(EAR.faults(), Vec::<String>::new());
    let mut deaf = NOTES;
    deaf.listens = true;
    assert_eq!(deaf.faults(), ["écoute sans la permission du micro"]);

    let shell = Shell::new();
    shell.reserve(&EAR, notes()).unwrap();
    shell.reserve(&NOTES, notes()).unwrap();
    // Le chat devant, un onglet qui ne le déclare pas : non.
    assert_eq!(shell.listen("oreille", false), Err(NotListening::NotFront));
    shell.bring("notes");
    assert_eq!(shell.listen("notes", false), Err(NotListening::NotFront));
    shell.bring("oreille");
    assert!(shell.listening().is_none() && shell.listen("oreille", false).is_ok());
    assert_eq!(shell.listening(), Some(("oreille", 1)));
    // Devant, rien ne le coupe sans le demander.
    assert!(shell.stop_listening(Stop::IfGone).is_none());
    // Demandé (bouton, trois minutes sans ordre, fenêtre réduite) : coupé, une fois.
    assert!(shell.stop_listening(Stop::Now).is_some() && shell.stop_listening(Stop::Now).is_none());

    // Tout ce qui le retire de devant le coupe : le chat (notification, lien,
    // ⌘1), un autre onglet, la fermeture demandée (croix, fenêtre fermée,
    // session finie, case décochée), un onglet qui prend le micro.
    let cutting: [fn(&Shell); 4] = [
        |shell| assert!(shell.bring(CHAT)),
        |shell| assert!(shell.bring("notes")),
        |shell| shell.0.lock().unwrap().tabs[0].closing = Some(false),
        |shell| assert!(shell.reserve(&STUDIO, notes()).is_ok()),
    ];
    for cut in cutting {
        shell.0.lock().unwrap().tabs[0].closing = None;
        shell.bring("oreille");
        shell.listen("oreille", false).unwrap();
        cut(&shell);
        assert_eq!(shell.stop_listening(Stop::IfGone).map(|(key, ..)| key), Some("oreille"));
        assert!(shell.listening().is_none());
    }
    // Un seul onglet à la fois tient le micro : il ne s'ouvre pas, même devant.
    shell.0.lock().unwrap().tabs[0].closing = None;
    shell.bring("oreille");
    assert_eq!(shell.listen("oreille", false), Err(NotListening::MicrophoneTaken));
    shell.finish("studio");
    assert!(shell.listen("oreille", false).is_ok());
    // Sa page finie, l'écoute l'est aussi.
    shell.finish("oreille");
    let _ = shell.stop_listening(Stop::IfGone);
    assert!(shell.listening().is_none());
}

/// Une page qui se recharge ne perd rien de ce que le moteur lui dit : c'est gardé,
/// puis rendu dans l'ordre, une fois. Une page refaite ne reçoit rien d'une autre.
#[test]
fn ce_qui_est_dit_a_une_page_qui_se_recharge_attend_son_retour() {
    let shell = Shell::new();
    shell.reserve(&NOTES, notes()).unwrap();
    assert_eq!(shell.hold("notes", "un".into()), Some("un".into()));
    shell.reload("notes");
    // Une seconde coupure n'efface pas ce qui attend déjà.
    assert_eq!(shell.hold("notes", "deux".into()), None);
    shell.reload("notes");
    assert_eq!(shell.hold("notes", "trois".into()), None);
    assert_eq!(shell.reloaded("notes"), ["deux", "trois"]);
    assert!(shell.reloaded("notes").is_empty());
    assert_eq!(shell.hold("notes", "quatre".into()), Some("quatre".into()));
    // Bornée : une page qui ne revient pas ne fait pas grossir la liste sans fin.
    shell.reload("notes");
    for _ in 0..100 {
        shell.hold("notes", "encore".into());
    }
    assert_eq!(shell.reloaded("notes").len(), MAX_WAITING);
    // Fermée pendant le rechargement, puis rouverte : page neuve, rien n'attend.
    shell.reload("notes");
    shell.hold("notes", "perdu".into());
    shell.finish("notes");
    shell.reserve(&NOTES, notes()).unwrap();
    assert!(shell.reloaded("notes").is_empty());
}

/// S'ouvrir seule demande une action qui ouvre, dans l'état vide.
#[test]
fn s_ouvrir_seule_demande_une_action() {
    assert_eq!(TABLEAU.faults(), Vec::<String>::new());
    let mut stuck = TABLEAU;
    stuck.empty.actions = &[];
    assert_eq!(stuck.faults(), ["s'ouvre seule, sans action pour l'ouvrir"]);
}

/// De tout ce que la page envoie, il ne reste que les messages acceptés, dans l'ordre.
#[test]
fn seuls_les_messages_acceptes_passent() {
    let rules = rules();
    let kept: Vec<Message> = [
        json!({ "genre": "note", "rang": 1, "contenu": "une" }),
        json!({ "genre": "fiche", "rang": 2, "contenu": "deux" }),
        json!({ "cmd": "send_message", "callback": 1, "error": 2, "payload": {} }),
        json!({ "genre": "note", "rang": 3, "contenu": "trois" }),
    ]
    .iter()
    .filter_map(|body| rules.message(&page(), &body.to_string()))
    .collect();
    assert_eq!(kept.iter().map(|message| message.contenu.as_str()).collect::<Vec<_>>(), ["une", "trois"]);
}

/// Le verrou ne porte qu'un `wry` : celui de Tauri, que la coque emploie aussi.
/// Deux versions, ce seraient deux moteurs de vue web dans l'app.
#[test]
fn le_verrou_ne_porte_qu_un_wry() {
    let lock = include_str!("../../Cargo.lock");
    let entries =
        lock.split("[[package]]").filter(|package| package.lines().any(|line| line == "name = \"wry\"")).count();
    assert_eq!(entries, 1, "le verrou porte {entries} entrées wry");
}

/// Ce que la barre reçoit : rien sans onglet ; sinon le chat d'abord, puis les
/// onglets dans leur ordre d'arrivée, chacun avec le titre et l'icône de sa
/// déclaration.
#[test]
fn la_liste_d_onglets_envoyee_a_la_barre() {
    let shell = Shell::new();
    assert_eq!(
        serde_json::to_value(shell.state()).unwrap(),
        json!({ "onglets": [], "actif": "chat", "pleinEcran": false })
    );
    // Rien à mettre devant tant qu'aucun onglet n'existe.
    assert!(!shell.bring("notes") && !shell.bring(CHAT) && !shell.covered());

    shell.reserve(&NOTES, notes()).unwrap();
    assert_eq!(
        serde_json::to_value(shell.state()).unwrap(),
        json!({
            "actif": "chat",
            "pleinEcran": false,
            "onglets": [
                {
                    "id": "chat", "integration": "chat", "titre": "Chat", "icone": "message", "etat": "actif",
                    "detail": null, "pastille": 0, "epingle": false, "epinglable": false, "fermable": false,
                    "fermeture": null, "apresFermeture": null, "alerte": null, "vide": null, "echec": null,
                },
                {
                    "id": "notes", "integration": "notes", "titre": "Notes", "icone": "message", "etat": "actif",
                    "detail": null, "pastille": 0, "epingle": false, "epinglable": true, "fermable": true,
                    "fermeture": null, "apresFermeture": null, "alerte": null, "vide": null, "echec": null,
                },
            ],
        })
    );
    shell.reserve(&STUDIO, notes()).unwrap();
    shell.reserve(&MEMO, notes()).unwrap();
    assert_eq!(ids(&shell), [CHAT, "notes", "studio", "memo"]);
    assert!(shell.bring("studio") && !shell.bring("studio") && shell.covered());
    assert_eq!(shell.state().actif, "studio");
    assert!(!shell.bring("absent"));
    assert_eq!(shell.state().actif, "studio");
    assert!(shell.bring(CHAT) && !shell.covered());
    // L'icône et l'épingle viennent de la déclaration.
    let state = shell.state();
    assert_eq!(state.onglets[2].icone, "video");
    assert!(state.onglets[2].epinglable && !state.onglets[3].epinglable);
}

/// Un seul exemplaire : la seconde page d'une même intégration est refusée,
/// et rien ne change dans la barre.
#[test]
fn un_seul_exemplaire_par_integration() {
    let shell = Shell::new();
    shell.reserve(&STUDIO, notes()).unwrap();
    assert!(matches!(shell.reserve(&STUDIO, notes()), Err(OpenError::AlreadyOpen)));
    assert_eq!(ids(&shell), [CHAT, "studio"]);
    // Une autre intégration n'est pas concernée.
    shell.reserve(&NOTES, notes()).unwrap();
    assert!(matches!(shell.reserve(&NOTES, notes()), Err(OpenError::AlreadyOpen)));
    assert_eq!(ids(&shell), [CHAT, "studio", "notes"]);
}

/// Une seule taille du texte, celle du chat : chaque page chargée la prend, celle
/// qui s'ouvre après aussi. Sans page, rien n'est à régler.
#[test]
fn les_pages_prennent_la_taille_du_texte_du_chat() {
    let shell = Shell::new();
    assert_eq!(shell.0.lock().unwrap().zoom, 1.0);
    // Aucun onglet, puis un onglet épinglé et vide : la valeur attend.
    assert_eq!(shell.zoomed(1.25), Vec::<&str>::new());
    assert!(shell.add_empty(&NOTES, notes(), true));
    assert_eq!(shell.zoomed(1.5), Vec::<&str>::new());
    assert_eq!(shell.0.lock().unwrap().zoom, 1.5);
    // Deux pages, dont une derrière : les deux suivent.
    shell.reserve(&NOTES, notes()).unwrap();
    shell.reserve(&STUDIO, notes()).unwrap();
    shell.bring(CHAT);
    assert_eq!(shell.zoomed(2.0), ["notes", "studio"]);
    // Une valeur absurde ne touche à rien.
    for absurd in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(shell.zoomed(absurd), Vec::<&str>::new());
    }
    assert_eq!(shell.0.lock().unwrap().zoom, 2.0);
}

/// La page apprend la taille du texte par un événement qui ne porte qu'un nombre : une fois
/// chargée, sur Mac comme sous Windows, puis à chaque changement, et après le réglage de sa vue.
#[test]
fn la_page_apprend_la_taille_du_texte() {
    for (zoom, number) in [(1.0, "1"), (1.1, "1.1"), (2.0, "2")] {
        assert_eq!(
            zoom_told(zoom),
            format!("window.dispatchEvent(new CustomEvent('alpaga-taille-du-texte', {{ detail: {number} }}))")
        );
    }
    let shell = include_str!("../coque.rs");
    let body = |name: &str| {
        let from = shell.find(name).unwrap();
        &shell[from..from + shell[from..].find("\n}\n").unwrap()]
    };
    assert!(body("pub fn page_ready(").contains("zoom_page(key, chat_zoom())"));
    assert!(body("pub fn zoomed(").contains("zoom_page(key, zoom)"));
    let page = body("fn zoom_page(");
    assert!(page.find("vue::zoom(").unwrap() < page.find("run(key, ").unwrap());
    // Une fois, dans ce que les deux vues partagent.
    assert_eq!(include_str!("vue.rs").matches("page_ready(app, key)").count(), 1);
    assert_eq!(include_str!("vue/webview2.rs").matches("page_ready").count(), 0);
}

/// Une page apprend qu'elle est devant quand elle finit de se charger, puis à chaque changement :
/// une valeur chacun, et rien quand rien ne change.
#[test]
fn la_page_apprend_si_son_onglet_est_devant() {
    assert_eq!(front_told(true), "window.dispatchEvent(new CustomEvent('alpaga-devant', { detail: true }))");
    let shell = Shell::new();
    shell.reserve(&NOTES, notes()).unwrap();
    shell.bring("notes");
    // Elle se charge encore : rien à lui dire, elle se croit hors champ.
    assert_eq!(shell.front_changes(), []);
    assert_eq!(shell.front_anew("notes"), Some(true));
    assert_eq!(shell.front_changes(), []);
    // Un autre onglet passe devant ; il se charge encore, lui.
    shell.reserve(&STUDIO, notes()).unwrap();
    shell.bring("studio");
    assert_eq!(shell.front_changes(), [("notes", false)]);
    assert_eq!(shell.front_changes(), []);
    assert_eq!(shell.front_anew("studio"), Some(true));
    // De l'un à l'autre, chacun entend le sien ; le chat devant, aucun ne l'est.
    shell.bring("notes");
    assert_eq!(shell.front_changes(), [("notes", true), ("studio", false)]);
    shell.bring(CHAT);
    assert_eq!(shell.front_changes(), [("notes", false)]);
    // Parti et revenu entre deux passages : rien n'a changé pour elle.
    shell.bring("studio");
    shell.bring(CHAT);
    assert_eq!(shell.front_changes(), []);
    // Rechargée, elle ne sait plus rien : on le lui redit, même inchangé.
    assert_eq!(shell.front_anew("notes"), Some(false));
    shell.bring("notes");
    assert_eq!(shell.front_changes(), [("notes", true)]);
    assert_eq!(shell.front_anew("notes"), Some(true));
    // Sa fermeture est demandée : elle n'est plus devant, même si son onglet l'est encore.
    shell.0.lock().unwrap().tabs[0].closing = Some(true);
    assert_eq!(shell.front_changes(), [("notes", false)]);
    assert_eq!(shell.front_anew("absent"), None);
}

/// Rouverte dans le même onglet, une page neuve ne doit rien à la précédente. Et chacun des trois
/// moments le dit : la page chargée, l'onglet qui change de place, la fermeture demandée.
#[test]
fn une_page_rouverte_apprend_de_nouveau_si_elle_est_devant() {
    let shell = Shell::new();
    shell.add_empty(&NOTES, notes(), true);
    shell.bring("notes");
    // Un onglet vide n'a pas de page.
    assert_eq!((shell.front_anew("notes"), shell.front_changes()), (None, vec![]));
    shell.reserve(&NOTES, notes()).unwrap();
    assert_eq!(shell.front_anew("notes"), Some(true));
    shell.finish("notes");
    assert_eq!(shell.front_changes(), []);
    shell.reserve(&NOTES, notes()).unwrap();
    shell.bring(CHAT);
    // Pas encore chargée : `front_anew` le lui dira.
    assert_eq!(shell.front_changes(), []);
    assert_eq!(shell.front_anew("notes"), Some(false));

    let source = include_str!("../coque.rs");
    let body = |name: &str| {
        let from = source.find(name).unwrap();
        &source[from..from + source[from..].find("\n}\n").unwrap()]
    };
    assert!(body("pub fn page_ready(").contains("SHELL.front_anew(key)"));
    assert!(body("fn apply(").contains("tell_front();"));
    assert!(body("pub fn request_close(").contains("run_on_main_thread(tell_front)"));
}

/// Rien n'est dit à une page qui n'a pas fini de charger : elle n'écoute peut-être pas encore.
/// Aucun script n'y va par un autre chemin, sinon il passerait devant ceux qui attendent.
#[test]
fn une_page_n_entend_la_coque_qu_une_fois_chargee() {
    assert_eq!(
        once_loaded("window.dire(1)"),
        "(() => { const run = () => { window.dire(1) }; \
         if (document.readyState === 'complete') run(); \
         else window.addEventListener('load', run, { once: true }); })()"
    );
    let shell = include_str!("../coque.rs");
    assert_eq!(shell.matches("vue::eval(").count(), 1);
    assert!(shell.contains("    vue::eval(key, &once_loaded(script));\n"));
    for (name, source) in [
        ("commandes.rs", include_str!("commandes.rs")),
        ("source.rs", include_str!("source.rs")),
        ("vue.rs", include_str!("vue.rs")),
        ("webview2.rs", include_str!("vue/webview2.rs")),
    ] {
        assert!(!source.contains("vue::eval("), "{name}");
    }
}

/// Sous Windows, le chat n'est écouté que par la vue d'un onglet qui s'ouvre : ni au
/// lancement, ni dans un réglage.
#[test]
fn sans_onglet_le_zoom_du_chat_n_est_pas_ecoute() {
    let windows = include_str!("vue/webview2.rs");
    let build = &windows[windows.find("pub fn build(").unwrap()..windows.find("unsafe fn close_doors(").unwrap()];
    assert_eq!(windows.matches("follow_chat_zoom(").count(), 2, "sa définition et un appel");
    assert_eq!(build.matches("follow_chat_zoom(").count(), 1);
    for (name, source) in [("coque.rs", include_str!("../coque.rs")), ("lib.rs", include_str!("../lib.rs"))] {
        assert!(!source.contains("ZoomFactor") && !source.contains("follow_chat_zoom"), "{name}");
    }
}

/// Une page rouverte n'est plus celle qu'on fermait. Le délai de fermeture de la
/// première, ou un rappel de sa vue arrivé en retard, ne ferme pas la seconde,
/// onglet épinglé ou non.
#[test]
fn une_page_rouverte_n_est_pas_celle_qu_on_fermait() {
    for pinned in [false, true] {
        let shell = Shell::new();
        let first = shell.reserve(&STUDIO, notes()).unwrap();
        shell.pin("studio", pinned);
        assert!(shell.finish_page("studio", first).is_some());
        // Déjà finie : une fois, pas deux.
        assert!(shell.finish_page("studio", first).is_none());
        let second = shell.reserve(&STUDIO, notes()).unwrap();
        assert!(second != first && shell.finish_page("studio", first).is_none());
        assert!(shell.is_loaded("studio") && shell.finish_page("studio", second).is_some());
        assert!(!shell.is_loaded("studio"));
    }
}

/// Ce qu'une intégration annonce : occupée, fermer dit ce que cela entraîne ;
/// le détail et l'alerte sont ses mots à elle, sur son onglet seulement.
#[test]
fn ce_qu_un_onglet_dit_de_lui() {
    let shell = Shell::new();
    shell.reserve(&STUDIO, notes()).unwrap();
    shell.reserve(&NOTES, notes()).unwrap();
    let waiting = Status { busy: false, detail: Some("en préparation".into()), alert: None };
    shell.note("studio", waiting);
    let tab = shell.state().onglets[1].clone();
    assert_eq!(
        (tab.etat, tab.detail.as_deref(), tab.fermeture, tab.apres_fermeture),
        (Phase::Actif, Some("en préparation"), None, None)
    );

    let busy =
        Status { busy: true, detail: Some("en cours, micro ouvert".into()), alert: Some("une piste muette".into()) };
    shell.note("studio", busy.clone());
    let tab = shell.state().onglets[1].clone();
    assert_eq!(tab.etat, Phase::Occupe);
    assert_eq!((tab.fermeture, tab.apres_fermeture), (Some("et arrêter"), Some("enregistrement arrêté")));
    assert_eq!(tab.alerte.as_deref(), Some("une piste muette"));
    // L'autre onglet n'en porte rien ; occupé, il ne dit rien de plus à la fermeture.
    shell.note("notes", busy);
    let other = shell.state().onglets[2].clone();
    assert_eq!((other.etat, other.fermeture), (Phase::Occupe, None));
    // L'état d'un onglet absent ne s'écrit nulle part.
    shell.note("absent", Status::default());
    assert_eq!(STUDIO.busy_closing, Some(Closing { gesture: "et arrêter", done: "enregistrement arrêté" }));
}

/// Après une fermeture, l'onglet devant devient son voisin de gauche, donc le
/// chat en dernier recours ; le dernier onglet emporte la barre.
#[test]
fn fermer_met_le_voisin_de_gauche_devant() {
    let shell = Shell::new();
    for integration in [&NOTES, &STUDIO, &MEMO] {
        shell.reserve(integration, notes()).unwrap();
    }
    shell.bring("memo");
    assert!(shell.finish("memo").is_some());
    assert_eq!((ids(&shell), shell.state().actif), (vec![CHAT, "notes", "studio"], "studio"));
    // Un onglet qui n'est pas devant se ferme sans changer celui qui l'est.
    assert!(shell.finish("notes").is_some());
    assert_eq!((ids(&shell), shell.state().actif), (vec![CHAT, "studio"], "studio"));
    assert!(shell.finish("studio").is_some());
    assert_eq!(
        serde_json::to_value(shell.state()).unwrap(),
        json!({ "onglets": [], "actif": "chat", "pleinEcran": false })
    );
    assert!(!shell.covered());
    // Rien à finir deux fois.
    assert!(shell.finish("studio").is_none());
}

/// Épinglé, un onglet revient au lancement suivant, vide : aucune page
/// chargée, aucune vue, le chat devant. L'épingle se garde dans un fichier qui
/// ne porte que la clé de l'intégration.
#[test]
fn un_onglet_epingle_revient_vide_au_lancement() {
    // Premier lancement : on ouvre, on épingle.
    let shell = Shell::new();
    shell.reserve(&NOTES, notes()).unwrap();
    assert!(shell.pin("notes", true) && !shell.pin("notes", true));
    let mut pins = Pins::default();
    pins.set("notes", true);
    assert_eq!(String::from_utf8(pins.write()).unwrap(), r#"{"epingles":["notes"]}"#);

    // Lancement suivant : le fichier est relu.
    let pins = Pins::read(&pins.write());
    let mut settings = Settings::default();
    settings.set("notes", true);
    let shell = Shell::new();
    shell.restore(&pins, &settings, registry());
    let state = shell.state();
    assert_eq!((ids(&shell), state.actif), (vec![CHAT, "notes"], CHAT));
    let tab = &state.onglets[1];
    assert_eq!((tab.etat, tab.epingle, tab.detail.as_deref()), (Phase::Vide, true, None));
    assert_eq!(tab.vide.as_ref().map(|empty| empty.phrase.as_str()), Some("Aucune note ouverte."));
    assert_eq!(tab.vide.as_ref().map(|empty| empty.actions.len()), Some(1));
    // Ni page ni vue : rien n'est chargé, rien ne rend le focus, rien ne recouvre le chat.
    assert!(shell.loaded().is_empty() && shell.front_view().is_none() && !shell.covered());
    // Une seule fois par lancement.
    shell.restore(&pins, &settings, registry());
    assert_eq!(ids(&shell), [CHAT, "notes"]);

    // Ouvrir sa page le garde à sa place, épinglé ; la finir le ramène à l'état vide.
    shell.reserve(&MEMO, notes()).unwrap();
    shell.reserve(&NOTES, notes()).unwrap();
    shell.bring("notes");
    assert_eq!(ids(&shell), [CHAT, "notes", "memo"]);
    assert_eq!((shell.state().onglets[1].etat, shell.state().onglets[1].epingle), (Phase::Actif, true));
    assert_eq!(shell.front_view(), Some("notes"));
    assert!(shell.finish("notes").is_some());
    let state = shell.state();
    assert_eq!((ids(&shell), state.actif, state.onglets[1].etat), (vec![CHAT, "notes", "memo"], "notes", Phase::Vide));
    assert!(shell.front_view().is_none() && shell.covered());

    // Le fermer le ferme et le désépingle : il ne reviendra pas.
    assert!(shell.pin("notes", false));
    assert!(shell.remove("notes"));
    assert_eq!((ids(&shell), shell.state().actif), (vec![CHAT, "memo"], CHAT));
    let mut pins = pins;
    pins.set("notes", false);
    let shell = Shell::new();
    shell.restore(&Pins::read(&pins.write()), &settings, registry());
    assert!(shell.state().onglets.is_empty());
}

/// Réglage éteint : rien, même avec un onglet épinglé gardé d'une fois
/// précédente. Une clé inconnue de l'app, ou d'une intégration qui ne
/// s'épingle pas, ne refait pas d'onglet non plus.
#[test]
fn reglage_eteint_aucun_onglet_epingle_ne_revient() {
    let mut pins = Pins::default();
    for key in ["notes", "studio", "memo", "inconnue"] {
        pins.set(key, true);
    }
    let shell = Shell::new();
    shell.restore(&pins, &Settings::default(), registry());
    assert_eq!(
        serde_json::to_value(shell.state()).unwrap(),
        json!({ "onglets": [], "actif": "chat", "pleinEcran": false })
    );

    // Tout allumé : les deux qui s'épinglent, dans l'ordre du fichier.
    let mut settings = Settings::default();
    for key in ["notes", "studio", "memo", "inconnue"] {
        settings.set(key, true);
    }
    let shell = Shell::new();
    shell.restore(&pins, &settings, registry());
    assert_eq!(ids(&shell), [CHAT, "notes", "studio"]);
    // Rallumée en cours de route : l'onglet épinglé revient, une fois.
    let shell = Shell::new();
    assert!(
        shell.add_empty(&STUDIO, notes(), true)
            && !shell.add_empty(&STUDIO, notes(), true)
            && !shell.add_empty(&MEMO, notes(), true)
    );
    assert_eq!(shell.state().onglets[1].etat, Phase::Vide);
}

/// Fermer la page d'un onglet épinglé parce qu'on ferme l'onglet : il s'en va.
/// Parce que sa page a fini d'elle-même : il reste, vide.
#[test]
fn un_onglet_epingle_ne_reste_que_si_sa_page_finit_seule() {
    let shell = Shell::new();
    shell.reserve(&STUDIO, notes()).unwrap();
    shell.pin("studio", true);
    shell.0.lock().unwrap().tabs[0].closing = Some(false);
    assert!(shell.finish("studio").is_some());
    assert_eq!(shell.state().onglets[1].etat, Phase::Vide);
    // Un onglet vide ne se « finit » pas, il se retire.
    assert!(shell.finish("studio").is_none());

    shell.reserve(&STUDIO, notes()).unwrap();
    shell.0.lock().unwrap().tabs[0].closing = Some(true);
    assert!(shell.finish("studio").is_some());
    assert!(shell.state().onglets.is_empty());
    // Une page chargée ne se retire pas sans finir.
    shell.reserve(&STUDIO, notes()).unwrap();
    assert!(!shell.remove("studio"));
    assert_eq!(ids(&shell), [CHAT, "studio"]);
}

/// Une page qui ne s'ouvre pas : l'onglet qui a sa place sans page reste, vide, et
/// dit pourquoi jusqu'à l'essai suivant. Les autres s'en vont.
#[test]
fn un_echec_d_ouverture_se_dit_dans_l_onglet() {
    let shell = Shell::new();
    shell.reserve(&TABLEAU, notes()).unwrap();
    shell.fail("tableau", "trop ancien".into());
    let tab = shell.state().onglets.remove(1);
    assert_eq!((tab.etat, tab.echec.as_deref()), (Phase::Vide, Some("trop ancien")));
    // Un nouvel essai l'efface.
    shell.reserve(&TABLEAU, notes()).unwrap();
    assert_eq!(shell.state().onglets[1].echec, None);

    let shell = Shell::new();
    shell.reserve(&STUDIO, notes()).unwrap();
    shell.fail("studio", "trop ancien".into());
    assert!(shell.state().onglets.is_empty());
}

/// S'ouvrir sans contexte : une déclaration le dit, et doit alors de quoi
/// s'ouvrir. Son onglet arrive vide, sans épingle, le chat devant ; les autres
/// n'ont d'onglet vide qu'épinglés.
#[test]
fn une_integration_qui_s_ouvre_seule_a_son_onglet_vide() {
    let mut alone = NOTES;
    alone.opens_alone = true;
    assert_eq!(alone.faults(), ["s'ouvre seule, sans action pour l'ouvrir"]);
    let shell = Shell::new();
    assert!(!shell.add_empty(&NOTES, notes(), false) && !shell.add_empty(&STUDIO, notes(), false));
    assert!(shell.add_empty(&TABLEAU, notes(), false) && !shell.add_empty(&TABLEAU, notes(), false));
    let state = shell.state();
    let tab = &state.onglets[1];
    assert_eq!((tab.id, tab.titre, tab.icone, tab.etat), ("tableau", "Tableau", "grille", Phase::Vide));
    assert!(!tab.epingle && tab.epinglable && state.actif == CHAT && !shell.covered());
    assert_eq!(tab.vide.as_ref().unwrap().actions[0].id, "ouvrir");
    // Ouvert puis fini sans épingle, il s'en va.
    shell.reserve(&TABLEAU, notes()).unwrap();
    assert!(shell.is_loaded("tableau") && shell.finish("tableau").is_some());
    assert!(shell.state().onglets.is_empty());
}

/// Le plein écran : refusé par défaut, donné au seul onglet devant dont la
/// déclaration y a droit, et retiré dès qu'il n'y est plus.
#[test]
fn le_plein_ecran_ne_tient_que_devant() {
    let blank = Integration::new("vide", "alpaga-vide");
    assert!(!blank.fullscreen && !STUDIO.fullscreen && !NOTES.fullscreen);
    let shell = Shell::new();
    shell.reserve(&TABLEAU, notes()).unwrap();
    shell.reserve(&NOTES, notes()).unwrap();
    // Le chat devant, puis un onglet sans ce droit : non.
    assert!(!shell.enter_full("tableau"));
    shell.bring("notes");
    assert!(!shell.enter_full("notes") && !shell.enter_full("tableau") && !shell.enter_full("absent"));
    shell.bring("tableau");
    assert!(shell.enter_full("tableau") && !shell.enter_full("tableau"));
    assert!(shell.state().plein_ecran && !shell.gives_back("tableau"));
    // Tant qu'il est devant, rien ne l'en sort sans le demander.
    assert_eq!(shell.leave_full(true), None);
    assert_eq!(shell.leave_full(false), Some("tableau"));
    assert!(!shell.state().plein_ecran && shell.gives_back("tableau") && shell.leave_full(false).is_none());

    // Tout ce qui le retire de devant l'en sort : le chat, un autre onglet, la
    // fermeture demandée, la page finie.
    let leaving: [fn(&Shell); 4] = [
        |shell| assert!(shell.bring(CHAT)),
        |shell| assert!(shell.bring("notes")),
        |shell| shell.0.lock().unwrap().tabs[0].closing = Some(true),
        |shell| assert!(shell.finish("tableau").is_some()),
    ];
    for leave in leaving {
        shell.0.lock().unwrap().tabs[0].closing = None;
        shell.bring("tableau");
        assert!(shell.enter_full("tableau"));
        leave(&shell);
        assert_eq!(shell.leave_full(true), Some("tableau"));
        assert!(!shell.state().plein_ecran);
    }
}

/// La page ouverte au lancement se voit proposer tout l'écran une fois, chargée et devant,
/// dans quelque ordre que cela arrive. Rien ne le lui repropose ensuite.
#[test]
fn le_plein_ecran_du_lancement_se_propose_une_fois() {
    let started = || {
        let shell = Shell::new();
        shell.add_empty(&TABLEAU, notes(), true);
        shell.launching("tableau", true);
        // Vide, elle n'a rien à demander.
        assert!(!shell.take_offer("tableau"));
        shell.reserve(&TABLEAU, notes()).unwrap();
        shell
    };
    // Chargée avant de passer devant, ou après.
    let shell = started();
    shell.front_anew("tableau");
    assert!(!shell.take_offer("tableau"));
    shell.bring("tableau");
    assert!(shell.take_offer("tableau") && !shell.take_offer("tableau"));
    let shell = started();
    shell.bring("tableau");
    assert!(!shell.take_offer("tableau"));
    shell.front_anew("tableau");
    assert!(shell.take_offer("tableau"));
    // Sortie du plein écran, rechargée, ou retrouvée après le chat : plus rien.
    assert!(shell.enter_full("tableau") && shell.leave_full(false).is_some());
    shell.front_anew("tableau");
    assert!(!shell.take_offer("tableau"));
    shell.bring(CHAT);
    shell.bring("tableau");
    assert!(!shell.take_offer("tableau"));

    // Autre chose est passé devant, ou la page a fini, avant qu'elle soit chargée.
    let leaving: [fn(&Shell); 3] = [
        |shell| assert!(shell.bring(CHAT)),
        |shell| assert!(shell.finish("tableau").is_some()),
        |shell| shell.launching("tableau", false),
    ];
    for leave in leaving {
        let shell = started();
        shell.bring("tableau");
        leave(&shell);
        let _ = shell.reserve(&TABLEAU, notes());
        shell.bring("tableau");
        shell.front_anew("tableau");
        assert!(!shell.take_offer("tableau"));
    }
    // Ouverte par un clic, on ne lui propose rien.
    let shell = Shell::new();
    shell.reserve(&TABLEAU, notes()).unwrap();
    shell.bring("tableau");
    shell.front_anew("tableau");
    assert!(!shell.take_offer("tableau"));
}

/// Joue `round` 100 000 fois, ou pendant deux secondes sur une machine lente, et `beside` sans arrêt
/// dans un autre fil.
fn while_repeating(beside: impl Fn() + Sync, round: impl Fn(u32)) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let over = AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !over.load(Ordering::Relaxed) {
                beside();
            }
        });
        let start = std::time::Instant::now();
        let rounds =
            || (0..100_000).take_while(|_| start.elapsed() < std::time::Duration::from_secs(2)).for_each(&round);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(rounds));
        over.store(true, Ordering::Relaxed);
        result
    });
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// L'onglet change pendant que sa page demande tout l'écran. Quel que soit celui qui passe le
/// premier, elle ne le garde pas derrière : il lui est refusé, ou la sortie qui suit le changement
/// le lui reprend.
#[test]
fn le_plein_ecran_ne_se_donne_pas_derriere_un_onglet_qui_change() {
    let shell = Shell::new();
    shell.reserve(&TABLEAU, notes()).unwrap();
    let ask = || {
        let _ = shell.enter_full("tableau");
    };
    while_repeating(ask, |round| {
        shell.bring("tableau");
        shell.bring(CHAT);
        shell.leave_full(true);
        for _ in 0..5 {
            assert_eq!(shell.full(), None, "tour {round}");
        }
    });
}

/// Une sortie partie quand l'onglet était derrière ne lui reprend pas l'écran reçu une fois
/// revenu devant.
#[test]
fn une_sortie_ne_se_fie_pas_a_l_onglet_d_avant() {
    let shell = Shell::new();
    shell.reserve(&TABLEAU, notes()).unwrap();
    let leave = || {
        let _ = shell.leave_full(true);
    };
    while_repeating(leave, |round| {
        shell.bring(CHAT);
        shell.leave_full(false);
        shell.bring("tableau");
        assert!(shell.enter_full("tableau"), "tour {round}");
        for _ in 0..5 {
            assert_eq!(shell.full(), Some("tableau"), "tour {round}");
        }
    });
}

/// Le menu de l'app : aller à l'onglet n, le chat en premier ; suivant et
/// précédent tournent. Sans onglet, rien.
#[test]
fn le_menu_va_a_l_onglet_n_et_tourne() {
    let shell = Shell::new();
    assert_eq!((shell.at(1), shell.at(2), shell.step(true), shell.step(false)), (None, None, None, None));
    shell.reserve(&NOTES, notes()).unwrap();
    shell.reserve(&STUDIO, notes()).unwrap();
    assert_eq!(
        (shell.at(0), shell.at(1), shell.at(2), shell.at(3), shell.at(4)),
        (None, Some(CHAT), Some("notes"), Some("studio"), None)
    );
    assert_eq!((shell.step(true), shell.step(false)), (Some("notes"), Some("studio")));
    shell.bring("studio");
    assert_eq!((shell.step(true), shell.step(false)), (Some(CHAT), Some("notes")));
}

/// La page d'un onglet ne peut que rendre le focus à la barre, et seulement
/// quand elle l'a : devant, avec sa page chargée. Elle ne le prend jamais par
/// ce chemin.
#[test]
fn une_page_ne_peut_que_rendre_le_focus() {
    let shell = Shell::new();
    shell.reserve(&NOTES, notes()).unwrap();
    shell.reserve(&STUDIO, notes()).unwrap();
    // Le chat devant : aucune page n'a le focus à rendre.
    assert!(!shell.gives_back("notes") && !shell.gives_back("studio") && !shell.gives_back(CHAT));
    shell.bring("studio");
    assert!(shell.gives_back("studio") && !shell.gives_back("notes") && !shell.gives_back("absent"));
    // Un onglet vide, même devant, n'a pas de page.
    shell.pin("studio", true);
    shell.finish("studio");
    assert_eq!(shell.state().actif, "studio");
    assert!(!shell.gives_back("studio"));
}

/// Le micro et la caméra ne s'ouvrent que là où l'app est consultée : ailleurs
/// (macOS 11), pas d'onglet pour qui les demande, et rien de changé pour les autres.
#[test]
fn sans_moyen_de_refuser_le_micro_pas_d_onglet_qui_le_demande() {
    const CAMERA: Integration = {
        let mut integration = NOTES;
        integration.permissions = &[Permission::Camera];
        integration
    };
    for asking in [&STUDIO, &CAMERA] {
        assert!(suits(asking, true, true).is_ok() && suits(asking, false, true).is_err(), "{}", asking.key);
        // Rien à couper pour elles : la coque ne les écoute pas.
        assert!(suits(asking, true, false).is_ok(), "{}", asking.key);
    }
    assert!(suits(&NOTES, false, false).is_ok() && suits(&TABLEAU, false, false).is_ok());
    let mut ear = STUDIO;
    ear.listens = true;
    assert!(suits(&ear, true, true).is_ok() && suits(&ear, true, false).is_err());
    // Ce Mac sait refuser le micro et le couper ; les systèmes sans onglet, non.
    assert_eq!(can_listen(), cfg!(any(target_os = "macos", windows)));
}

/// L'onglet d'essai, avec le droit d'écouter au micro.
const EAR: Integration = {
    let mut integration = TABLEAU;
    integration.permissions = &[Permission::Microphone];
    integration.listens = true;
    integration
};

/// L'onglet change pendant que l'écoute s'ouvre, comme quand la personne clique sur le chat juste
/// après « Parler ». Quel que soit celui qui passe le premier, le micro ne reste pas ouvert
/// derrière : l'écoute ne s'ouvre pas, ou la coupure qui suit le changement la trouve.
#[test]
fn l_ecoute_ne_s_ouvre_pas_derriere_un_onglet_qui_change() {
    use super::Stop;
    let shell = Shell::new();
    shell.reserve(&EAR, notes()).unwrap();
    let speak = || {
        let _ = shell.listen("tableau", false);
    };
    while_repeating(speak, |round| {
        shell.bring("tableau");
        shell.bring(CHAT);
        shell.stop_listening(Stop::IfGone);
        for _ in 0..5 {
            assert_eq!(shell.listening(), None, "tour {round}");
        }
    });
}

/// Une coupure partie quand l'onglet était derrière ne coupe pas l'écoute ouverte une fois qu'il
/// est revenu devant.
#[test]
fn une_coupure_ne_se_fie_pas_a_l_onglet_d_avant() {
    use super::Stop;
    let shell = Shell::new();
    shell.reserve(&EAR, notes()).unwrap();
    let cut = || {
        let _ = shell.stop_listening(Stop::IfGone);
    };
    while_repeating(cut, |round| {
        shell.bring(CHAT);
        shell.stop_listening(Stop::Now);
        shell.bring("tableau");
        let turn = shell.listen("tableau", false).unwrap();
        for _ in 0..5 {
            assert_eq!(shell.listening(), Some(("tableau", turn)), "tour {round}");
        }
    });
}

/// Chaque écoute a son numéro. Une minuterie ou une veille en retard ne coupe pas la suivante.
#[test]
fn une_coupure_en_retard_ne_coupe_pas_l_ecoute_suivante() {
    use super::Stop;
    let shell = Shell::new();
    shell.reserve(&EAR, notes()).unwrap();
    shell.bring("tableau");
    let first = shell.listen("tableau", false).unwrap();
    assert_eq!(shell.stop_listening(Stop::Turn(first)).map(|(_, turn, _)| turn), Some(first));
    let second = shell.listen("tableau", false).unwrap();
    assert!(second != first && shell.stop_listening(Stop::Turn(first)).is_none());
    assert_eq!(shell.listening(), Some(("tableau", second)));
}

/// Pas d'écoute pendant un message vocal du chat ; elle s'ouvre dès qu'il est fini.
#[test]
fn un_message_vocal_du_chat_passe_avant_l_ecoute() {
    use super::NotListening;
    let shell = Shell::new();
    shell.reserve(&EAR, notes()).unwrap();
    shell.bring("tableau");
    assert_eq!(shell.listen("tableau", true), Err(NotListening::Recording));
    assert!(shell.listening().is_none() && shell.listen("tableau", false).is_ok());
}

/// Personne ne l'a fermée : poste en veille, session verrouillée, fenêtre réduite ou masquée,
/// ou au bout de trente minutes, l'écoute se coupe.
#[test]
fn une_ecoute_ne_dure_pas_sans_personne() {
    use super::{MAX_LISTENING, Seen, must_stop};
    let second = Duration::from_secs(1);
    let good = Seen { gap: second, attended: true, hidden: false, since: MAX_LISTENING - second };
    assert_eq!(must_stop(good), None);
    assert_eq!(must_stop(Seen { gap: 5 * second, ..good }), None);
    assert_eq!(must_stop(Seen { gap: 6 * second, ..good }), Some("poste mis en veille"));
    assert_eq!(must_stop(Seen { attended: false, ..good }), Some("session verrouillée ou quittée"));
    assert_eq!(must_stop(Seen { hidden: true, ..good }), Some("fenêtre réduite ou masquée"));
    assert_eq!(must_stop(Seen { since: MAX_LISTENING, ..good }), Some("trente minutes d’écoute"));
    assert_eq!(MAX_LISTENING, 1800 * second);
}

const NEVER: u64 = u64::MAX;

/// Quand la session et la fenêtre ont été relues, et ce qui a coupé. En millisecondes, à une
/// horloge que seules les pauses font avancer. `closes` : l'écoute se ferme ; `leaves` : la
/// session part ; `hides` : la fenêtre se masque ; `slow` : le temps qu'elle met à répondre.
async fn watched(closes: u64, leaves: u64, hides: u64, slow: u64) -> (Vec<u64>, Vec<u64>, Option<&'static str>) {
    use std::cell::{Cell, RefCell};
    let (clock, sessions, windows) = (Cell::new(0), RefCell::new(vec![]), RefCell::new(vec![]));
    let waiting = RefCell::new(vec![]);
    let answer = || {
        for (asked, answer) in waiting.borrow_mut().extract_if(.., |(asked, _)| clock.get() - *asked >= slow) {
            let answer: tokio::sync::oneshot::Sender<bool> = answer;
            answer.send(asked >= hides).unwrap();
        }
    };
    let watch = super::watch(
        async |pause| {
            clock.set(clock.get() + pause.as_millis() as u64);
            answer();
        },
        || clock.get() < closes,
        || {
            sessions.borrow_mut().push(clock.get());
            clock.get() < leaves
        },
        || {
            let (sender, asked) = tokio::sync::oneshot::channel();
            windows.borrow_mut().push(clock.get());
            waiting.borrow_mut().push((clock.get(), sender));
            assert_eq!(waiting.borrow().len(), 1, "deux questions à la fois");
            answer();
            asked
        },
    );
    let why = tokio::time::timeout(Duration::from_secs(5), watch).await.expect("la garde attend la fenêtre");
    (sessions.into_inner(), windows.into_inner(), why)
}

/// Pendant une écoute, la session se relit quatre fois par seconde, et la fenêtre une fois. Dès
/// que l'écoute se ferme, plus rien ne se relit.
#[tokio::test]
async fn la_session_se_relit_quatre_fois_par_seconde() {
    let watched = async |closes, leaves, hides| watched(closes, leaves, hides, 0).await;
    let quarters: Vec<_> = (1..=10).map(|quarter| quarter * 250).collect();
    // Fermée à 2,6 s : la relecture suivante n'a pas lieu.
    assert_eq!(watched(2_600, NEVER, NEVER).await, (quarters, vec![1_000, 2_000], None));
    assert_eq!(watched(0, 0, 0).await, (vec![], vec![], None));
    // Session verrouillée à 1,1 s, puis fenêtre masquée à 1,1 s.
    let (sessions, _, why) = watched(NEVER, 1_100, NEVER).await;
    assert_eq!((sessions.last(), why), (Some(&1_250), Some("session verrouillée ou quittée")));
    // La réponse de la fenêtre se lit au tour suivant.
    let (sessions, windows, why) = watched(NEVER, NEVER, 1_100).await;
    assert_eq!((windows, why), (vec![1_000, 2_000], Some("fenêtre réduite ou masquée")));
    assert_eq!(sessions.last(), Some(&2_250));
}

/// Une fenêtre qui tarde à répondre, ou ne répond jamais, ne retient ni la lecture de la session
/// ni sa coupure. Une seule question l'attend à la fois. Sa réponse tardive coupe encore.
#[tokio::test]
async fn une_fenetre_muette_ne_retient_pas_la_coupure() {
    let (sessions, windows, why) = watched(NEVER, 5_100, NEVER, NEVER).await;
    assert_eq!(sessions, (1..=21).map(|quarter| quarter * 250).collect::<Vec<_>>());
    assert_eq!((windows, why), (vec![1_000], Some("session verrouillée ou quittée")));
    // 2,3 s pour répondre : lue à 3,5 s, puis redemandée au rythme d'avant.
    assert_eq!(watched(7_100, NEVER, NEVER, 2_300).await.1, vec![1_000, 4_000, 7_000]);
    let (sessions, windows, why) = watched(NEVER, NEVER, 1_000, 2_300).await;
    assert_eq!((sessions.last(), windows), (Some(&3_500), vec![1_000]));
    assert_eq!(why, Some("fenêtre réduite ou masquée"));
}

/// Une question perdue sans réponse : dans le doute, l'écoute se coupe.
#[tokio::test]
async fn une_question_perdue_coupe_l_ecoute() {
    let lost = || tokio::sync::oneshot::channel().1;
    let why = super::watch(async |_| (), || true, || true, lost).await;
    assert_eq!(why, Some("fenêtre réduite ou masquée"));
}

/// Un micro coupé se prouve : sans preuve, la page se ferme, et l'onglet dit pourquoi. Une
/// page rouverte ou un micro rouvert entre-temps ne paient pas pour la précédente.
#[test]
fn un_micro_qui_ne_se_coupe_pas_ferme_la_page() {
    use super::Stop;
    let shell = Shell::new();
    let page = shell.reserve(&EAR, notes()).unwrap();
    assert_eq!(shell.page("tableau"), Some(page));
    shell.bring("tableau");
    let turn = shell.listen("tableau", false).unwrap();
    // Le micro est ouvert parce que la personne écoute : rien à prouver.
    assert_eq!(shell.still_captures("tableau", page, turn, true), None);
    shell.stop_listening(Stop::Now).unwrap();
    for captures in [true, false] {
        assert_eq!(shell.still_captures("tableau", page, turn, captures), Some(captures));
    }
    // Rechargée pour couper : la preuve est son retour.
    shell.reload("tableau");
    assert_eq!(shell.still_captures("tableau", page, turn, false), Some(true));
    shell.reloaded("tableau");
    assert_eq!(shell.still_captures("tableau", page, turn, false), Some(false));

    assert_eq!(shell.still_captures("tableau", page + 1, turn, true), None);
    assert!(shell.fail_page("tableau", page + 1, "non".into()).is_none());
    assert!(shell.fail_page("tableau", page, "micro".into()).is_some());
    assert_eq!((shell.page("tableau"), shell.listening()), (None, None));
    assert_eq!(shell.0.lock().unwrap().tabs[0].failure.as_deref(), Some("micro"));
    let next = shell.reserve(&EAR, notes()).unwrap();
    assert!(next != page && shell.still_captures("tableau", page, turn, true).is_none());
}

/// Une coupure lente mais réussie ne ferme pas la page. Une coupure qui ne prend jamais la
/// ferme, au bout du temps laissé et pas avant.
#[test]
fn une_coupure_lente_ne_ferme_pas_la_page() {
    use super::{BY_RELOADING, IN_PLACE, Muting, Patience, Step};
    const LATER: Step = Step::Later(Duration::from_secs(1));
    // Relu toutes les 100 ms, avec un micro ouvert aux instants que dit `open` : le dernier
    // pas, son heure, et le nombre de fois où la coupure est refaite.
    let play = |patience: Patience, open: fn(u64) -> bool| {
        let start = std::time::Instant::now();
        let (mut muting, mut again) = (Muting::new(start), 0);
        for at in (0..).step_by(100) {
            match muting.next(Some(open(at)), start + Duration::from_millis(at), patience) {
                Step::Wait => {}
                Step::Again => again += 1,
                end => return (end, at, again),
            }
        }
        unreachable!()
    };
    // Sous Windows, la page rechargée revient en 9,9 s ; ou jamais.
    assert_eq!(play(BY_RELOADING, |at| at < 9_900), (Step::Done, 9_900, 99));
    assert_eq!(play(BY_RELOADING, |_| true), (Step::Close, 10_000, 100));
    // Sur Mac, WebKit dit le micro ouvert 3 s de trop ; ou il ne se coupe jamais.
    assert_eq!(play(IN_PLACE, |at| at < 3_000), (LATER, 5_000, 30));
    assert_eq!(play(IN_PLACE, |_| true), (Step::Close, 5_000, 50));
    // Le micro s'ouvre après la coupure : recoupé. S'il y reste, la page se ferme.
    assert_eq!(play(IN_PLACE, |at| (300..500).contains(&at)), (LATER, 5_000, 2));
    assert_eq!(play(IN_PLACE, |at| at >= 4_900), (Step::Close, 9_900, 50));
    // La personne a rouvert, ou la page a fini : plus rien à prouver.
    let now = std::time::Instant::now();
    assert_eq!(Muting::new(now).next(None, now, IN_PLACE), Step::Done);
}

/// Sur Mac, l'état se relit encore après les premières secondes, une fois par seconde : un micro
/// rouvert à 8 s se recoupe. S'il reste ouvert, la page se ferme cinq secondes plus tard.
#[test]
fn un_micro_rouvert_plus_tard_se_recoupe() {
    use super::{IN_PLACE, Muting, Step};
    // Relu au rythme que dit chaque pas, pendant 30 s : l'heure de chaque coupure refaite, et
    // celle où la page se ferme.
    let play = |open: fn(u64) -> bool| {
        let start = std::time::Instant::now();
        let (mut muting, mut at, mut again) = (Muting::new(start), 0, Vec::new());
        while at < 30_000 {
            match muting.next(Some(open(at)), start + Duration::from_millis(at), IN_PLACE) {
                Step::Later(pause) => at += u64::try_from(pause.as_millis()).unwrap(),
                Step::Close => return (again, Some(at)),
                step => {
                    again.extend((step == Step::Again).then_some(at));
                    assert_ne!(step, Step::Done);
                    at += 100;
                }
            }
        }
        (again, None)
    };
    assert_eq!(play(|_| false), (vec![], None));
    assert_eq!(play(|at| (8_000..8_150).contains(&at)), (vec![8_000, 8_100], None));
    // Rouvert juste après une relecture : vu à la suivante. Rouvert deux fois : recoupé deux fois.
    assert_eq!(play(|at| (8_010..9_050).contains(&at)), (vec![9_000], None));
    assert_eq!(play(|at| at == 8_000 || at == 20_100), (vec![8_000, 20_100], None));
    let (again, closed) = play(|at| at >= 8_000);
    assert_eq!((again.len(), closed), (50, Some(13_000)));
}

/// Une nouvelle coupure ne laisse pas deux relectures : celle d'avant s'arrête, même si l'écoute
/// s'est rouverte et recoupée entre deux de ses pas.
#[test]
fn une_seule_relecture_a_la_fois() {
    use super::Stop;
    let shell = Shell::new();
    let page = shell.reserve(&EAR, notes()).unwrap();
    shell.bring("tableau");
    let first = shell.listen("tableau", false).unwrap();
    shell.stop_listening(Stop::Now).unwrap();
    assert_eq!(shell.still_captures("tableau", page, first, false), Some(false));
    let second = shell.listen("tableau", false).unwrap();
    shell.stop_listening(Stop::Now).unwrap();
    assert_eq!(shell.still_captures("tableau", page, first, true), None);
    assert_eq!(shell.still_captures("tableau", page, second, true), Some(true));
}

/// Un rechargement refusé par WebView2, ou une vue sans moyen de couper, ferme la page tout de
/// suite. Lu dans le source : ces chemins demandent l'app.
#[test]
fn une_coupure_refusee_ferme_la_page() {
    let shell = include_str!("../coque.rs");
    let body = |name: &str| shell.split(name).nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    assert!(body("\nfn cut(").contains("} else {\n                still_open(&handle, key, page);"));
    assert!(body("\nfn prove_muted(").contains("!vue::mute(key) => return still_open(app, key, page),"));
    assert!(body("\nfn still_open(").contains("vue::destroy(key)"));
    let windows = include_str!("vue/webview2.rs").split("pub fn mute(").nth(1).unwrap();
    let error = windows.split("Err(error) => {").nth(1).and_then(|rest| rest.split("\n        }").next()).unwrap();
    assert!(error.trim_end().ends_with("\n            false"), "{error}");
}

/// Les intégrations de l'app sont toutes réservées : tant que le fichier du poste n'en allume
/// aucune, les commandes refusent, aucun onglet ne revient, même épinglé, et le chat n'est
/// jamais couvert. Une case ne se montre que nommée.
#[test]
fn sur_un_poste_qui_ne_nomme_rien_la_coque_n_ouvre_rien() {
    let registry = registre::all();
    assert!(registry.iter().all(|(integration, _)| integration.reserved && integration.faults().is_empty()));
    let mut pins = Pins::default();
    for (integration, _) in &registry {
        pins.set(integration.key, true);
    }
    pins.set("notes", true);
    let off =
        serde_json::to_vec(&registry.iter().map(|(one, _)| (one.key, false)).collect::<BTreeMap<_, _>>()).unwrap();
    let cases: [(&[u8], usize); 4] =
        [(b"", 0), (b"pas du json", 0), (br#"{"notes":true,"studio":true}"#, 0), (&off, registry.len())];
    for (file, boxes) in cases {
        let settings = Settings::read(file);
        let name = String::from_utf8_lossy(file);
        assert!(settings.require_any(&registry).is_err(), "{name}");
        let shown = settings.boxes(registry.iter().map(|(integration, _)| *integration));
        assert_eq!(shown.len(), boxes, "{name}");
        assert!(shown.iter().all(|one| !one.actif && one.onglet.is_none()), "{name}");
        let shell = Shell::new();
        shell.restore(&pins, &settings, registre::all());
        assert!(shell.state().onglets.is_empty() && shell.loaded().is_empty() && !shell.covered(), "{name}");
    }
    assert!(!super::chat_covered() && SHELL.loaded().is_empty());
}

/// Chaque commande de la coque passe d'abord par le réglage : lu dans son source,
/// pour qu'une commande ajoutée demain ne l'oublie pas.
#[test]
fn chaque_commande_de_la_coque_passe_par_le_reglage() {
    let source = include_str!("../coque.rs");
    let named: Vec<&str> =
        commandes::commands(include_str!("../lib.rs")).into_iter().filter(|name| name.starts_with("coque_")).collect();
    let bodies: Vec<&str> = source.split("#[tauri::command").skip(1).collect();
    assert_eq!(named.len(), bodies.len());
    for body in bodies {
        let body = body.split("\n}\n").next().unwrap_or_default();
        let checks = ["gate(&app)?;", "reglage::current(&app).require(&cle)?;", "boxes(&app)"];
        assert!(checks.iter().any(|check| body.contains(check)), "{body}");
        assert!(named.iter().any(|name| body.contains(&format!("fn {name}("))), "{body}");
    }
}

/// Le trousseau peut faire attendre la personne : la coque ne l'ouvre que sur un fil fait
/// pour attendre. Et une page des réglages qui ne demande pas les secrets ne l'ouvre pas.
#[test]
fn le_trousseau_ne_retient_aucun_fil_du_chat() {
    let source = include_str!("../coque.rs");
    for call in ["source::secret(", "source::keep("] {
        let (before, _) = source.split_once(call).unwrap();
        assert_eq!(source.matches(call).count(), 1, "{call}");
        let body = before.rsplit("#[tauri::command]").next().unwrap();
        assert!(body.contains("spawn_blocking(move ||"), "{call}");
    }
    let body = source.split("pub async fn coque_reglages(").nth(1).unwrap();
    assert!(body.find("Some(true)").unwrap() < body.find("source::secret(").unwrap());
    // C'est cet appel, au lancement, qui fait suivre la session du chat.
    assert!(body.find("source::watch(&app);").unwrap() < body.find("return").unwrap());
    // Éteinte, une intégration ne reçoit pas de secret : elle ne peut qu'effacer le sien.
    let body = source.split("pub async fn coque_regler(").nth(1).unwrap();
    let refused =
        body.find("if !secret.trim().is_empty() {\n            reglage::current(&app).require(&cle)?;").unwrap();
    assert!(refused < body.find("source::keep(").unwrap());
    let own = include_str!("source.rs");
    let body = own.split("fn clean_all(").nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    assert!(own.contains("move |turn| clean_all(&handle, turn)"));
    assert!(body.contains("let clear = clearing(readers.clone(), turn);"));
    let after = body.split("spawn_blocking(move || {\n        clear();").nth(1).unwrap();
    // Une page ouverte avant la session se relit, une fois ce qui est à un autre effacé.
    assert!(after.contains("if turn == Turn::Opened {") && after.contains("refresh(&app, integration.key);"));
    // Deux effacements en fond : celui d'un changement de session, et ses réessais.
    let clearing = own.split("fn clearing(").nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    assert!(clearing.split("    move || {").nth(1).unwrap().contains("reader.clean("));
    let cleaned = own.split("fn cleaned(").nth(1).and_then(|rest| rest.split("\n    }\n").next()).unwrap();
    assert!(cleaned.contains("self.clean("));
    assert_eq!((own.matches(".clean(").count(), own.matches(".clean_now(").count()), (2, 1));
    assert!(own.contains("spawn_blocking(move || reader.cleaned(since, &turn))"));
    assert_eq!(own.matches(".cleaned(").count(), 1);
}

/// Une source ne se lit que sur le mot de sa page, ou après une clé changée ; tout ce
/// qui ferme la page abandonne la lecture. Lu dans le source : ces chemins demandent l'app.
#[test]
fn fermer_une_page_abandonne_sa_lecture() {
    let source = include_str!("../coque.rs");
    for name in ["pub fn request_close(", "fn finished(", "pub fn on_exit("] {
        let body = source.split(name).nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
        assert!(body.contains("source::abandon(key);"), "{name}");
    }
    assert_eq!(source.matches("source::refresh(").count(), 1);
    assert!(source.contains("if message.genre == REFRESH_GENRE {\n                source::refresh(app, key);"));
    let own = include_str!("source.rs");
    assert_eq!(own.matches("    refresh(app, key);").count(), 1);
}

/// Une page rechargée relit le fichier de sa source, et y trouve ce qu'elle a reçu en dernier.
/// Un fichier qu'elle n'avait pas ne naît pas ainsi, et rien ne survit à sa vue.
#[test]
fn une_page_rechargee_retrouve_sa_derniere_lecture() {
    const RELEVE: Integration = {
        let mut integration = TABLEAU;
        integration.key = "releve";
        integration.scheme = "alpaga-releve";
        integration.generated = &["releve.json", "autre.json"];
        integration
    };
    let written = |body: &str| vec![Generated { path: "releve.json", body: body.into() }];
    let shell = Shell::new();
    shell.reserve(&RELEVE, notes()).unwrap();
    let rules = Arc::new(Rules::new(&RELEVE, Vec::new(), None, written("inventé")).unwrap());
    shell.ruled_by("releve", &rules);
    shell.rewrite("releve", "releve.json", b"lu".to_vec());
    shell.rewrite("releve", "autre.json", b"lu".to_vec());
    shell.rewrite("absent", "releve.json", b"ailleurs".to_vec());
    assert_eq!(rules.written("releve.json").as_deref(), Some(&b"lu"[..]));
    assert_eq!(rules.written("autre.json"), None);
    // L'onglet ne retient pas la vue : elle partie, ses produits aussi.
    assert_eq!((Arc::strong_count(&rules), Arc::weak_count(&rules)), (1, 1));
    drop(rules);
    shell.rewrite("releve", "releve.json", b"lu".to_vec());

    // Le fichier d'abord, la page ensuite. Lu dans le source : ce chemin demande l'app.
    let own = include_str!("source.rs");
    let body = own.split("pub fn refresh(").nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    assert!(body.find("SHELL.rewrite(key, file, detail").unwrap() < body.find("super::eval(").unwrap());
    let shell = include_str!("../coque.rs");
    let open = shell.split("pub fn open(").nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    assert!(open.find("SHELL.ruled_by(").unwrap() < open.find("vue::build(").unwrap());
}

/// Toute action qui peut ouvrir une page passe par `act`, qui la referme si la session du
/// chat s'est fermée entre-temps. Lu dans le source : ce chemin demande l'app.
#[test]
fn aucune_page_n_arrive_apres_la_session() {
    let source = include_str!("../coque.rs");
    assert_eq!(source.matches("behaviour.act(").count(), 1);
    let body = source.split("async fn act(").nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap();
    let order = ["listen(app);", "ENDED.load(", "behaviour.act(", "!= before {", "Close::Page"];
    let places: Vec<_> = order.iter().map(|step| body.find(step).unwrap()).collect();
    assert!(places.is_sorted(), "{places:?}");
    let hears = source.split("app.listen_any(SESSION").nth(1).unwrap();
    assert!(hears.find("ENDED.fetch_add(").unwrap() < hears.find("SHELL.loaded()").unwrap());
}
