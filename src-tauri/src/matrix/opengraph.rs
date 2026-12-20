//! Aperçu d'un lien, côté expéditeur (#16, lot 3) : le moteur lit la page
//! (Open Graph) pour que la zone de saisie montre son titre, sa description et
//! son image, puis les joigne au message. Les destinataires ne contactent
//! jamais le site.
//!
//! La page vient d'Internet, l'adresse d'un message : garde-fous.
//! - **Pas d'adresse locale** : le résolveur DNS refuse un nom dont une
//!   adresse n'est pas publique (boucle locale, réseau privé, lien local…),
//!   et l'adresse de départ comme chaque redirection (trois au plus) est
//!   vérifiée : un nom ou une redirection piégés ne mènent ni à l'appareil ni
//!   au réseau de l'agent. Pas de mandataire non plus : la résolution, et
//!   donc la vérification, restent ici.
//! - **Rien de l'agent** : ni cookie, ni `Referer`, ni identifiant ; un
//!   `User-Agent` générique.
//! - **Peu** : `text/html` seulement, 5 s en tout, 256 Ko lus au plus.
//! - **Un lecteur de `<meta>` fait main**, qui ne panique jamais : il ne
//!   découpe le texte qu'aux caractères ASCII qu'il cherche.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use matrix_sdk::reqwest::{
    self,
    dns::{Addrs, Name, Resolve, Resolving},
    header, redirect,
};
use serde::Serialize;
use url::{Host, Url};

/// Délai pour toute la lecture, connexion et redirections comprises.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Octets lus au plus : les balises `<meta>` sont dans l'en-tête de la page.
const MAX_BYTES: usize = 256 * 1024;
/// Redirections suivies au plus.
const MAX_REDIRECTS: usize = 3;
/// Longueurs gardées, en caractères, comme pour les aperçus reçus.
const MAX_TITLE: usize = 200;
const MAX_DESCRIPTION: usize = 400;
const MAX_URL: usize = 2048;

/// Ce que la zone de saisie montre d'un lien, avant de le joindre au message.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagePreview {
    /// L'adresse demandée, telle qu'elle est écrite dans le message.
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// Adresse absolue de l'image de la page (`og:image`), `http(s)`.
    pub image: Option<String>,
}

/// Lit la page de `url` et en tire son aperçu ; rien si elle n'en a pas.
pub async fn fetch(url: &str) -> Result<Option<PagePreview>> {
    let parsed = Url::parse(url).context("adresse invalide")?;
    if url.len() > MAX_URL || !allowed(&parsed) {
        bail!("adresse refusée");
    }
    let mut response = client()?
        .get(parsed)
        .header(header::ACCEPT, "text/html")
        .send()
        .await
        .context("page injoignable")?
        .error_for_status()
        .context("page refusée")?;
    let html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim_start().to_ascii_lowercase().starts_with("text/html"));
    if !html {
        return Ok(None);
    }
    let base = response.url().clone();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.context("lecture de la page")? {
        let room = MAX_BYTES - bytes.len();
        bytes.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if bytes.len() == MAX_BYTES {
            break;
        }
    }
    let preview = parse(&String::from_utf8_lossy(&bytes), &base);
    let empty = preview.title.is_none() && preview.description.is_none();
    Ok((!empty).then(|| PagePreview { url: url.to_owned(), ..preview }))
}

/// Octets d'une image d'aperçu téléchargée au plus (#16, lot 5).
const MAX_IMAGE_BYTES: usize = 1024 * 1024;

/// Image d'un aperçu, à envoyer avec le message (#16, lot 5).
pub struct PreviewImage {
    pub bytes: Vec<u8>,
    /// `image/png`, `image/jpeg` ou `image/webp`.
    pub mime: &'static str,
}

