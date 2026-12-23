//! Les règles d'un onglet ouvert : tout ce que la coque répond à sa page.
//!
//! La vue de l'onglet est posée avec `wry` directement : rien ne lui est refusé
//! par défaut par Tauri. Chaque question que la vue web pose (naviguer, ouvrir
//! une fenêtre, télécharger, demander le micro, écrire au moteur, lire un
//! fichier) passe donc par ici, et la réponse ne dépend que de la déclaration
//! de l'intégration. Ce que la déclaration ne dit pas est refusé.

use std::path::PathBuf;

use serde::Deserialize;

use super::{
    declaration::{Integration, Permission, SHELL_GENRE},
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

/// Un fichier que le moteur a écrit pour la page, à l'ouverture.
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
    pub(super) generated: Vec<Generated>,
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
        Ok(Self { integration, hosts, root, generated })
    }

    /// La vue ne charge que sa propre origine. Tout le reste est refusé : le
    /// web, les pages de l'app, ses protocoles, les fichiers, les scripts.
    pub fn navigation(&self, url: &str) -> bool {
        let Ok(url) = url::Url::parse(url) else { return false };
        url.scheme() == self.integration.scheme
            && url.host_str() == Some("localhost")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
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

    /// Le seul canal de la page vers le moteur : les genres de messages que sa
    /// déclaration nomme, et seulement depuis sa propre origine. `source` :
    /// l'adresse de la page qui écrit, donnée par la vue web.
    ///
    /// Un message n'est jamais une commande : il n'a que ces trois champs, et
    /// son contenu est un texte que seule l'intégration lit.
    pub fn message(&self, source: &str, body: &str) -> Option<Message> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            genre: String,
            #[serde(default)]
            rang: u64,
            contenu: String,
        }
        if !self.navigation(source) {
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
        let genre = self.integration.messages.iter().copied().find(|declared| *declared == raw.genre)?;
        Some(Message { genre, rang: raw.rang, contenu: raw.contenu })
    }

    pub fn csp(&self, nonce: &str) -> String {
        reseau::csp(self.integration, &self.hosts, nonce)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// La vue ne charge que sa propre origine.
    #[test]
    fn la_navigation_reste_sur_l_origine_de_l_onglet() {
        let rules = rules();
        for url in [
            "alpaga-essai://localhost/",
            "alpaga-essai://localhost/index.html#?roomId=x",
            "alpaga-essai://localhost/assets/a.js",
        ] {
            assert!(rules.navigation(url), "{url}");
        }
        for url in [
            "https://exemple.org/",
            "http://localhost/",
            "tauri://localhost/",
            "ipc://localhost/session_state",
            "alpaga-media://localhost/x",
            "alpaga-studio://localhost/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<p>x</p>",
            "blob:alpaga-essai://localhost/1234",
            "about:blank",
            "alpaga-essai://ailleurs/",
            "alpaga-essai://localhost.exemple.org/",
            "alpaga-essai://localhost:8080/",
            "alpaga-essai://moi@localhost/",
            "alpaga-essaix://localhost/",
            "",
            "pas une adresse",
        ] {
            assert!(!rules.navigation(url), "{url}");
            assert!(!rules.new_window(url) && !rules.download(url), "{url}");
        }
        // Même vers sa propre origine : ni fenêtre, ni téléchargement.
        assert!(!rules.new_window("alpaga-essai://localhost/") && !rules.download("alpaga-essai://localhost/a.zip"));
    }

    /// Le canal vers le moteur : les genres déclarés, depuis l'origine de l'onglet.
    #[test]
    fn le_canal_ne_connait_que_les_genres_declares() {
        let rules = rules();
        let page = "alpaga-essai://localhost/index.html#?roomId=x";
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

    /// Le genre de la coque : rendre le focus à la barre, par l'un de ses deux
    /// bouts. Rien d'autre ne passe sous ce genre, et jamais d'une autre origine.
    #[test]
    fn le_genre_de_la_coque_ne_porte_que_le_focus() {
        let rules = rules();
        let page = "alpaga-essai://localhost/index.html";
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
