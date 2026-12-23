//! Le réseau d'un onglet : les serveurs que sa page peut joindre, et la
//! politique de contenu (CSP) qui l'y tient.
//!
//! La page ne choisit pas ses serveurs. Le moteur lit leurs adresses avant
//! d'ouvrir l'onglet ; chacune passe par [`Host::parse`], qui n'en garde que le
//! schéma et le nom. Une adresse qui n'entre pas dans ce moule est refusée, et
//! l'onglet ne s'ouvre pas : il n'y a pas de politique ouverte en repli.
//!
//! Aucune intégration ne déclare encore de réseau : la lecture d'une adresse ne sert qu'aux
//! essais, qui tiennent la règle prête.

#![cfg_attr(not(test), allow(dead_code))]

use super::declaration::{Form, Integration, Network};

/// Un serveur que la page peut joindre : un schéma, un nom, le port du schéma.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    scheme: Scheme,
    name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Https,
    Wss,
}

impl Scheme {
    const fn text(self) -> &'static str {
        match self {
            Scheme::Https => "https",
            Scheme::Wss => "wss",
        }
    }
}

/// Pourquoi une adresse n'est pas un serveur acceptable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Unreadable,
    Scheme,
    Credentials,
    Port,
    Name,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refused::Unreadable => "adresse illisible",
            Refused::Scheme => "ni https ni wss",
            Refused::Credentials => "identifiants dans l'adresse",
            Refused::Port => "port inattendu",
            Refused::Name => "serveur sans nom de domaine",
        })
    }
}

impl std::error::Error for Refused {}

impl Host {
    /// Lit une adresse reçue d'un serveur. Seuls `https` et `wss` passent, sur
    /// leur port (443), vers un nom de domaine, sans identifiants. Le chemin,
    /// la requête et le fragment sont laissés de côté : ils n'entrent jamais
    /// dans la politique de contenu.
    pub fn parse(address: &str) -> Result<Self, Refused> {
        // `Url::parse` retire les blancs autour et les sauts de ligne dedans :
        // une adresse qui en porte n'est pas celle qu'on croit lire.
        if address.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(Refused::Unreadable);
        }
        let url = url::Url::parse(address).map_err(|_| Refused::Unreadable)?;
        let scheme = match url.scheme() {
            "https" => Scheme::Https,
            "wss" => Scheme::Wss,
            _ => return Err(Refused::Scheme),
        };
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Refused::Credentials);
        }
        // `port()` ne rend rien pour le port du schéma, même écrit (`:443`).
        if url.port().is_some() {
            return Err(Refused::Port);
        }
        let Some(url::Host::Domain(name)) = url.host() else { return Err(Refused::Name) };
        let plain = |label: &str| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        // Un nom complet : au moins deux parties, pas de `*`, pas d'adresse IP, ni
        // un nom en `.localhost`, qui désigne ce poste : l'app et les onglets.
        let labels: Vec<&str> = name.split('.').collect();
        let numeric = labels.iter().all(|label| label.chars().all(|c| c.is_ascii_digit()));
        let here = labels.last() == Some(&"localhost");
        if name.len() > 253 || labels.len() < 2 || numeric || here || !labels.iter().all(|label| plain(label)) {
            return Err(Refused::Name);
        }
        Ok(Self { scheme, name: name.to_owned() })
    }

    /// Ce qui s'écrit dans la politique de contenu : `schéma://nom`.
    pub fn source(&self) -> String {
        format!("{}://{}", self.scheme.text(), self.name)
    }
}

/// Vérifie que ces serveurs tiennent dans ce que la déclaration demande.
pub fn within(integration: &Integration, hosts: &[Host]) -> Result<(), String> {
    match integration.network {
        Network::None if hosts.is_empty() => Ok(()),
        Network::None => Err("cette intégration ne déclare aucun réseau".into()),
        Network::ReadBeforeOpening { max } if hosts.len() <= max => Ok(()),
        Network::ReadBeforeOpening { max } => Err(format!("plus de serveurs ({}) que déclaré ({max})", hosts.len())),
    }
}