/// Télécharge l'image d'un aperçu, avec les garde-fous de la page : adresse
/// et redirections vérifiées, résolveur public, 5 s ; png, jpeg ou webp
/// seulement, le type annoncé confirmé par les premiers octets ; 1 Mo au plus,
/// sinon rien (une image tronquée ne s'envoie pas).
pub async fn fetch_image(url: &str) -> Result<PreviewImage> {
    let parsed = Url::parse(url).context("adresse invalide")?;
    if url.len() > MAX_URL || !allowed(&parsed) {
        bail!("adresse refusée");
    }
    let mut response = client()?
        .get(parsed)
        .header(header::ACCEPT, "image/png, image/jpeg, image/webp")
        .send()
        .await
        .context("image injoignable")?
        .error_for_status()
        .context("image refusée")?;
    let declared = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.split(';').next().unwrap_or_default().trim().to_ascii_lowercase())
        .unwrap_or_default();
    let Some(mime) = ["image/png", "image/jpeg", "image/webp"].into_iter().find(|m| *m == declared) else {
        bail!("type d'image refusé");
    };
    if response.content_length().is_some_and(|length| length > MAX_IMAGE_BYTES as u64) {
        bail!("image trop lourde");
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.context("lecture de l'image")? {
        if bytes.len() + chunk.len() > MAX_IMAGE_BYTES {
            bail!("image trop lourde");
        }
        bytes.extend_from_slice(&chunk);
    }
    if image_kind(&bytes) != Some(mime) {
        bail!("contenu de l'image différent de son type");
    }
    Ok(PreviewImage { bytes, mime })
}

/// Type d'une image d'après ses premiers octets : png, jpeg ou webp.
fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// En-tête des lectures de page (#622) : il dit honnêtement qui lit, sans se
/// faire passer pour un navigateur. service-public.gouv.fr refusait
/// « Mozilla/5.0 (compatible; link-preview) » (réponse 499) et accepte celui-ci.
const USER_AGENT: &str =
    concat!("Alpaga/", env!("CARGO_PKG_VERSION"), " (link preview; +https://github.com/SocialGouv-OpenSource/alpaga)");

fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .dns_resolver(Arc::new(PublicOnly))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS {
                attempt.error("trop de redirections")
            } else if !allowed(attempt.url()) {
                attempt.error("redirection refusée")
            } else {
                attempt.follow()
            }
        }))
        .no_proxy()
        .referer(false)
        // Sans l'option `cookies` de reqwest, aucun cookie n'est gardé ni envoyé.
        .user_agent(USER_AGENT)
        .timeout(TIMEOUT)
        .connect_timeout(TIMEOUT)
        .build()
        .context("client HTTP des aperçus")
}

/// Adresse qu'on peut lire : `http(s)`, et ni l'appareil ni une adresse IP non
/// publique écrite telle quelle (le résolveur vérifie les noms).
fn allowed(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    match url.host() {
        Some(Host::Domain(domain)) => {
            let domain = domain.strip_suffix('.').unwrap_or(domain);
            !domain.is_empty() && domain != "localhost" && !domain.ends_with(".localhost")
        }
        Some(Host::Ipv4(ip)) => public(IpAddr::V4(ip)),
        Some(Host::Ipv6(ip)) => public(IpAddr::V6(ip)),
        None => false,
    }
}

/// Une adresse joignable depuis Internet : ni l'appareil, ni un réseau privé,
/// ni une adresse réservée.
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => public_v4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => public_v4(v4),
            None => public_v6(ip),
        },
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        // Partage d'adresses des opérateurs (100.64.0.0/10), bancs d'essai
        // (198.18.0.0/15), réservé (240.0.0.0/4).
        || (a == 100 && (64..128).contains(&b))
        || (a == 198 && (18..20).contains(&b))
        || a >= 240)
}

