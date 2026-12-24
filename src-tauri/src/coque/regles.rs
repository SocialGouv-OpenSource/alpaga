//! Les règles d'un onglet ouvert : tout ce que la coque répond à sa page.
//!
//! La vue de l'onglet est posée avec `wry` directement : rien ne lui est refusé
//! par défaut par Tauri. Chaque question que la vue web pose (naviguer, ouvrir
//! une fenêtre, télécharger, demander le micro, écrire au moteur, lire un
//! fichier) passe donc par ici, et la réponse ne dépend que de la déclaration
//! de l'intégration. Ce que la déclaration ne dit pas est refusé.

use std::{path::PathBuf, sync::Mutex};

use serde::Deserialize;

use super::{
    declaration::{Form, Integration, Permission, REFRESH_GENRE, SHELL_GENRE},
    reseau::{self, Host},
};

/// Ce que la page peut demander au système.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Microphone,
    Camera,
    Other,
}

/// Un message de la page pour le moteur, d'un genre que sa déclaration nomme.
#[derive(Debug, PartialEq)]
pub struct Message {
    pub genre: &'static str,
    /// Numéro d'ordre donné par la page, pour les genres qui en ont besoin.
    pub rang: u64,
    pub contenu: String,
}

/// Ce que la page dit à la coque, par son genre à elle : elle rend le focus à la
/// barre, Maj+Tab à son début ou Tab à sa fin.
pub const FOCUS_START: &str = "debut";
pub const FOCUS_END: &str = "fin";

/// Ce que la page demande à la coque, si sa déclaration a droit au plein écran.
pub const FULLSCREEN_ON: &str = "plein-ecran";
pub const FULLSCREEN_OFF: &str = "fin-plein-ecran";

/// Un fichier que le moteur écrit pour la page.
#[derive(Clone, Debug)]
pub struct Generated {
    pub path: &'static str,
    pub body: Vec<u8>,
}

#[derive(Debug)]
pub struct Rules {
    pub integration: &'static Integration,
    hosts: Vec<Host>,
    /// Le dossier servi, sur le disque.
    pub(super) root: Option<PathBuf>,
    /// Écrits à l'ouverture. Celui de la source est refait à chaque lecture.
    generated: Mutex<Vec<Generated>>,
}

impl Rules {
    /// Refuse une ouverture qui sort de la déclaration : déclaration
    /// incomplète, serveurs non déclarés, fichier écrit non déclaré, dossier
    /// donné sans être déclaré.
    pub fn new(
        integration: &'static Integration,
        hosts: Vec<Host>,
        root: Option<PathBuf>,
        generated: Vec<Generated>,
    ) -> Result<Self, String> {
        let faults = integration.faults();
        if !faults.is_empty() {
            return Err(format!(
                "déclaration «\u{a0}{}\u{a0}» incomplète\u{a0}: {}",
                integration.key,
                faults.join(", ")
            ));
        }
        reseau::within(integration, &hosts)?;
        if root.is_some() != integration.folder.is_some() {
            return Err("dossier servi différent de celui déclaré".into());
        }
        if let Some(file) = generated.iter().find(|file| !integration.generated.contains(&file.path)) {
            return Err(format!("fichier «\u{a0}{}\u{a0}» écrit sans être déclaré", file.path));
        }
        Ok(Self { integration, hosts, root, generated: Mutex::new(generated) })
    }

    /// Le fichier que le moteur a écrit sous ce nom, dans son dernier état.
    pub(super) fn written(&self, path: &str) -> Option<Vec<u8>> {
        self.generated.lock().unwrap().iter().find(|file| file.path == path).map(|file| file.body.clone())
    }

    /// Refait un fichier écrit à l'ouverture. Aucun autre ne peut naître ici.
    pub(super) fn rewrite(&self, path: &str, body: Vec<u8>) {
        if let Some(file) = self.generated.lock().unwrap().iter_mut().find(|file| file.path == path) {
            file.body = body;
        }
    }

    /// La vue ne charge que sa propre origine. Tout le reste est refusé : le
    /// web, les pages de l'app, ses protocoles, les fichiers, les scripts.
    pub fn navigation(&self, url: &str) -> bool {
        self.navigation_in(Form::HERE, url)
    }

