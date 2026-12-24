//! La fenêtre où l'agent confirme une nouvelle adresse du service de
//! synthèse (#1033). Une adresse saisie dans la page principale attend, avec
//! sa clé, sans jamais servir (`matrix/digest.rs`) : seule cette fenêtre, à
//! part, peut la confirmer. Un script injecté dans la page principale ne peut
//! donc pas envoyer les messages vers son adresse.
//!
//! La confirmation passe par les commandes d'un greffon intégré à l'app,
//! `digest-confirm`, déclaré dans `build.rs`. Tauri contrôle toujours les
//! commandes d'un greffon par les capacités, alors que celles de l'app ne le
//! sont pas : `capabilities/digest-confirm.json` les permet à cette fenêtre
//! seule, `capabilities/default.json` ne les permet pas à `main`. Chaque
//! commande vérifie aussi l'étiquette de la fenêtre qui l'appelle.
//!
//! La page, `confirmer-adresse.html`, montre l'adresse en attente lue ici,
//! fait saisir la clé du service, et renvoie la décision avec le jeton de
//! l'enregistrement montré, et la clé. La clé ne passe jamais par la fenêtre
//! principale. La fenêtre ne charge que cette page, à son adresse exacte
//! ([`page_allowed`]) : jamais l'app principale sous l'étiquette qui décide.

use std::sync::Arc;

use tauri::{
    Manager, Runtime, Webview,
    plugin::{Builder, TauriPlugin},
};
#[cfg(desktop)]
use tauri::{WebviewUrl, WebviewWindowBuilder};
#[cfg(desktop)]
use url::Url;

use crate::matrix::{MatrixService, digest::PendingAddress};

/// Le nom du greffon, celui de `build.rs` et des permissions
/// `digest-confirm:allow-pending` et `digest-confirm:allow-decide`.
const PLUGIN: &str = "digest-confirm";
/// L'étiquette de la fenêtre, celle de `capabilities/digest-confirm.json`.
pub const WINDOW: &str = "digest-confirm";
/// La page de la fenêtre, une entrée du build de Vite (`vite.config.ts`) ;
/// `build.rs` vérifie qu'elle est dans le build livré. Bureau seulement : la
/// synthèse n'existe pas sur un téléphone.
#[cfg(desktop)]
const PAGE: &str = "confirmer-adresse.html";

/// Le greffon et ses deux commandes, `plugin:digest-confirm|pending` et
/// `plugin:digest-confirm|decide`.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new(PLUGIN).invoke_handler(tauri::generate_handler![pending, decide]).build()
}

/// L'adresse en attente, et l'adresse confirmée jusqu'ici ; rien si aucune
/// adresse n'attend.
#[tauri::command]
async fn pending<R: Runtime>(webview: Webview<R>) -> Result<Option<PendingAddress>, String> {
    service(&webview)?.digest_pending().await.map_err(crate::fail)
}

/// La décision de l'agent sur l'enregistrement que la fenêtre a montré
/// (`token`), avec la clé saisie dans la fenêtre si elle confirme.
#[tauri::command]
async fn decide<R: Runtime>(
    webview: Webview<R>,
    token: String,
    confirm: bool,
    key: Option<String>,
) -> Result<(), String> {
    service(&webview)?.digest_decide(token, confirm, key).await.map(|_| ()).map_err(crate::fail)
}

/// Le moteur, pour la seule fenêtre de confirmation.
fn service<R: Runtime>(webview: &Webview<R>) -> Result<Arc<MatrixService>, String> {
    if webview.label() != WINDOW {
        return Err(format!("Commande réservée à la fenêtre de confirmation de l'adresse («\u{a0}{WINDOW}\u{a0}»)."));
    }
    webview
        .try_state::<Arc<MatrixService>>()
        .map(|service| service.inner().clone())
        .ok_or_else(|| "Moteur de l'app indisponible.".to_owned())
}

/// Une adresse que la fenêtre de confirmation peut charger : sa page, à
/// l'adresse exacte des pages de l'app (ou du serveur de développement),
/// sans requête ni fragment, et la page vide que certaines WebView chargent
/// d'abord. Une autre page de l'app est refusée : Tauri sert `index.html`
/// pour un chemin inconnu, et l'app principale tournerait sous l'étiquette
/// qui décide.
#[cfg(desktop)]
pub(crate) fn page_allowed(url: &Url, dev: Option<&Url>) -> bool {
    if url.scheme() == "about" {
        return url.path() == "blank";
    }
    crate::navigation::decide(url, dev) == crate::navigation::Navigation::App
        && url.path() == format!("/{PAGE}")
        && url.query().is_none()
        && url.fragment().is_none()
}