fn public_v6(ip: Ipv6Addr) -> bool {
    let segments = ip.segments();
    let first = segments[0];
    // NAT64 (64:ff9b::/96) et 6to4 (2002::/16) portent une IPv4 : elle est
    // jugée comme telle.
    if segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        let [a, b] = segments[6].to_be_bytes();
        let [c, d] = segments[7].to_be_bytes();
        return public_v4(Ipv4Addr::new(a, b, c, d));
    }
    if first == 0x2002 {
        let [a, b] = segments[1].to_be_bytes();
        let [c, d] = segments[2].to_be_bytes();
        return public_v4(Ipv4Addr::new(a, b, c, d));
    }
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        // Adresses locales uniques (fc00::/7) et liens locaux (fe80::/10).
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        // Documentation (2001:db8::/32).
        || (first == 0x2001 && ip.segments()[1] == 0x0db8))
}

/// Résolveur DNS qui refuse un nom dont une seule adresse n'est pas publique :
/// un nom piégé ne peut pas viser le réseau de l'agent, même en mêlant ses
/// adresses.
struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let addrs = resolve_public(&host).await?;
            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}

async fn resolve_public(host: &str) -> Result<Vec<SocketAddr>, Box<dyn std::error::Error + Send + Sync>> {
    // La résolution du système, hors du fil asynchrone (tokio est sans `net`).
    let name = host.to_owned();
    let addrs: Vec<SocketAddr> =
        tokio::task::spawn_blocking(move || (name.as_str(), 0).to_socket_addrs()).await??.collect();
    if addrs.is_empty() {
        return Err(anyhow!("nom inconnu").into());
    }
    if addrs.iter().any(|addr| !public(addr.ip())) {
        return Err(anyhow!("adresse non publique").into());
    }
    Ok(addrs)
}

// ------------------------------------------------------------- lecteur HTML

/// L'aperçu d'une page HTML : Open Graph d'abord, puis Twitter, puis la
/// description et le titre ordinaires. `base` résout une image relative.
fn parse(html: &str, base: &Url) -> PagePreview {
    let metas = metas(html);
    let first = |keys: &[&str]| {
        keys.iter().find_map(|key| metas.iter().find(|(k, v)| k == key && !v.trim().is_empty()).map(|(_, v)| v.clone()))
    };
    let title = first(&["og:title", "twitter:title"]).or_else(|| title_tag(html));
    let description = first(&["og:description", "twitter:description", "description"]);
    let image = first(&["og:image", "og:image:url", "og:image:secure_url", "twitter:image"])
        .and_then(|src| base.join(src.trim()).ok())
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.as_str().len() <= MAX_URL)
        .map(String::from);
    PagePreview {
        url: String::new(),
        title: title.and_then(|t| clean(&t, MAX_TITLE)),
        description: description.and_then(|d| clean(&d, MAX_DESCRIPTION)),
        image,
    }
}

/// Les `<meta>` de la page : (`property` ou `name`, en minuscules ; `content`).
fn metas(html: &str) -> Vec<(String, String)> {
    // Minuscules ASCII seulement : mêmes octets aux mêmes places que `html`.
    let lower = html.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = lower.get(from..).and_then(|rest| rest.find("<meta")).map(|at| from + at) {
        let Some(end) = lower.get(start..).and_then(|rest| rest.find('>')).map(|at| start + at) else { break };
        // Coupé à `<` et `>`, octets ASCII : toujours à la limite d'un caractère.
        let attributes = attributes(html.get(start + "<meta".len()..end).unwrap_or_default());
        let key =
            attributes.iter().find(|(name, _)| name == "property" || name == "name").map(|(_, v)| v.to_lowercase());
        let content = attributes.iter().find(|(name, _)| name == "content").map(|(_, v)| v.clone());
        if let (Some(key), Some(content)) = (key, content) {
            found.push((key, content));
        }
        from = end + 1;
        if found.len() > 200 {
            break;
        }
    }
    found
}