    fn navigation_in(&self, form: Form, url: &str) -> bool {
        let Ok(url) = url::Url::parse(url) else { return false };
        let own = match form {
            Form::Scheme => url.scheme() == self.integration.scheme && url.host_str() == Some("localhost"),
            Form::Host => {
                let name = url.host_str().and_then(|host| host.strip_suffix(".localhost"));
                url.scheme() == "https" && name == Some(self.integration.scheme)
            }
        };
        own && url.port().is_none() && url.username().is_empty() && url.password().is_none()
    }

    /// Aucune nouvelle fenêtre, quelle que soit l'adresse.
    pub fn new_window(&self, _url: &str) -> bool {
        false
    }

    /// Aucun téléchargement.
    pub fn download(&self, _url: &str) -> bool {
        false
    }

    pub fn permission(&self, asked: Asked) -> bool {
        match asked {
            Asked::Microphone => self.integration.allows(Permission::Microphone),
            Asked::Camera => self.integration.allows(Permission::Camera),
            Asked::Other => false,
        }
    }

    /// La page a-t-elle droit au micro ou à la caméra ? Sinon, sur Mac, rien de ce qui les
    /// demande n'existe pour elle (`vue/webkit.rs`). L'écran, lui, n'est jamais accordé.
    #[cfg(any(target_os = "macos", test))]
    pub fn media_devices(&self) -> bool {
        self.permission(Asked::Microphone) || self.permission(Asked::Camera)
    }

    /// La page peut-elle joindre un serveur ? Sinon, elle n'a pas non plus WebRTC, que sa politique
    /// ne ferme pas : un réglage de WebKit sur Mac, `webrtc.js` sous Windows.
    #[cfg(any(target_os = "macos", windows, test))]
    pub fn has_network(&self) -> bool {
        !self.hosts.is_empty()
    }

    /// Le script qui ne laisse à la page que le type de capture déclaré, si elle n'en a qu'un.
    /// La barrière reste `permission`.
    #[cfg(any(target_os = "macos", test))]
    pub fn capture_script(&self) -> Option<String> {
        let (microphone, camera) = (self.permission(Asked::Microphone), self.permission(Asked::Camera));
        (microphone != camera).then(|| {
            include_str!("micro.js")
                .replace("__MICRO__", &microphone.to_string())
                .replace("__CAMERA__", &camera.to_string())
        })
    }

