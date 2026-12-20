//! Le retour du navigateur à la fin de la connexion (#56).
//!
//! La connexion ouvre la page du serveur dans le navigateur. Elle lui donne pour
//! retour `fr.gouv.social.alpaga://sso?state=<code>`, où le code est tiré au
//! hasard pour cette connexion (128 bits, `storage::random_hex`). Le système
//! rouvre ensuite l'app par ce lien, que le serveur complète de son jeton de
//! connexion. N'importe quelle page peut ouvrir un lien de ce schéma : seul le
//! code distingue le vrai retour d'un lien forgé. Le contrôle est ici, sans
//! état, pour être essayé. `MatrixService::open_url` l'applique.

use url::Url;

use super::URL_SCHEME;

/// Le lien qui ouvre un salon, porté par une bannière sous Windows (#683,
/// `toast.rs`) : `fr.gouv.social.alpaga://salon?id=%21abc%3Aserveur`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn room_link(room_id: &str) -> String {
    let mut url = Url::parse(&format!("{URL_SCHEME}://salon")).expect("adresse d'Alpaga valide");
    url.query_pairs_mut().append_pair("id", room_id);
    url.to_string()
}

/// Le lien qui ramène seulement Alpaga au premier plan : la bannière d'essai
/// sous Windows (#683). Le greffon deep-link montre la fenêtre à chaque lien.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn app_link() -> String {
    format!("{URL_SCHEME}://ouvrir")
}

/// Un lien de [`app_link`] : rien d'autre à faire que montrer la fenêtre.
pub(crate) fn is_app_link(url: &Url) -> bool {
    url.scheme() == URL_SCHEME && url.host_str() == Some("ouvrir")
}

/// Le salon d'un lien de [`room_link`], s'il en est un. N'importe quelle page
/// peut ouvrir ce lien : il ne fait qu'ouvrir un salon déjà connu.
pub(crate) fn room_of_link(url: &Url) -> Option<String> {
    if url.scheme() != URL_SCHEME || url.host_str() != Some("salon") {
        return None;
    }
    url.query_pairs().find(|(key, _)| key == "id").map(|(_, value)| value.into_owned())
}

/// Ce que vaut un lien ouvert par le système.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Link {
    /// Un autre schéma que celui de l'app : rien à faire.
    OtherScheme,
    /// Le schéma de l'app, mais pas l'hôte `sso`.
    OtherHost,
    /// Aucune connexion en attente, ou un code absent ou faux.
    NoMatch,
    /// Le retour de la connexion en attente.
    Callback,
}

/// `pending` : le code de la connexion en attente, s'il y en a une.
pub(super) fn check(url: &Url, pending: Option<&str>) -> Link {
    if url.scheme() != URL_SCHEME {
        return Link::OtherScheme;
    }
    if url.host_str() != Some("sso") {
        return Link::OtherHost;
    }
    let state = url.query_pairs().find(|(k, _)| k == "state").map(|(_, v)| v.into_owned());
    match pending {
        Some(code) if state.as_deref() == Some(code) => Link::Callback,
        _ => Link::NoMatch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le lien d'un salon (#683) se relit ; le retour de connexion n'en est pas un.
    #[test]
    fn le_lien_d_un_salon_se_relit() {
        let link = room_link("!abc:agent.tchap.gouv.fr");
        assert_eq!(link, "fr.gouv.social.alpaga://salon?id=%21abc%3Aagent.tchap.gouv.fr");
        assert_eq!(room_of_link(&Url::parse(&link).unwrap()).as_deref(), Some("!abc:agent.tchap.gouv.fr"));
        assert_eq!(room_of_link(&Url::parse("fr.gouv.social.alpaga://sso?state=x").unwrap()), None);
        assert_eq!(room_of_link(&Url::parse("https://salon?id=!abc:x").unwrap()), None);
        assert_eq!(check(&Url::parse(&link).unwrap(), None), Link::OtherHost);
        // La bannière d'essai ramène seulement Alpaga.
        assert!(is_app_link(&Url::parse(&app_link()).unwrap()));
        assert!(!is_app_link(&Url::parse(&link).unwrap()));
    }

    /// Un code comme ceux de `storage::random_hex(16)`.
    const CODE: &str = "0123456789abcdef0123456789abcdef";

    fn verdict(link: &str, pending: Option<&str>) -> Link {
        check(&Url::parse(link).unwrap(), pending)
    }

    #[test]
    fn bon_code() {
        let link = format!("fr.gouv.social.alpaga://sso?state={CODE}");
        assert_eq!(verdict(&link, Some(CODE)), Link::Callback);
    }

    #[test]
    fn bon_code_avec_le_jeton_du_serveur() {
        // Le serveur ajoute son jeton de connexion au lien de retour.
        let link = format!("fr.gouv.social.alpaga://sso?state={CODE}&loginToken=jeton-fictif");
        assert_eq!(verdict(&link, Some(CODE)), Link::Callback);
    }

    #[test]
    fn mauvais_schema() {
        for link in [format!("https://sso?state={CODE}"), format!("fr.gouv.social.autre://sso?state={CODE}")] {
            assert_eq!(verdict(&link, Some(CODE)), Link::OtherScheme, "{link}");
        }
    }

    #[test]
    fn mauvais_hote() {
        for link in
            [format!("fr.gouv.social.alpaga://login?state={CODE}"), format!("fr.gouv.social.alpaga:sso?state={CODE}")]
        {
            assert_eq!(verdict(&link, Some(CODE)), Link::OtherHost, "{link}");
        }
    }

    #[test]
    fn code_absent() {
        for link in ["fr.gouv.social.alpaga://sso", "fr.gouv.social.alpaga://sso?loginToken=jeton-fictif"] {
            assert_eq!(verdict(link, Some(CODE)), Link::NoMatch, "{link}");
        }
    }

    #[test]
    fn code_faux() {
        let faux = [
            "ffffffffffffffffffffffffffffffff".to_string(),
            CODE[..16].to_string(),
            format!("{CODE}0"),
            CODE.to_uppercase(),
            String::new(),
        ];
        for code in faux {
            let link = format!("fr.gouv.social.alpaga://sso?state={code}");
            assert_eq!(verdict(&link, Some(CODE)), Link::NoMatch, "{link}");
        }
    }

    #[test]
    fn aucune_connexion_en_attente() {
        let link = format!("fr.gouv.social.alpaga://sso?state={CODE}");
        assert_eq!(verdict(&link, None), Link::NoMatch);
    }
}