/// Les attributs d'une balise : (nom en minuscules, valeur décodée).
fn attributes(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = tag.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace() || *c == '/').is_some() {}
        let mut name = String::new();
        while let Some(c) = chars.next_if(|c| !c.is_whitespace() && *c != '=' && *c != '/') {
            name.push(c.to_ascii_lowercase());
        }
        if name.is_empty() {
            if chars.next().is_none() {
                break;
            }
            continue;
        }
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let mut value = String::new();
        if chars.next_if_eq(&'=').is_some() {
            while chars.next_if(|c| c.is_whitespace()).is_some() {}
            match chars.next_if(|c| *c == '"' || *c == '\'') {
                Some(quote) => {
                    for c in chars.by_ref() {
                        if c == quote {
                            break;
                        }
                        value.push(c);
                    }
                }
                None => {
                    while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
                        value.push(c);
                    }
                }
            }
        }
        out.push((name, decode(&value)));
        if out.len() > 50 {
            break;
        }
    }
    out
}

/// Le texte de `<title>`, s'il y en a un.
fn title_tag(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = lower.find("<title")?;
    let start = open + lower.get(open..)?.find('>')? + 1;
    let end = start + lower.get(start..)?.find("</title")?;
    Some(decode(html.get(start..end)?))
}

/// Les entités HTML courantes ; une entité inconnue reste telle quelle.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = rest.find(';').filter(|&end| end <= 10).map(|end| (&rest[1..end], end));
        let decoded = entity.and_then(|(name, end)| {
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)
                }
            }?;
            Some((c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Une ligne, sans caractères de contrôle, coupée à `max` caractères ; rien
/// si elle est vide.
fn clean(text: &str, max: usize) -> Option<String> {
    let line = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return None;
    }
    let mut cut: String = line.chars().take(max).collect();
    if cut.len() < line.len() {
        cut.push('…');
    }
    Some(cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'en-tête dit qui lit la page, sans se faire passer pour un navigateur (#622).
    #[test]
    fn en_tete_honnete() {
        assert!(USER_AGENT.starts_with(&format!("Alpaga/{} ", env!("CARGO_PKG_VERSION"))), "{USER_AGENT}");
        assert!(USER_AGENT.contains("+https://github.com/SocialGouv-OpenSource/alpaga"), "{USER_AGENT}");
        assert!(!USER_AGENT.contains("Mozilla"), "{USER_AGENT}");
        assert!(USER_AGENT.is_ascii(), "un en-tête HTTP reste en ASCII");
    }

    fn base() -> Url {
        Url::parse("https://docs.exemple.fr/cr/jeudi").unwrap()
    }

    const PAGE: &str = r#"<!doctype html><html><head>
        <title>Titre de secours</title>
        <META property="og:title" content="Compte rendu &amp; suites" />
        <meta name='description' content='Description ordinaire'>
        <meta property=og:description content="Réunion d&#39;équipe &#x2014; jeudi">
        <meta property="og:image" content="/images/couverture.png">
        </head><body>…</body></html>"#;

    #[test]
    fn open_graph_d_abord() {
        let preview = parse(PAGE, &base());
        assert_eq!(preview.title.as_deref(), Some("Compte rendu & suites"));
        assert_eq!(preview.description.as_deref(), Some("Réunion d'équipe — jeudi"));
        assert_eq!(preview.image.as_deref(), Some("https://docs.exemple.fr/images/couverture.png"));
    }

    #[test]
    fn a_defaut_le_titre_et_la_description_ordinaires() {
        let page = "<html><head><title>  Ma\n page  </title><meta name=\"description\" content=\"Résumé\"></head>";
        let preview = parse(page, &base());
        assert_eq!(preview.title.as_deref(), Some("Ma page"));
        assert_eq!(preview.description.as_deref(), Some("Résumé"));
        assert_eq!(preview.image, None);
    }

    #[test]
    fn une_image_qui_n_est_pas_web_est_ignoree() {
        let page = r#"<meta property="og:title" content="T"><meta property="og:image" content="javascript:alert(1)">"#;
        assert_eq!(parse(page, &base()).image, None);
        let page = r#"<meta property="og:image" content="data:image/png;base64,AAAA">"#;
        assert_eq!(parse(page, &base()).image, None);
    }

    #[test]
    fn pages_mal_formees_sans_panique() {
        let pages = [
            "",
            "<meta",
            "<meta property=\"og:title\" content=\"jamais fermé",
            "<meta property='og:title' content='a'",
            "<title>sans fin",
            "<title",
            "<meta =\"x\" ==== content>",
            "<meta property=og:title content=Sans guillemets>",
            "&&&&;&#;&#x;&#xZZ;&#99999999999;&amp",
            "<meta content=\"Avant la propriété\" property=\"og:title\">",
            "<meta property=\"og:title\" content=\"\u{1F600} émoji &#128512;\">",
            "<meta\u{a0}property=\"og:title\"\u{3000}content=\"espaces étranges\">",
            "<<<<meta>>>>",
        ];
        for page in pages {
            let _ = parse(page, &base());
        }
        // Chaque début d'une vraie page, coupé n'importe où : jamais de panique.
        let page = format!("{PAGE}<meta property=\"og:title\" content=\"é\u{1F600}ü\">");
        for (at, _) in page.char_indices() {
            let _ = parse(&page[..at], &base());
        }
        assert_eq!(
            parse("<meta content=\"Avant la propriété\" property=\"og:title\">", &base()).title.as_deref(),
            Some("Avant la propriété")
        );
        assert_eq!(decode("&#99999999999;"), "&#99999999999;");
    }

    #[test]
    fn textes_bornes() {
        let page = format!(r#"<meta property="og:title" content="{}">"#, "x".repeat(MAX_TITLE + 10));
        assert_eq!(parse(&page, &base()).title.unwrap().chars().count(), MAX_TITLE + 1);
    }

    #[test]
    fn adresses_refusees_avant_toute_connexion() {
        for url in [
            "http://localhost/",
            "http://localhost./",
            "http://intranet.localhost/",
            "http://127.0.0.1/",
            "http://10.1.2.3/",
            "http://192.168.1.1/",
            "http://172.16.0.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/",
            "http://0.0.0.0/",
            "http://[::1]/",
            "http://[fe80::1]/",
            "http://[fd00::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[64:ff9b::7f00:1]/",
            "http://[64:ff9b::a00:1]/",
            "http://[2002:c0a8:101::1]/",
            "http://[2002:7f00:1::1]/",
            "http://2130706433/",
            "http://utilisateur:secret@docs.exemple.fr/",
            "ftp://docs.exemple.fr/",
            "file:///etc/passwd",
        ] {
            assert!(!allowed(&Url::parse(url).unwrap()), "{url}");
        }
        for url in [
            "https://docs.exemple.fr/cr",
            "http://93.184.215.14/",
            "https://[2a00:1450:4007::1]/",
            "http://[64:ff9b::5db8:d70e]/",
            "http://[2002:5db8:d70e::1]/",
        ] {
            assert!(allowed(&Url::parse(url).unwrap()), "{url}");
        }
    }

    #[test]
    fn type_d_image_par_ses_premiers_octets() {
        assert_eq!(image_kind(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(image_kind(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]), Some("image/jpeg"));
        assert_eq!(image_kind(b"RIFF\x10\0\0\0WEBPVP8 "), Some("image/webp"));
        // SVG (script possible), GIF, HTML déguisé, trop court : refusés.
        for bytes in [&b"<svg xmlns=\"http://www.w3.org/2000/svg\">"[..], b"GIF89a", b"<html>", b"\x89PN", b""] {
            assert_eq!(image_kind(bytes), None, "{bytes:?}");
        }
    }

    #[tokio::test]
    async fn image_d_une_adresse_locale_refusee_sans_connexion() {
        for url in ["http://127.0.0.1/image.png", "http://localhost/image.png", "file:///etc/image.png"] {
            assert!(fetch_image(url).await.is_err(), "{url}");
        }
    }

    #[tokio::test]
    async fn le_resolveur_refuse_un_nom_qui_mene_a_l_appareil() {
        assert!(resolve_public("localhost").await.is_err());
    }
}