    /// Le seul canal de la page vers le moteur : les genres de messages que sa
    /// déclaration nomme, et seulement depuis sa propre origine. `source` :
    /// l'adresse de la page qui écrit, donnée par la vue web.
    ///
    /// Un message n'est jamais une commande : il n'a que ces trois champs, et
    /// son contenu est un texte que seule l'intégration lit.
    ///
    /// Sa longueur est vérifiée en premier : trop long, il est refusé sans être lu. Il a pourtant
    /// déjà coûté : la vue web l'a passé au moteur, et `wry` l'a copié en entier avant d'appeler
    /// ceci, sur le fil principal. Le plafond épargne l'analyse, pas ces copies.
    pub fn message(&self, source: &str, body: &str) -> Option<Message> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            genre: String,
            #[serde(default)]
            rang: u64,
            contenu: String,
        }
        // En octets, comme `len` : une lettre accentuée en compte deux.
        if body.len() > self.integration.longest_message || !self.navigation(source) {
            return None;
        }
        let raw: Raw = serde_json::from_str(body).ok()?;
        // Le genre de la coque : ces mots, et rien d'autre. Ceux du plein écran
        // seulement pour une déclaration qui y a droit.
        if raw.genre == SHELL_GENRE {
            let words: &[&str] = if self.integration.fullscreen {
                &[FOCUS_START, FOCUS_END, FULLSCREEN_ON, FULLSCREEN_OFF]
            } else {
                &[FOCUS_START, FOCUS_END]
            };
            let contenu = *words.iter().find(|word| **word == raw.contenu)?;
            return Some(Message { genre: SHELL_GENRE, rang: 0, contenu: contenu.to_owned() });
        }
        // Relire sa source : le mot seul. Ce qu'il porterait est laissé ici.
        if raw.genre == REFRESH_GENRE {
            let asked = Message { genre: REFRESH_GENRE, rang: 0, contenu: String::new() };
            return self.integration.source.is_some().then_some(asked);
        }
        let genre = self.integration.messages.iter().copied().find(|declared| *declared == raw.genre)?;
        Some(Message { genre, rang: raw.rang, contenu: raw.contenu })
    }

    /// La politique de contenu d'une réponse. `nonce` : seulement pour `index.html`.
    pub fn csp(&self, nonce: Option<&str>) -> String {
        reseau::csp(self.integration, &self.hosts, nonce, Form::HERE)
    }

    /// Ce que la page n'a pas le droit de demander, dit au moteur web lui-même
    /// (`Permissions-Policy`) : il refuse avant de poser la moindre question.
    /// WebKit ignore cet en-tête ; WebView2 s'y tient.
    pub fn features(&self) -> String {
        const CLOSED: &[&str] = &[
            "accelerometer",
            "ambient-light-sensor",
            "autoplay",
            "bluetooth",
            "clipboard-read",
            "clipboard-write",
            "display-capture",
            "encrypted-media",
            "fullscreen",
            "geolocation",
            "gyroscope",
            "hid",
            "idle-detection",
            "local-fonts",
            "magnetometer",
            "midi",
            "payment",
            "picture-in-picture",
            "publickey-credentials-create",
            "publickey-credentials-get",
            "screen-wake-lock",
            "serial",
            "storage-access",
            "usb",
            "web-share",
            "window-management",
            "xr-spatial-tracking",
        ];
        let open = |name: &str, asked| format!("{name}={}", if self.permission(asked) { "(self)" } else { "()" });
        let mut all = vec![open("microphone", Asked::Microphone), open("camera", Asked::Camera)];
        all.extend(CLOSED.iter().map(|name| format!("{name}=()")));
        all.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coque::declaration::{Network, ORDINARY_MESSAGE};

    const FICHE: Integration = {
        let mut integration = Integration::new("essai", "alpaga-essai");
        integration.title = "Essai";
        integration.empty.phrase = "Rien d'ouvert.";
        integration.setting.title = "Essai";
        integration.messages = &["fiche", "journal"];
        integration.permissions = &[Permission::Microphone, Permission::Camera];
        integration
    };

    fn rules() -> Rules {
        Rules::new(&FICHE, Vec::new(), None, Vec::new()).unwrap()
    }

    /// La vue ne charge que sa propre origine, écrite comme ce système l'écrit :
    /// l'autre forme est refusée comme le reste.
    #[test]
    fn la_navigation_reste_sur_l_origine_de_l_onglet() {
        let rules = rules();
        for (form, other) in [(Form::Scheme, Form::Host), (Form::Host, Form::Scheme)] {
            let (own, foreign) = (FICHE.origin_in(form), FICHE.origin_in(other));
            for path in ["/", "/index.html#?roomId=x", "/assets/a.js"] {
                assert!(rules.navigation_in(form, &format!("{own}{path}")), "{own}{path}");
                assert!(!rules.navigation_in(form, &format!("{foreign}{path}")), "{foreign}{path}");
            }
            for url in [
                "https://exemple.org/",
                "http://localhost/",
                "https://localhost/",
                "tauri://localhost/",
                "http://tauri.localhost/",
                "https://tauri.localhost/",
                "ipc://localhost/session_state",
                "http://ipc.localhost/session_state",
                "https://ipc.localhost/session_state",
                "alpaga-media://localhost/x",
                "http://alpaga-media.localhost/x",
                "alpaga-studio://localhost/",
                "https://alpaga-studio.localhost/",
                "http://alpaga-essai.localhost/",
                "file:///etc/passwd",
                "file:///C:/Windows/win.ini",
                "javascript:alert(1)",
                "data:text/html,<p>x</p>",
                "blob:alpaga-essai://localhost/1234",
                "blob:https://alpaga-essai.localhost/1234",
                "about:blank",
                "ms-settings:privacy",
                "mailto:x@exemple.org",
                "alpaga-essai://ailleurs/",
                "alpaga-essai://localhost.exemple.org/",
                "https://alpaga-essai.localhost.exemple.org/",
                "https://alpaga-essai.exemple.org/",
                "https://x.alpaga-essai.localhost/",
                "https://alpaga-essai.localhost./",
                "alpaga-essai://localhost:8080/",
                "https://alpaga-essai.localhost:8080/",
                "alpaga-essai://moi@localhost/",
                "https://moi@alpaga-essai.localhost/",
                "alpaga-essaix://localhost/",
                "https://alpaga-essaix.localhost/",
                "",
                "pas une adresse",
            ] {
                assert!(!rules.navigation_in(form, url), "{form:?} {url}");
                assert!(!rules.new_window(url) && !rules.download(url), "{url}");
            }
        }
        let own = FICHE.origin();
        assert!(rules.navigation(&format!("{own}/")));
        assert_eq!(own, FICHE.origin_in(if cfg!(windows) { Form::Host } else { Form::Scheme }));
        // Même vers sa propre origine : ni fenêtre, ni téléchargement.
        assert!(!rules.new_window(&format!("{own}/")) && !rules.download(&format!("{own}/a.zip")));
    }

    /// Ce que le moteur web refuse de lui-même suit la déclaration.
    #[test]
    fn les_fonctions_fermees_au_moteur_web() {
        let features = rules().features();
        assert!(features.starts_with("microphone=(self), camera=(self), "));
        for name in ["clipboard-read", "clipboard-write", "display-capture", "geolocation", "usb", "serial", "hid"] {
            assert!(features.contains(&format!("{name}=()")), "{name}");
        }
        assert!(!features.contains('*'));
        let mut bare = FICHE;
        bare.permissions = &[];
        bare.own_code = true;
        let bare: &'static Integration = Box::leak(Box::new(bare));
        let features = Rules::new(bare, Vec::new(), None, Vec::new()).unwrap().features();
        assert!(features.starts_with("microphone=(), camera=(), ") && !features.contains("self"));
    }

    /// La page ne peut demander que ce que sa déclaration accorde. Rien : WebKit lui retire tout.
    /// Un seul des deux : le script le sait par ses deux derniers mots, et ce qu'il en fait est
    /// dans `src/coque/micro.test.ts`.
    #[test]
    fn les_captures_suivent_la_declaration() {
        for (permissions, devices, end) in [
            (&[] as &[Permission], false, None),
            (&[Permission::Microphone], true, Some("})(true, false);")),
            (&[Permission::Camera], true, Some("})(false, true);")),
            (&[Permission::Microphone, Permission::Camera], true, None),
        ] {
            let mut integration = FICHE;
            integration.permissions = permissions;
            integration.own_code = true;
            let integration: &'static Integration = Box::leak(Box::new(integration));
            let rules = Rules::new(integration, Vec::new(), None, Vec::new()).unwrap();
            assert_eq!(rules.media_devices(), devices, "{permissions:?}");
            let script = rules.capture_script();
            assert_eq!(script.is_some(), end.is_some(), "{permissions:?}");
            assert!(end.is_none_or(|end| script.unwrap().trim_end().ends_with(end)), "{permissions:?}");
        }
    }

    /// WebRTC suit le réseau : la politique de la page ne le ferme pas. Une page qui n'a aucun
    /// serveur à joindre ne l'a pas, même si sa déclaration permettait d'en nommer.
    #[test]
    fn sans_serveur_la_page_n_a_pas_webrtc() {
        let mut integration = FICHE;
        integration.network = Network::ReadBeforeOpening { max: 1 };
        let integration: &'static Integration = Box::leak(Box::new(integration));
        let rules = |hosts| Rules::new(integration, hosts, None, Vec::new()).unwrap();
        assert!(!rules(Vec::new()).has_network());
        assert!(rules(vec![Host::parse("https://exemple.fr").unwrap()]).has_network());
        // Chaque système suit cette seule réponse.
        assert!(include_str!("vue.rs").contains("(rules.media_devices(), rules.has_network());"));
        let windows = include_str!("vue/webview2.rs");
        assert!(windows.contains("false => builder.with_initialization_script_for_main_only(NO_WEBRTC, false),"));
    }

    /// Le canal vers le moteur : les genres déclarés, depuis l'origine de l'onglet.
    #[test]
    fn le_canal_ne_connait_que_les_genres_declares() {
        let rules = rules();
        let page = &format!("{}/index.html#?roomId=x", FICHE.origin());
        assert_eq!(
            rules.message(page, r#"{"genre":"fiche","rang":3,"contenu":"{}"}"#),
            Some(Message { genre: "fiche", rang: 3, contenu: "{}".into() })
        );
        assert_eq!(
            rules.message(page, r#"{"genre":"journal","contenu":"sans rang"}"#),
            Some(Message { genre: "journal", rang: 0, contenu: "sans rang".into() })
        );
        for body in [
            r#"{"genre":"commande","rang":0,"contenu":"send_message"}"#,
            r#"{"genre":"fiche","rang":0,"contenu":"{}","cmd":"send_message"}"#,
            r#"{"cmd":"send_message","callback":1,"error":2,"payload":{}}"#,
            r#"{"genre":"fiche","rang":-1,"contenu":"{}"}"#,
            r#"{"genre":"fiche","rang":0}"#,
            r#"{"genre":"fiche","rang":0,"contenu":{"cmd":"send_message"}}"#,
            r#"{"genre":"Fiche","rang":0,"contenu":"{}"}"#,
            r#"{"genre":"","rang":0,"contenu":"{}"}"#,
            r#"[{"genre":"fiche","rang":0,"contenu":"{}"}]"#,
            "send_message",
            "",
        ] {
            assert_eq!(rules.message(page, body), None, "{body}");
        }
    }

    /// Un message bien formé, long de `bytes` octets, dont le contenu répète `letter`.
    fn long(letter: &str, bytes: usize) -> String {
        let around = r#"{"genre":"fiche","rang":0,"contenu":""}"#.len();
        let (times, rest) = ((bytes - around) / letter.len(), (bytes - around) % letter.len());
        let contenu = format!("{}{}", letter.repeat(times), "a".repeat(rest));
        let body = format!(r#"{{"genre":"fiche","rang":0,"contenu":"{contenu}"}}"#);
        assert_eq!(body.len(), bytes);
        body
    }

    /// Le plafond, en octets : juste dessus, le message passe ; un octet de plus, il est refusé.
    /// Une déclaration qui demande plus a le sien, et lui seul.
    #[test]
    fn un_message_trop_long_est_refuse() {
        const LONG: Integration = Integration { longest_message: 5000, ..FICHE };
        for (integration, most) in [(&FICHE, ORDINARY_MESSAGE), (&LONG, 5000)] {
            let rules = Rules::new(integration, Vec::new(), None, Vec::new()).unwrap();
            let page = &format!("{}/index.html", integration.origin());
            for letter in ["a", "é", "🦙"] {
                assert!(rules.message(page, &long(letter, most)).is_some(), "{letter} {most}");
                assert_eq!(rules.message(page, &long(letter, most + 1)), None, "{letter} {most}");
            }
            // Moins de caractères que le plafond, mais plus d'octets.
            let accented = long("é", most + 1);
            assert!(accented.chars().count() < most);
            assert_eq!(rules.message(page, &accented), None);
        }
    }

    /// Refusé sur sa seule longueur, avant toute analyse : énorme et mal formé, ou bien formé
    /// et complété d'espaces, que l'analyse aurait accepté.
    #[test]
    fn un_message_enorme_est_refuse_sans_etre_lu() {
        let rules = rules();
        let page = &format!("{}/index.html", FICHE.origin());
        let known = r#"{"genre":"fiche","rang":0,"contenu":"{}"}"#;
        assert!(rules.message(page, &format!("{known}   ")).is_some());
        let spaces = " ".repeat(ORDINARY_MESSAGE);
        for body in ["[".repeat(8 * 1024 * 1024), format!("{known}{spaces}"), format!("{spaces}{known}")] {
            assert_eq!(rules.message(page, &body), None, "{} octets", body.len());
        }
        let source = include_str!("regles.rs");
        let message = &source[source.find("pub fn message(").unwrap()..];
        assert!(message.find("body.len() >").unwrap() < message.find("self.navigation(source)").unwrap());
        assert!(message.find("body.len() >").unwrap() < message.find("serde_json::from_str").unwrap());
    }

    /// Ce que les pages envoient aujourd'hui passe largement : les mots de la coque, avec le
    /// plus grand rang qu'une page sache écrire, et la demande de relire.
    #[test]
    fn le_plafond_ordinaire_suffit_aux_messages_d_aujourd_hui() {
        let sent = |genre, rang: u64, contenu| {
            serde_json::json!({ "genre": genre, "rang": rang, "contenu": contenu }).to_string().len()
        };
        let words = [FOCUS_START, FOCUS_END, FULLSCREEN_ON, FULLSCREEN_OFF];
        let longest = words.map(|word| sent(SHELL_GENRE, 0, word)).into_iter().max().unwrap();
        assert_eq!(longest.max(sent(REFRESH_GENRE, 0, "")), 54);
        assert!(sent(SHELL_GENRE, u64::MAX, FULLSCREEN_OFF) * 10 < ORDINARY_MESSAGE);
    }

    /// Le genre de la coque : rendre le focus à la barre, par l'un de ses deux
    /// bouts. Rien d'autre ne passe sous ce genre, et jamais d'une autre origine.
    #[test]
    fn le_genre_de_la_coque_ne_porte_que_le_focus() {
        let rules = rules();
        let page = &format!("{}/index.html", FICHE.origin());
        for bout in [FOCUS_START, FOCUS_END] {
            let body = serde_json::json!({ "genre": "coque", "rang": 7, "contenu": bout }).to_string();
            assert_eq!(rules.message(page, &body), Some(Message { genre: SHELL_GENRE, rang: 0, contenu: bout.into() }));
            assert_eq!(rules.message("https://exemple.org/", &body), None);
        }
        for contenu in
            ["", "milieu", FULLSCREEN_ON, FULLSCREEN_OFF, "Debut", "debut ", "send_message", "coque_fermer", "{}"]
        {
            let body = serde_json::json!({ "genre": "coque", "rang": 0, "contenu": contenu }).to_string();
            assert_eq!(rules.message(page, &body), None, "{contenu}");
        }
    }

    /// Une autre origine n'a pas de canal, même avec un message bien formé.
    #[test]
    fn le_canal_refuse_une_autre_origine() {
        let rules = rules();
        let body = r#"{"genre":"fiche","rang":0,"contenu":"{}"}"#;
        for source in [
            "https://exemple.org/",
            "tauri://localhost/",
            "about:blank",
            "alpaga-essai://ailleurs/",
            "alpaga-studio://localhost/",
            "",
        ] {
            assert_eq!(rules.message(source, body), None, "{source}");
        }
    }

    #[test]
    fn les_permissions_declarees_et_rien_d_autre() {
        let rules = rules();
        assert!(rules.permission(Asked::Microphone) && rules.permission(Asked::Camera));
        assert!(!rules.permission(Asked::Other));
    }

    /// Une ouverture ne sort pas de la déclaration.
    #[test]
    fn une_ouverture_ne_sort_pas_de_la_declaration() {
        let host = Host::parse("https://exemple.fr").unwrap();
        assert!(Rules::new(&FICHE, vec![host], None, Vec::new()).is_err());
        assert!(Rules::new(&FICHE, Vec::new(), Some(PathBuf::from("/tmp")), Vec::new()).is_err());
        let file = Generated { path: "config.json", body: Vec::new() };
        assert!(Rules::new(&FICHE, Vec::new(), None, vec![file]).is_err());
        // Une déclaration qui doit encore quelque chose n'ouvre rien.
        const BARE: Integration = Integration::new("nue", "alpaga-nue");
        assert!(Rules::new(&BARE, Vec::new(), None, Vec::new()).is_err());
    }
}
