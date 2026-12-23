//! Les fichiers d'un onglet : ce que son protocole propre sert à sa page.
//!
//! Trois sources, et rien d'autre : les fichiers que le moteur a écrits pour
//! cette ouverture, ceux que la déclaration embarque, et le dossier qu'elle
//! nomme. Aucun chemin ne sort de ce dossier.

use std::path::{Component, Path};

use tauri::http::{Response, StatusCode, header};

use super::regles::Rules;

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

/// Le chemin demandé, tel qu'il se lit dans le dossier servi. Rien si le
/// chemin peut en sortir ou se lire de deux façons : `..`, chemin absolu,
/// caractère encodé (`%2e`), barre inversée, caractère de contrôle.
fn inside(path: &str) -> Option<&str> {
    let relative = match path.strip_prefix('/')? {
        "" => "index.html",
        other => other,
    };
    let odd = relative.chars().any(|c| c == '%' || c == '\\' || c == ':' || c.is_control());
    let plain = Path::new(relative).components().all(|part| matches!(part, Component::Normal(_)));
    (!odd && plain && !relative.starts_with('/') && !relative.ends_with('/')).then_some(relative)
}

/// Répond à une demande de la page. `nonce` : l'aléa du moment, pour les
/// scripts écrits dans `index.html`.
///
/// La politique de contenu part avec **chaque** réponse, 404 compris. Une vue
/// peut ouvrir comme page tout ce que ce protocole sert : une autre page, un
/// SVG, `/Index.html` sur un disque qui ignore la casse. Et un fil de travail
/// suit la politique de son propre script.
pub fn serve(rules: &Rules, path: &str, nonce: Result<String, getrandom::Error>) -> Response<Vec<u8>> {
    let respond = |status: StatusCode, kind: &str, nonce: Option<&str>, body: Vec<u8>| {
        Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, kind)
            .header(header::CONTENT_SECURITY_POLICY, rules.csp(nonce))
            .header("permissions-policy", rules.features())
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, rules.integration.origin())
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CACHE_CONTROL, "no-store")
            .body(body)
            .expect("réponse valide")
    };
    let refuse = |status| respond(status, "text/plain; charset=utf-8", None, Vec::new());
    let Some(relative) = inside(path) else { return refuse(StatusCode::NOT_FOUND) };
    let Some(bytes) = read(rules, relative) else { return refuse(StatusCode::NOT_FOUND) };
    if relative != "index.html" {
        return respond(StatusCode::OK, mime(relative), None, bytes);
    }
    let nonce = match nonce {
        Ok(nonce) => nonce,
        Err(error) => {
            tracing::error!("coque : pas d'aléa pour la page : {error}");
            return refuse(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };
    // Les scripts écrits dans la page portent le nonce de sa politique.
    let html = String::from_utf8_lossy(&bytes).replace("<script>", &format!("<script nonce=\"{nonce}\">"));
    respond(StatusCode::OK, mime(relative), Some(&nonce), html.into_bytes())
}

/// Le contenu d'un fichier : écrit par le moteur, embarqué, ou lu dans le
/// dossier déclaré. Pas les cartes de sources, qui ne servent pas à la page.
fn read(rules: &Rules, relative: &str) -> Option<Vec<u8>> {
    if let Some(file) = rules.generated.iter().find(|file| file.path == relative) {
        return Some(file.body.clone());
    }
    if let Some(file) = rules.integration.embedded.iter().find(|file| file.path == relative) {
        return Some(file.body.to_vec());
    }
    let root = rules.root.as_deref().filter(|_| !relative.ends_with(".map"))?;
    std::fs::read(root.join(relative)).ok()
}

pub fn nonce() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::coque::{declaration::Integration, regles::Generated};

    const SERVED: Integration = {
        let mut integration = Integration::new("essai", "alpaga-essai");
        integration.own_code = true;
        integration.title = "Essai";
        integration.empty.phrase = "Rien d'ouvert.";
        integration.setting.title = "Essai";
        integration.folder = Some("essai");
        integration.generated = &["config.json"];
        integration
    };

    /// Un dossier servi, et un fichier à côté, hors de lui.
    fn folder(name: &str) -> (PathBuf, Rules) {
        let dir = std::env::temp_dir().join(format!("alpaga-coque-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("servi");
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::write(dir.join("secret.txt"), "hors du dossier").unwrap();
        std::fs::write(root.join("index.html"), "<html><script>window.global = window;</script><script type=\"module\" src=\"./assets/a.js\"></script></html>").unwrap();
        std::fs::write(root.join("assets/a.js"), "1").unwrap();
        std::fs::write(root.join("assets/a.js.map"), "{}").unwrap();
        let generated = vec![Generated { path: "config.json", body: b"{\"a\":1}".to_vec() }];
        let rules = Rules::new(&SERVED, Vec::new(), Some(root), generated).unwrap();
        (dir, rules)
    }

    fn get(rules: &Rules, path: &str) -> Response<Vec<u8>> {
        serve(rules, path, Ok("0123456789abcdef0123456789abcdef".into()))
    }

    fn header_of(response: &Response<Vec<u8>>, name: header::HeaderName) -> String {
        response.headers().get(name).map(|value| value.to_str().unwrap().to_owned()).unwrap_or_default()
    }

    /// La page sort avec sa politique de contenu, et ses scripts écrits dans le
    /// HTML en portent le nonce ; le script du paquet reste chargé par `'self'`.
    #[test]
    fn la_page_porte_sa_csp_et_son_nonce() {
        let (dir, rules) = folder("page");
        for path in ["/", "/index.html"] {
            let response = get(&rules, path);
            assert_eq!(response.status(), StatusCode::OK);
            let policy = header_of(&response, header::CONTENT_SECURITY_POLICY);
            assert!(policy.contains("script-src 'self' 'nonce-0123456789abcdef0123456789abcdef';"));
            assert!(policy.contains("connect-src 'self';"));
            assert_eq!(policy.contains("sandbox allow-scripts allow-same-origin"), cfg!(windows));
            let features = header_of(&response, header::HeaderName::from_static("permissions-policy"));
            assert!(features.starts_with("microphone=(), camera=(), "));
            let html = String::from_utf8(response.body().clone()).unwrap();
            assert!(html.contains("<script nonce=\"0123456789abcdef0123456789abcdef\">window.global"));
            assert!(html.contains("<script type=\"module\" src=\"./assets/a.js\">"));
        }
        // Sans aléa, pas de page.
        let failed = serve(&rules, "/", Err(getrandom::Error::UNSUPPORTED));
        assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(nonce().unwrap().len(), 32);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Chaque réponse porte les deux politiques, puisque la page peut naviguer
    /// vers tout ce qui est servi. Le nonce, lui, ne sort qu'avec `index.html`.
    #[test]
    fn toute_reponse_porte_les_deux_politiques() {
        let (dir, rules) = folder("politiques");
        let root = dir.join("servi");
        std::fs::write(root.join("autre.html"), "<script>1</script>").unwrap();
        std::fs::write(root.join("dessin.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
        let bare = |path: &str| {
            let response = get(&rules, path);
            assert_eq!(header_of(&response, header::CONTENT_SECURITY_POLICY), rules.csp(None), "{path}");
            assert_eq!(header_of(&response, header::HeaderName::from_static("permissions-policy")), rules.features());
            assert!(!String::from_utf8_lossy(response.body()).contains("nonce"), "{path}");
            response.status()
        };
        for path in ["/autre.html", "/dessin.svg", "/assets/a.js", "/config.json"] {
            assert_eq!(bare(path), StatusCode::OK, "{path}");
        }
        for path in ["/absent.js", "/../secret.txt", "/assets/a.js.map", ""] {
            assert_eq!(bare(path), StatusCode::NOT_FOUND, "{path}");
        }
        // Trouvée ou non, selon que le disque ignore la casse.
        for path in ["/Index.html", "/INDEX.HTML", "/index.HTML"] {
            bare(path);
        }
        // Sans aléa, pas de page, mais toujours la politique.
        let failed = serve(&rules, "/", Err(getrandom::Error::UNSUPPORTED));
        assert_eq!(header_of(&failed, header::CONTENT_SECURITY_POLICY), rules.csp(None));
        assert!(rules.csp(None).contains("script-src 'self';") && !rules.csp(None).contains("nonce"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Une page écrite par le moteur passe par la même porte que celle du dossier.
    #[test]
    fn une_page_ecrite_par_le_moteur_porte_sa_politique() {
        const WRITTEN: Integration = {
            let mut integration = SERVED;
            integration.folder = None;
            integration.generated = &["index.html"];
            integration
        };
        let file = Generated { path: "index.html", body: b"<script>1</script>".to_vec() };
        let rules = Rules::new(&WRITTEN, Vec::new(), None, vec![file]).unwrap();
        let response = get(&rules, "/");
        let nonce = "0123456789abcdef0123456789abcdef";
        assert_eq!(header_of(&response, header::CONTENT_SECURITY_POLICY), rules.csp(Some(nonce)));
        assert_eq!(response.body(), format!("<script nonce=\"{nonce}\">1</script>").as_bytes());
    }

    /// Le protocole propre ne sert que le dossier déclaré.
    #[test]
    fn rien_hors_du_dossier_declare() {
        let (dir, rules) = folder("dossier");
        let script = get(&rules, "/assets/a.js");
        assert_eq!(script.status(), StatusCode::OK);
        assert_eq!(header_of(&script, header::CONTENT_TYPE), "text/javascript; charset=utf-8");
        assert_eq!(header_of(&script, header::ACCESS_CONTROL_ALLOW_ORIGIN), SERVED.origin());
        let secret = dir.join("secret.txt");
        let absolute = secret.to_str().unwrap().to_owned();
        for path in [
            "/../secret.txt",
            "/assets/../../secret.txt",
            "/assets/../index.html",
            "/./index.html",
            "//etc/passwd",
            "/etc/passwd",
            "etc/passwd",
            "",
            "/%2e%2e/secret.txt",
            "/..%2fsecret.txt",
            "/%2e%2e%2fsecret.txt",
            "/assets%2fa.js",
            "/assets/a%2ejs",
            "/..\\secret.txt",
            "/assets\\a.js",
            "/C:/Windows/win.ini",
            "/assets/a.js\0.png",
            "/assets/",
            "/assets",
            "/assets/a.js.map",
            "/absent.js",
            absolute.as_str(),
            &format!("/{absolute}"),
        ] {
            assert_eq!(get(&rules, path).status(), StatusCode::NOT_FOUND, "{path:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Un fichier écrit par le moteur est servi avant le dossier.
    #[test]
    fn les_fichiers_ecrits_par_le_moteur() {
        let (dir, rules) = folder("ecrits");
        let response = get(&rules, "/config.json");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.body(), b"{\"a\":1}");
        assert_eq!(header_of(&response, header::CONTENT_TYPE), "application/json");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Sans dossier déclaré, rien n'est lu sur le disque.
    #[test]
    fn sans_dossier_rien_n_est_servi() {
        const BARE: Integration = {
            let mut integration = Integration::new("nue", "alpaga-nue");
            integration.own_code = true;
            integration.title = "Nue";
            integration.empty.phrase = "Rien.";
            integration.setting.title = "Nue";
            integration
        };
        let rules = Rules::new(&BARE, Vec::new(), None, Vec::new()).unwrap();
        for path in ["/", "/index.html", "/config.json", "/etc/passwd"] {
            assert_eq!(get(&rules, path).status(), StatusCode::NOT_FOUND, "{path}");
        }
    }
}
