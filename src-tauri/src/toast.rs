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
//!
//! La bannière d'un message a aussi une zone de texte et « Répondre » (#1826).
//! Un lien ne transporte pas le texte tapé : Windows ne le donne qu'au
//! processus qui a montré la bannière, tant qu'elle est à l'écran. Quand elle
//! passe dans le centre de notifications, une bannière sans zone de texte prend
//! donc sa place : personne n'y tape une réponse qui se perdrait.

// Hors de Windows, seuls les essais s'en servent.
#![cfg_attr(not(windows), allow(dead_code))]

/// Le texte, sûr dans du XML.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// La zone de texte, et son bouton à côté d'elle. « background » : Windows donne
/// le texte à Alpaga sans ouvrir sa fenêtre.
const ANSWER: &str = concat!(
    r#"<actions><input id="reponse" type="text" placeHolderContent="Votre réponse"/>"#,
    r#"<action content="Répondre" arguments="repondre" activationType="background" hint-inputId="reponse"/></actions>"#,
);

/// La bannière, en XML de toast : le titre, le texte, le son de Windows (ou
/// aucun), le lien ouvert au clic et, avec `answerable`, de quoi répondre.
pub fn toast_xml(title: &str, body: &str, link: &str, sound: bool, answerable: bool) -> String {
    let audio =
        if sound { r#"<audio src="ms-winsoundevent:Notification.Default"/>"# } else { r#"<audio silent="true"/>"# };
    let actions = if answerable { ANSWER } else { "" };
    format!(
        r#"<toast activationType="protocol" launch="{}"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual>{actions}{audio}</toast>"#,
        escape(link),
        escape(title),
        escape(body),
    )
}

/// Montre la bannière, au nom de l'app installée (`app_id`, son identifiant).
/// `answer` reçoit le texte tapé dans la bannière ; sans lui, on n'y répond pas.
#[cfg(windows)]
pub fn show<F>(
    app_id: &str,
    title: &str,
    body: &str,
    link: &str,
    sound: bool,
    answer: Option<F>,
) -> windows::core::Result<()>
where
    F: Fn(&str) + Send + 'static,
{
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows::{
        Foundation::TypedEventHandler,
        UI::Notifications::{ToastDismissalReason, ToastNotificationManager},
        core::HSTRING,
    };
    static NUMBER: AtomicU64 = AtomicU64::new(0);

    let app_id = HSTRING::from(app_id);
    let toast = build(&toast_xml(title, body, link, sound, answer.is_some()))?;
    if let Some(answer) = answer {
        toast.Activated(&TypedEventHandler::new(move |_, args: windows::core::Ref<windows::core::IInspectable>| {
            if let Some(text) = args.as_ref().and_then(typed) {
                answer(&text);
            }
            Ok(())
        }))?;
        // Le même nom : la bannière sans zone de texte remplace celle-ci dans le
        // centre de notifications. Le processus en fait partie : une bannière
        // d'avant la relance d'Alpaga n'est pas remplacée par erreur.
        let tag = HSTRING::from(NUMBER.fetch_add(1, Ordering::Relaxed).to_string());
        let group = HSTRING::from(std::process::id().to_string());
        toast.SetTag(&tag)?;
        toast.SetGroup(&group)?;
        let (app_id, plain) = (app_id.clone(), toast_xml(title, body, link, false, false));
        toast.Dismissed(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<windows::UI::Notifications::ToastDismissedEventArgs>| {
                if args.ok()?.Reason()? == ToastDismissalReason::TimedOut {
                    let toast = build(&plain)?;
                    toast.SetTag(&tag)?;
                    toast.SetGroup(&group)?;
                    toast.SetSuppressPopup(true)?;
                    ToastNotificationManager::CreateToastNotifierWithId(&app_id)?.Show(&toast)?;
                }
                Ok(())
            },
        ))?;
    }
    ToastNotificationManager::CreateToastNotifierWithId(&app_id)?.Show(&toast)
}

#[cfg(windows)]
fn build(xml: &str) -> windows::core::Result<windows::UI::Notifications::ToastNotification> {
    let document = windows::Data::Xml::Dom::XmlDocument::new()?;
    document.LoadXml(&windows::core::HSTRING::from(xml))?;
    windows::UI::Notifications::ToastNotification::CreateToastNotification(&document)
}

/// Le texte tapé, si c'est « Répondre » qui a été choisi. Un clic ailleurs sur la
/// bannière ouvre son lien : le texte commencé ne part pas.
#[cfg(windows)]
fn typed(args: &windows::core::IInspectable) -> Option<String> {
    use windows::{
        Foundation::IPropertyValue,
        UI::Notifications::ToastActivatedEventArgs,
        core::{HSTRING, Interface},
    };
    let args = args.cast::<ToastActivatedEventArgs>().ok()?;
    if args.Arguments().ok()? != "repondre" {
        return None;
    }
    let value = args.UserInput().ok()?.Lookup(&HSTRING::from("reponse")).ok()?;
    Some(value.cast::<IPropertyValue>().ok()?.GetString().ok()?.to_string())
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
            false,
        );
        assert!(
            xml.starts_with(r#"<toast activationType="protocol" launch="fr.gouv.social.alpaga://salon?id=%21a%3Ab">"#),
            "{xml}"
        );
        assert!(xml.contains("<text>Camille &lt;Dupont&gt;</text>"), "{xml}");
        assert!(xml.contains("<text>Tu viens &amp; tu ramènes &quot;ça&quot; ?</text>"), "{xml}");
        assert!(xml.contains(r#"<audio src="ms-winsoundevent:Notification.Default"/>"#), "{xml}");
        assert!(toast_xml("t", "b", "l", false, false).contains(r#"<audio silent="true"/>"#));
    }

    /// « Répondre » (#1826) : la zone de texte et son bouton, seulement quand on peut répondre. Un
    /// clic sur le reste de la bannière garde son lien.
    #[test]
    fn la_banniere_d_un_message_a_de_quoi_repondre() {
        let xml = toast_xml("t", "b", "l", true, true);
        assert!(xml.starts_with(r#"<toast activationType="protocol" launch="l">"#), "{xml}");
        assert!(xml.contains(r#"<input id="reponse" type="text""#), "{xml}");
        assert!(xml.contains(r#"activationType="background" hint-inputId="reponse"/>"#), "{xml}");
        assert!(!toast_xml("t", "b", "l", true, false).contains("<actions>"));
    }

    /// Windows lit la bannière sans la montrer : un XML qu'il refuserait ne s'afficherait pas.
    #[cfg(windows)]
    #[test]
    fn windows_lit_la_banniere() {
        for (answerable, inputs) in [(true, 1), (false, 0)] {
            let xml = toast_xml("Camille <Dupont>", "Tu viens & \"ça\" ?", "l?a=1&b=2", true, answerable);
            let document = build(&xml).unwrap().Content().unwrap();
            let found = |tag: &str| document.GetElementsByTagName(&tag.into()).unwrap().Length().unwrap();
            assert_eq!((found("text"), found("input"), found("action")), (2, inputs, inputs), "{xml}");
        }
    }
}
