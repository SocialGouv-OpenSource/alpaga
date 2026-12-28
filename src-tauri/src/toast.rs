//! Windows : la bannière d'un message, qui ouvre sa conversation au clic
//! (#683, #349).
//!
//! Le greffon de notification (notify-rust, tauri-winrt-notification) ne sait
//! prévenir d'un clic que tant que la bannière est à l'écran et qu'Alpaga la
//! suit en mémoire. Une fois passée dans le centre de notifications, un clic
//! relance seulement l'app, sans dire quel message. Cette bannière-ci porte
//! son lien : `activationType="protocol"`, avec
//! `fr.gouv.social.alpaga://salon?id=…`. Windows l'ouvre comme le lien de
//! retour de connexion : l'instance déjà ouverte le reçoit (greffons
//! deep-link et single-instance), et `MatrixService::open_url` ouvre le salon.

// Hors de Windows, seuls les essais s'en servent.
#![cfg_attr(not(windows), allow(dead_code))]

/// Le texte, sûr dans du XML.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// La bannière, en XML de toast : le titre, le texte, le son de Windows (ou
/// aucun), et le lien ouvert au clic.
pub fn toast_xml(title: &str, body: &str, link: &str, sound: bool) -> String {
    let audio =
        if sound { r#"<audio src="ms-winsoundevent:Notification.Default"/>"# } else { r#"<audio silent="true"/>"# };
    format!(
        r#"<toast activationType="protocol" launch="{}"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual>{audio}</toast>"#,
        escape(link),
        escape(title),
        escape(body),
    )
}

/// Montre la bannière, au nom de l'app installée (`app_id`, son identifiant).
#[cfg(windows)]
pub fn show(app_id: &str, title: &str, body: &str, link: &str, sound: bool) -> windows::core::Result<()> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        core::HSTRING,
    };
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(toast_xml(title, body, link, sound)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_banniere_porte_son_lien_et_son_son() {
        let xml = toast_xml(
            "Camille <Dupont>",
            "Tu viens & tu ramènes \"ça\" ?",
            &crate::matrix::room_link("!a:b", None),
            true,
        );
        assert!(
            xml.starts_with(r#"<toast activationType="protocol" launch="fr.gouv.social.alpaga://salon?id=%21a%3Ab">"#),
            "{xml}"
        );
        assert!(xml.contains("<text>Camille &lt;Dupont&gt;</text>"), "{xml}");
        assert!(xml.contains("<text>Tu viens &amp; tu ramènes &quot;ça&quot; ?</text>"), "{xml}");
        assert!(xml.contains(r#"<audio src="ms-winsoundevent:Notification.Default"/>"#), "{xml}");
        assert!(toast_xml("t", "b", "l", false).contains(r#"<audio silent="true"/>"#));
    }
}
