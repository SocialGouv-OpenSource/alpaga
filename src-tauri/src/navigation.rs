//! La fenêtre principale ne quitte jamais l'app (#364). La page ouvre déjà
//! dans le navigateur les liens des messages ; ce garde-fou couvre le reste :
//! un lien lâché dans la fenêtre, ou tout ce qui ferait charger une autre page
//! à sa place. Une page distante n'aurait pas accès aux commandes, réservées à
//! l'app par les capacités, mais pourrait se faire passer pour elle (fausse
//! page de connexion).
//!
//! - **Les pages de l'app** : la fenêtre y va.
//! - **Un lien web ou une adresse e-mail** (`https:`, `http:`, `mailto:`) :
//!   ouvert dans le navigateur ou la messagerie du système, comme un lien d'un
//!   message ; la fenêtre ne bouge pas.
//! - **Tout le reste** (fichier local, `data:`, `blob:`, adresse locale, autre
//!   schéma) : refusé.

use std::net::Ipv4Addr;
use tauri::{AppHandle, WebviewWindowBuilder, Wry};

use url::{Host, Url};

/// Ce que devient une navigation demandée par la fenêtre.
#[derive(Debug, PartialEq, Eq)]
pub enum Navigation {
    /// Une page de l'app : la fenêtre y va.
    App,
    /// Ouverte dans le navigateur ou la messagerie du système.
    Outside,
    /// Refusée.
    Refused,
}

/// `dev` : l'adresse du serveur de développement, dans une version de
/// développement seulement.
pub fn decide(url: &Url, dev: Option<&Url>) -> Navigation {
    let app = match url.scheme() {
        // L'interface embarquée : macOS, Linux et iPhone.
        "tauri" => url.host_str() == Some("localhost") && url.port().is_none(),
        // Windows et Android ; et le serveur de Vite, en développement.
        "http" | "https" => {
            (url.host_str() == Some("tauri.localhost") && url.port().is_none())
                || dev.is_some_and(|dev| url.origin() == dev.origin())
        }
        // Page vide, que certaines WebView chargent avant l'app.
        "about" => url.path() == "blank",
        _ => false,
    };
    if app {
        Navigation::App
    } else if url.scheme() == "mailto" || (matches!(url.scheme(), "https" | "http") && !local(url)) {
        Navigation::Outside
    } else {
        Navigation::Refused
    }
}

/// Adresse de l'appareil lui-même : rien à ouvrir dans le navigateur. Le
/// crate url met le nom en minuscules et lit les IPv4 écrites autrement
/// (`2130706433`, `0x7f.1`) ; on retire le point final d'un nom complet
/// (`localhost.`), et une IPv4 glissée dans une IPv6 (`::ffff:127.0.0.1`)
/// est jugée comme une IPv4.
fn local(url: &Url) -> bool {
    let ipv4 = |ip: Ipv4Addr| ip.is_loopback() || ip.is_unspecified();
    match url.host() {
        Some(Host::Domain(domain)) => {
            let domain = domain.strip_suffix('.').unwrap_or(domain);
            domain == "localhost" || domain.ends_with(".localhost")
        }
        Some(Host::Ipv4(ip)) => ipv4(ip),
        Some(Host::Ipv6(ip)) => ip.is_loopback() || ip.is_unspecified() || ip.to_ipv4_mapped().is_some_and(ipv4),
        None => true,
    }
}

