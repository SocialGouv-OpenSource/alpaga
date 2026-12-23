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
//! La page, `confirmer-adresse.html`, montre l'adresse en attente lue ici, et
//! renvoie la décision avec l'adresse qu'elle a montrée.

use std::sync::Arc;

use tauri::{
    Manager, Runtime, Webview,
    plugin::{Builder, TauriPlugin},
};

use crate::matrix::{MatrixService, digest::PendingAddress};

/// Le nom du greffon, celui de `build.rs` et des permissions
/// `digest-confirm:allow-pending` et `digest-confirm:allow-decide`.
const PLUGIN: &str = "digest-confirm";
/// L'étiquette de la fenêtre, celle de `capabilities/digest-confirm.json`.
pub const WINDOW: &str = "digest-confirm";
/// La page de la fenêtre, une entrée du build de Vite (`vite.config.ts`).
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

/// La décision de l'agent sur l'adresse que la fenêtre a montrée.
#[tauri::command]
async fn decide<R: Runtime>(webview: Webview<R>, base_url: String, confirm: bool) -> Result<(), String> {
    service(&webview)?.digest_decide(base_url, confirm).await.map(|_| ()).map_err(crate::fail)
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

/// Ouvre la fenêtre de confirmation ; déjà ouverte, elle relit l'adresse en
/// attente et revient devant. Comme la fenêtre principale, elle ne quitte
/// jamais les pages de l'app (`navigation::guard`).
#[cfg(desktop)]
pub fn open(app: &tauri::AppHandle) -> anyhow::Result<()> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        window.reload()?;
        window.unminimize()?;
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    let builder = tauri::WebviewWindowBuilder::new(app, WINDOW, tauri::WebviewUrl::App(PAGE.into()))
        .title("Confirmer l'adresse du service de synthèse – Alpaga")
        .inner_size(560.0, 460.0)
        .min_inner_size(420.0, 380.0)
        .center()
        .focused(true);
    crate::navigation::guard(builder, app).build()?;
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
        let decision = json!({ "baseUrl": "https://collecte.exemple.net/v1", "confirm": true });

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
}