/// La fenêtre telle que [`open`] la crée : sa page, son garde de navigation,
/// et le refus du micro, de la caméra et du partage d'écran.
/// `maximizable(false)` : sous Windows et Mac, la fenêtre principale ne peut
/// pas l'agrandir ; sous Linux, tao l'ignore (risque écrit dans
/// `docs/securite.md`).
#[cfg(desktop)]
fn window_builder<R: Runtime, M: Manager<R>>(manager: &M, dev: Option<Url>) -> WebviewWindowBuilder<'_, R, M> {
    WebviewWindowBuilder::new(manager, WINDOW, WebviewUrl::App(PAGE.into()))
        .title("Confirmer l'adresse du service de synthèse – Alpaga")
        .inner_size(600.0, 560.0)
        .min_inner_size(440.0, 420.0)
        .maximizable(false)
        .center()
        .focused(true)
        .on_permission_request(|_, kind| crate::capture::decide(kind))
        .on_navigation(move |url| {
            let allowed = page_allowed(url, dev.as_ref());
            if !allowed {
                // Le schéma seul : l'adresse peut contenir des données personnelles.
                tracing::warn!("navigation de la fenêtre de confirmation refusée : adresse {}:", url.scheme());
            }
            allowed
        })
}

/// Ouvre la fenêtre de confirmation ; déjà ouverte, elle relit ce qui attend
/// et revient devant.
#[cfg(desktop)]
pub fn open(app: &tauri::AppHandle) -> anyhow::Result<()> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        window.reload()?;
        window.unminimize()?;
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    let dev = if cfg!(debug_assertions) { app.config().build.dev_url.clone() } else { None };
    window_builder(app, dev).build()?;
    Ok(())
}

/// La synthèse n'existe que sur le bureau : rien à confirmer sur un téléphone.
#[cfg(mobile)]
pub fn open(_app: &tauri::AppHandle) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("La confirmation de l'adresse du service de synthèse n'existe que sur le bureau."))
}