/// La politique de contenu d'un onglet. `nonce` : pour les scripts écrits dans
/// son `index.html` ; sans lui, aucun script écrit ne passe. Tout part de `'none'` ; la déclaration rouvre
/// ce qu'elle a déclaré, et le réseau se limite à `hosts`.
///
/// Sous WebView2 (`Form::Host`), la page est aussi mise dans le bac à sable du
/// moteur web : ni fenêtre du navigateur (`print`, qui enregistre un PDF,
/// `alert`), ni nouvelle fenêtre, ni téléchargement. WebKit n'en ouvre aucune
/// sans que la vue le demande.
pub fn csp(integration: &Integration, hosts: &[Host], nonce: Option<&str>, form: Form) -> String {
    let page = integration.page;
    let local = |with: &'static str| -> &'static str { if page.local_data { with } else { "" } };
    let mut connect = String::from("connect-src 'self'");
    connect.push_str(local(" data: blob:"));
    let mut seen: Vec<String> = Vec::new();
    for host in hosts {
        let source = host.source();
        if !seen.contains(&source) {
            connect.push(' ');
            connect.push_str(&source);
            seen.push(source);
        }
    }
    let written = nonce.map(|nonce| format!(" 'nonce-{nonce}'")).unwrap_or_default();
    let mut policy = vec![
        "default-src 'none'".to_owned(),
        format!("script-src 'self'{written}{}", if page.wasm { " 'wasm-unsafe-eval'" } else { "" }),
        format!("style-src 'self'{}", if page.inline_styles { " 'unsafe-inline'" } else { "" }),
        format!("img-src 'self'{}", local(" data: blob:")),
        format!("media-src 'self'{}", local(" data: blob:")),
        format!("font-src 'self'{}", local(" data:")),
        format!("worker-src 'self'{}", local(" blob:")),
        // Sans `ipc:` ni `tauri:` : la page n'a pas d'autre canal vers le
        // moteur que celui de sa vue.
        connect,
        "frame-src 'none'".to_owned(),
        "object-src 'none'".to_owned(),
        "base-uri 'none'".to_owned(),
        "form-action 'none'".to_owned(),
    ];
    if form == Form::Host {
        policy.push("sandbox allow-scripts allow-same-origin".to_owned());
    }
    policy.join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coque::declaration::Page;

    fn connect(policy: &str) -> Vec<&str> {
        policy.split("; ").find_map(|directive| directive.strip_prefix("connect-src ")).unwrap().split(' ').collect()
    }

    /// Le serveur attendu est dans la politique, sous son schéma, et rien d'autre.
    #[test]
    fn le_serveur_attendu_et_rien_d_autre() {
        let mut integration = Integration::new("essai", "alpaga-essai");
        integration.network = Network::ReadBeforeOpening { max: 3 };
        let sons = Host::parse("wss://sons.exemple.fr").unwrap();
        let hosts = [
            Host::parse("https://jetons.exemple.fr/lire").unwrap(),
            sons.clone(),
            Host::parse("https://sons.exemple.fr").unwrap(),
            sons.clone(),
        ];
        let policy = csp(&integration, &hosts, Some("abc"), Form::HERE);
        assert_eq!(
            connect(&policy),
            ["'self'", "https://jetons.exemple.fr", "wss://sons.exemple.fr", "https://sons.exemple.fr"]
        );
        for open in [" https: ", " wss: ", " http: ", " ws: ", " * ", "ipc:", "tauri:", "'unsafe-eval'"] {
            assert!(!format!("{policy} ").contains(open), "{open}");
        }
        assert!(policy.starts_with("default-src 'none'; script-src 'self' 'nonce-abc'; style-src 'self'; "));
    }

    /// Sous WebView2, la page est aussi dans le bac à sable du moteur web.
    #[test]
    fn le_bac_a_sable_de_webview2() {
        let integration = Integration::new("essai", "alpaga-essai");
        let (mac, windows) =
            (csp(&integration, &[], Some("abc"), Form::Scheme), csp(&integration, &[], Some("abc"), Form::Host));
        assert!(!mac.contains("sandbox"));
        assert_eq!(windows, format!("{mac}; sandbox allow-scripts allow-same-origin"));
    }

    /// Sans réseau déclaré : `'self'` seul.
    #[test]
    fn sans_reseau_la_page_ne_joint_qu_elle() {
        let integration = Integration::new("essai", "alpaga-essai");
        assert_eq!(connect(&csp(&integration, &[], Some("abc"), Form::HERE)), ["'self'"]);
        assert!(within(&integration, &[]).is_ok());
        assert!(within(&integration, &[Host::parse("https://exemple.fr").unwrap()]).is_err());
    }

    /// Pas plus de serveurs que déclaré.
    #[test]
    fn pas_plus_de_serveurs_que_declare() {
        let mut integration = Integration::new("essai", "alpaga-essai");
        integration.network = Network::ReadBeforeOpening { max: 1 };
        let host = Host::parse("https://exemple.fr").unwrap();
        assert!(within(&integration, std::slice::from_ref(&host)).is_ok());
        assert!(within(&integration, &[host.clone(), host]).is_err());
    }

    /// Ce que la déclaration rouvre, et seulement cela.
    #[test]
    fn la_declaration_rouvre_ce_qu_elle_declare() {
        let mut integration = Integration::new("essai", "alpaga-essai");
        integration.page = Page { wasm: true, inline_styles: true, local_data: true };
        let policy = csp(&integration, &[], Some("abc"), Form::HERE);
        assert!(policy.contains("script-src 'self' 'nonce-abc' 'wasm-unsafe-eval';"));
        assert!(policy.contains("style-src 'self' 'unsafe-inline';"));
        assert!(policy.contains("worker-src 'self' blob:;"));
        assert_eq!(connect(&policy), ["'self'", "data:", "blob:"]);
        // Jamais de script écrit dans la page sans nonce, ni d'`eval`.
        assert!(!policy.contains("script-src 'self' 'unsafe-inline'") && !policy.contains("'unsafe-eval'"));
    }

    /// Seuls `https` et `wss` passent.
    #[test]
    fn les_autres_schemas_sont_refuses() {
        for address in [
            "http://exemple.fr",
            "ws://exemple.fr",
            "ftp://exemple.fr",
            "file:///etc/passwd",
            "data:text/plain,x",
            "blob:https://exemple.fr/1",
            "javascript:alert(1)",
            "tauri://localhost",
            "ipc://localhost",
            "alpaga-media://localhost/x",
        ] {
            assert_eq!(Host::parse(address), Err(Refused::Scheme), "{address}");
        }
        for address in ["", "exemple.fr", "//exemple.fr", "https://", "pas une adresse"] {
            assert_eq!(Host::parse(address), Err(Refused::Unreadable), "{address}");
        }
    }

    /// Identifiants, port, chemin piégé : refusés, ou réduits au nom du serveur.
    #[test]
    fn les_adresses_piegees_sont_traitees_proprement() {
        assert_eq!(Host::parse("https://moi:secret@exemple.fr"), Err(Refused::Credentials));
        assert_eq!(Host::parse("wss://moi@exemple.fr"), Err(Refused::Credentials));
        // Le vrai serveur est après le `@`.
        assert_eq!(Host::parse("https://exemple.fr@ailleurs.example"), Err(Refused::Credentials));
        for address in
            ["https://exemple.fr:8443", "wss://exemple.fr:7880", "https://exemple.fr:80", "wss://exemple.fr:0"]
        {
            assert_eq!(Host::parse(address), Err(Refused::Port), "{address}");
        }
        // Le port du schéma, même écrit, est le port attendu.
        assert_eq!(Host::parse("https://exemple.fr:443").unwrap().source(), "https://exemple.fr");
        for address in [
            "https://127.0.0.1",
            "https://[::1]",
            "https://localhost",
            "https://tauri.localhost",
            "https://ipc.localhost",
            "wss://alpaga-studio.localhost",
            "https://Alpaga-Studio.LOCALHOST",
            "https://*.exemple.fr",
            "https://exemple.fr.",
            "https://-exemple.fr",
            "https://2130706433",
            "https://exemple",
        ] {
            assert_eq!(Host::parse(address), Err(Refused::Name), "{address}");
        }
        for address in [
            "https://exemple.fr\n.ailleurs.example",
            " https://exemple.fr",
            "https://exemple.fr/a b",
            "https://exem\tple.fr",
        ] {
            assert_eq!(Host::parse(address), Err(Refused::Unreadable), "{address}");
        }
        // Le chemin, la requête et le fragment n'entrent jamais dans la politique.
        for address in [
            "https://exemple.fr/;script-src%20*",
            "https://exemple.fr/'unsafe-eval'",
            "https://exemple.fr/?a=1;connect-src=*",
            "https://exemple.fr/#;default-src%20*",
            "https://exemple.fr/..//ailleurs.example",
            "https://EXEMPLE.fr/Chemin",
        ] {
            let source = Host::parse(address).unwrap().source();
            assert_eq!(source, "https://exemple.fr", "{address}");
        }
        // Un nom en lettres accentuées devient sa forme ASCII, jamais un autre nom.
        let source = Host::parse("https://éxemple.fr").unwrap().source();
        assert!(source.starts_with("https://xn--") && source.is_ascii());
    }

    /// Rien de ce que rend [`Host::source`] ne peut ouvrir une autre directive.
    #[test]
    fn une_source_ne_porte_ni_blanc_ni_separateur() {
        for address in ["https://a.exemple.fr/x;y'\"", "wss://b.exemple.fr/?q=;"] {
            let source = Host::parse(address).unwrap().source();
            assert!(
                source.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '.' | '-')),
                "{source}"
            );
        }
    }
}
