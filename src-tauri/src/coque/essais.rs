//! Essais de la coque avec des intégrations qui n'existent qu'ici.
//!
//! La preuve que le contrat est générique : l'une n'a ni micro, ni réseau, ni
//! profil ; une autre demande tout cela. Elles passent par les mêmes règles, les
//! mêmes fichiers, sans une ligne de plus dans la coque.

use serde_json::json;

use super::{
    commandes,
    declaration::{
        Action, Closing, Empty, Icon, Integration, MAX_CLOSING, Network, OPEN_ACTION, Permission, SHELL_GENRE,
    },
    registre,
    reglage::Settings,
    regles::{Asked, FOCUS_END, FOCUS_START, FULLSCREEN_OFF, FULLSCREEN_ON, Generated, Message, Rules},
    reseau::Host,
};

/// Une intégration de test : un bloc-notes, sans micro ni réseau.
const NOTES: Integration = {
    let mut integration = Integration::new("notes", "alpaga-notes");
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

/// Une intégration qui s'ouvre seule, sans contexte, et peut demander tout l'écran.
const TABLEAU: Integration = {
    let mut integration = Integration::new("tableau", "alpaga-tableau");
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
    assert_eq!(empty.network, Network::None);
    assert_eq!(empty.profile, None);
    assert!(!empty.page.wasm && !empty.page.inline_styles && !empty.page.local_data);
    assert!(!empty.allows(Permission::Microphone) && !empty.allows(Permission::Camera));
    // Ce qu'elle doit encore : un titre et un état vide. Sans eux, pas d'onglet.
    assert_eq!(empty.faults(), ["titre absent", "état vide sans phrase", "case des réglages sans titre"]);
    assert!(Rules::new(&EMPTY, Vec::new(), None, Vec::new()).is_err());

    // Une fois son dû donné, elle n'a toujours droit à rien.
    const OWED: Integration = {
        let mut integration = Integration::new("vide", "alpaga-vide");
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
    assert!(rules.csp("abc").contains("connect-src 'self';"));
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
    assert_eq!(faulty(|i| i.closing = std::time::Duration::from_secs(3)), ["fermeture non bornée à 2 s"]);
    assert_eq!(faulty(|i| i.closing = std::time::Duration::ZERO), ["fermeture non bornée à 2 s"]);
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
    assert_eq!(faulty(|i| i.network = Network::ReadBeforeOpening { max: 0 }), ["réseau demandé sans serveur"]);
    assert_eq!(
        faulty(|i| i.empty.actions = &[Action { id: "", label: "Sans identifiant" }]),
        ["action de l'état vide sans identifiant ou sans libellé"]
    );
    assert_eq!(MAX_CLOSING, std::time::Duration::from_secs(2));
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
    let policy = rules().csp("abc");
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

/// Deux droits qui en demandent un autre : écouter, la permission du micro ;
/// s'ouvrir seule, l'action qui ouvre.
#[test]
fn ecouter_et_s_ouvrir_seule_se_declarent_en_entier() {
    let mut deaf = NOTES;
    deaf.listens = true;
    assert_eq!(deaf.faults(), ["écoute sans la permission du micro"]);
    deaf.permissions = &[Permission::Microphone];
    assert_eq!(deaf.faults(), Vec::<String>::new());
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

/// Rien n'est branché : aucune intégration au registre, aucune allumée sans
/// fichier de réglages, et `lib.rs` ne fait que déclarer le module, sans
/// commande ni appel.
#[test]
fn rien_dans_l_app_ne_se_sert_de_la_coque() {
    assert!(registre::all().is_empty());
    assert!(!Settings::default().any());
    let lib = include_str!("../lib.rs");
    let named: Vec<&str> = lib
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default().trim())
        .filter(|line| line.contains("coque"))
        .collect();
    assert_eq!(named, ["mod coque;"]);
}