/// Les capacités réelles de l'app (`generate_context!`), appliquées par la
/// résolution d'accès de Tauri à une requête comme la page l'enverrait.
#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tauri::{
        App, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
        ipc::{CallbackFn, InvokeBody},
        test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder},
        webview::InvokeRequest,
    };

    use super::*;

    /// L'app avec le greffon et ses capacités, sans moteur.
    fn app() -> App<MockRuntime> {
        mock_builder().plugin(plugin()).build(tauri::generate_context!(test = true)).unwrap()
    }

    fn window(app: &App<MockRuntime>, label: &str) -> WebviewWindow<MockRuntime> {
        WebviewWindowBuilder::new(app, label, WebviewUrl::default()).build().unwrap()
    }

    /// Une commande appelée depuis une page de l'app, dans `window`.
    fn call(window: &WebviewWindow<MockRuntime>, cmd: &str, body: Value) -> Result<Value, Value> {
        let page =
            if cfg!(any(windows, target_os = "android")) { "http://tauri.localhost" } else { "tauri://localhost" };
        get_ipc_response(
            window,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: page.parse().unwrap(),
                body: InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_owned(),
            },
        )
        .map(|response| response.deserialize::<Value>().unwrap())
    }

    /// Le refus de la résolution d'accès (capacités), pas celui d'une commande.
    fn acl_refusal(response: &Result<Value, Value>) -> bool {
        matches!(response, Err(Value::String(message)) if message.contains("not allowed"))
    }

    #[test]
    fn seule_la_fenetre_de_confirmation_atteint_les_commandes_du_greffon() {
        let app = app();
        let main = window(&app, "main");
        let confirm = window(&app, WINDOW);
        let other = window(&app, "autre");
        let decision = json!({ "token": "0f1e", "confirm": true, "key": "cle-de-la-page" });

        // La fenêtre principale, et toute autre, est refusée par les capacités.
        for (label, from) in [("main", &main), ("autre", &other)] {
            for (cmd, body) in
                [("plugin:digest-confirm|decide", decision.clone()), ("plugin:digest-confirm|pending", json!({}))]
            {
                let response = call(from, cmd, body);
                assert!(acl_refusal(&response), "{label} {cmd} : {response:?}");
            }
        }
        // Sans le préfixe du greffon, aucune commande de l'app ne décide.
        let response = call(&main, "decide", decision.clone());
        assert!(matches!(&response, Err(Value::String(m)) if m.contains("not found")), "{response:?}");
        // La fenêtre principale ne peut pas créer une fenêtre à l'étiquette de la confirmation.
        let created = json!({ "options": { "label": WINDOW, "url": "confirmer-adresse.html" } });
        let response = call(&main, "plugin:webview|create_webview_window", created);
        assert!(acl_refusal(&response), "création de fenêtre : {response:?}");

        // La fenêtre de confirmation passe les capacités : la commande s'exécute,
        // et s'arrête ici faute de moteur dans cette app d'essai.
        for (cmd, body) in [("plugin:digest-confirm|decide", decision), ("plugin:digest-confirm|pending", json!({}))] {
            let response = call(&confirm, cmd, body);
            assert_eq!(response, Err(json!("Moteur de l'app indisponible.")), "{cmd}");
        }
    }

    /// La seconde garde, seule : une fenêtre d'une autre étiquette n'obtient
    /// pas le moteur, même si les capacités la laissaient passer.
    #[test]
    fn une_autre_fenetre_n_obtient_pas_le_moteur() {
        let app = app();
        let main = window(&app, "main");
        let refused = service(main.as_ref()).err();
        assert!(
            refused.as_deref().is_some_and(|message| message.contains("réservée à la fenêtre de confirmation")),
            "la fenêtre principale obtient le moteur : {refused:?}"
        );
        let confirm = window(&app, WINDOW);
        assert_eq!(service(confirm.as_ref()).err(), Some("Moteur de l'app indisponible.".to_owned()));
    }
    /// La fenêtre principale ne pilote pas la fenêtre de confirmation : les
    /// commandes de Tauri qui visent une fenêtre par son étiquette (zoom,
    /// thème, menus, taille, fermeture) lui sont refusées par les capacités.
    /// Le zoom et le thème de la fenêtre principale passent par des commandes
    /// de l'app qui ne visent que l'appelant.
    #[test]
    fn la_fenetre_principale_ne_pilote_pas_la_confirmation() {
        let app = app();
        let main = window(&app, "main");
        let _confirm = window(&app, WINDOW);
        let refused = [
            ("plugin:webview|set_webview_zoom", json!({ "label": WINDOW, "value": 3.0 })),
            ("plugin:window|set_theme", json!({ "label": WINDOW, "value": "dark" })),
            ("plugin:menu|new", json!({ "kind": "Menu", "options": { "items": [{ "text": "Adresse vérifiée" }] } })),
            ("plugin:menu|set_as_window_menu", json!({ "rid": 1, "window": WINDOW })),
            ("plugin:menu|popup", json!({ "rid": 1, "kind": "Menu", "window": WINDOW, "at": null })),
            ("plugin:tray|new", json!({ "options": { "tooltip": "Alpaga" } })),
            (
                "plugin:window|set_size",
                json!({ "label": WINDOW, "value": { "Logical": { "width": 10.0, "height": 10.0 } } }),
            ),
            ("plugin:window|close", json!({ "label": WINDOW })),
            ("plugin:window|set_focus", json!({ "label": WINDOW })),
            (
                "plugin:webview|set_webview_position",
                json!({ "label": WINDOW, "value": { "Logical": { "x": 0.0, "y": 0.0 } } }),
            ),
        ];
        for (cmd, body) in refused {
            let response = call(&main, cmd, body);
            assert!(acl_refusal(&response), "{cmd} : {response:?}");
        }
        // La barre de titre de la page (Mac) : déplacer et agrandir. Elles
        // passent les capacités, et peuvent viser la fenêtre de confirmation
        // (risque écrit dans `docs/securite.md`).
        for cmd in ["plugin:window|start_dragging", "plugin:window|internal_toggle_maximize"] {
            let response = call(&main, cmd, json!({}));
            assert!(!acl_refusal(&response), "{cmd} : {response:?}");
        }
    }

    /// La fenêtre de confirmation ne charge que sa page, à l'adresse que
    /// construit [`open`] : jamais une autre page de l'app.
    #[cfg(desktop)]
    #[test]
    fn la_fenetre_ne_charge_que_sa_page() {
        let app = app();
        // Version de développement : la page vient du serveur de Vite, comme dans `open`.
        let dev = app.config().build.dev_url.clone();
        let window = window_builder(&app, dev.clone()).build().unwrap();
        let url = window.url().unwrap();
        assert_eq!(url.path(), "/confirmer-adresse.html", "{url}");
        assert!(page_allowed(&url, dev.as_ref()), "{url}");
        for base in ["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"] {
            let page = Url::parse(&format!("{base}/confirmer-adresse.html")).unwrap();
            assert!(page_allowed(&page, None), "{page}");
        }
        assert!(page_allowed(&Url::parse("about:blank").unwrap(), None));
        let dev = Url::parse("http://localhost:1420").unwrap();
        assert!(page_allowed(&Url::parse("http://localhost:1420/confirmer-adresse.html").unwrap(), Some(&dev)));
        for refused in [
            "tauri://localhost",
            "tauri://localhost/",
            "tauri://localhost/index.html",
            "tauri://localhost/n-importe-quoi",
            "tauri://localhost/confirmer-adresse.html?page=index",
            "tauri://localhost/confirmer-adresse.html#/canal",
            "tauri://localhost/sous/confirmer-adresse.html",
            "http://tauri.localhost/index.html",
            "https://collecte.exemple.net/confirmer-adresse.html",
            "http://localhost:1420/confirmer-adresse.html",
            "about:srcdoc",
            "data:text/html,confirmer",
        ] {
            assert!(!page_allowed(&Url::parse(refused).unwrap(), None), "{refused}");
        }
    }

    /// La page existe, et le build de Vite la produit.
    #[cfg(desktop)]
    #[test]
    fn la_page_est_une_entree_du_build() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        assert!(root.join(PAGE).is_file(), "{PAGE} absente");
        let vite = std::fs::read_to_string(root.join("vite.config.ts")).unwrap();
        assert!(vite.contains(&format!("\"{PAGE}\"")), "{PAGE} n'est pas une entrée de vite.config.ts");
    }
}