/// Ajoute le garde-fou à la fenêtre principale, au lancement comme quand
/// Android la recrée ; avec lui, le refus du micro, de la caméra et du partage
/// d'écran (#875, [`crate::capture`]).
pub fn guard<'a>(
    builder: WebviewWindowBuilder<'a, Wry, AppHandle>,
    app: &AppHandle,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    let app = app.clone();
    let dev = if cfg!(debug_assertions) { app.config().build.dev_url.clone() } else { None };
    let builder = builder.on_permission_request(|_, kind| crate::capture::decide(kind));
    builder.on_navigation(move |url| match decide(url, dev.as_ref()) {
        Navigation::App => true,
        Navigation::Outside => {
            // Hors du fil de la fenêtre : l'ouverture attend le système.
            let (app, url) = (app.clone(), url.to_string());
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(e) = crate::browser::open(&app, &url) {
                    tracing::warn!("lien non ouvert dans le navigateur : {e}");
                }
            });
            false
        }
        Navigation::Refused => {
            // Le schéma seul : l'adresse peut contenir des données personnelles.
            tracing::warn!("navigation de la fenêtre refusée : adresse {}:", url.scheme());
            false
        }
    })
}

/// Lien d'un message, de la Suite numérique ou d'une fenêtre de l'app, ouvert
/// par la page (`src/lib/links.ts`). Il passe par [`crate::browser`], comme la
/// connexion : dans une AppImage, l'ouverture d'opener côté page échouait sans
/// rien dire (#501). Mêmes règles que le garde-fou : seul un lien web
/// (pas une adresse locale) ou une adresse e-mail s'ouvre.
#[tauri::command]
pub async fn open_link(app: AppHandle, url: String) -> Result<(), String> {
    let url = Url::parse(&url).map_err(|_| "adresse invalide".to_owned())?;
    if decide(&url, None) != Navigation::Outside {
        tracing::warn!("lien refusé : adresse {}:", url.scheme());
        return Err("adresse refusée".into());
    }
    tauri::async_runtime::spawn_blocking(move || crate::browser::open(&app, url.as_str()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decide_str(url: &str, dev: Option<&str>) -> Navigation {
        let dev = dev.map(|dev| Url::parse(dev).unwrap());
        decide(&Url::parse(url).unwrap(), dev.as_ref())
    }

    #[test]
    fn les_pages_de_l_app() {
        for url in [
            "tauri://localhost",
            "tauri://localhost/index.html#/canal",
            "http://tauri.localhost/",
            "https://tauri.localhost/index.html?mobile",
            "about:blank",
        ] {
            assert_eq!(decide_str(url, None), Navigation::App, "{url}");
        }
        // Le serveur de Vite, en développement seulement.
        assert_eq!(decide_str("http://localhost:1420/", Some("http://localhost:1420")), Navigation::App);
        assert_eq!(decide_str("http://localhost:1420/", None), Navigation::Refused);
    }

    #[test]
    fn liens_ouverts_dans_le_navigateur() {
        for url in [
            "https://www.tchap.gouv.fr/",
            "http://exemple.fr/page?x=1",
            "mailto:agent@exemple.gouv.fr",
            // Ressemblent à l'app, mais n'en sont pas.
            "https://tauri.localhost.exemple.fr/",
            "https://tauri.localhost@exemple.fr/",
        ] {
            assert_eq!(decide_str(url, None), Navigation::Outside, "{url}");
        }
    }

    #[test]
    fn tout_le_reste_est_refuse() {
        for url in [
            "file:///etc/passwd",
            "data:text/html,<p>page</p>",
            "blob:tauri://localhost/9f1c",
            "javascript:alert(1)",
            "fr.gouv.social.alpaga://sso?state=abc",
            "tauri://autre/",
            "tauri://localhost:8080/",
            "http://tauri.localhost:8080/",
            "alpaga-media://localhost/image",
            "http://alpaga-media.localhost/image",
            "http://127.0.0.1:8080/",
            "http://[::1]/",
            // Écritures détournées de l'appareil lui-même (#528).
            "http://localhost./",
            "http://x.localhost./",
            "http://[::ffff:127.0.0.1]/",
            "http://[::ffff:0.0.0.0]/",
            "http://LOCALHOST/",
            "http://2130706433/",
            "http://0x7f.1/",
            "ftp://exemple.fr/fichier",
            "about:config",
        ] {
            assert_eq!(decide_str(url, None), Navigation::Refused, "{url}");
        }
    }
}
