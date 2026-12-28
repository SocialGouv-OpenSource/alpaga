//! Personnes ignorées (#783), comme « Ignorer » dans Tchap et Element.
//!
//! La liste est une donnée du compte (`m.ignored_user_list`) : elle vaut sur
//! tous les appareils et dans Tchap. Le serveur ne transmet plus les messages
//! ni les invitations d'une personne ignorée, et le SDK retire ses messages des
//! conversations déjà chargées.
//!
//! La liste entière part au compte à chaque changement. Trois précautions :
//! - **Elle se lit sur le serveur**, pas dans la base locale. Le SDK n'y range
//!   pas une liste qu'il ne sait pas lire en entier (un identifiant mal formé
//!   écrit par un autre client suffit) : la base dirait alors « personne », et
//!   le changement suivant écraserait la liste du compte.
//! - **Rien ne se perd.** Le contenu est lu et renvoyé tel quel, en JSON : une
//!   entrée ou un champ que ce client ne connaît pas y reste. Un contenu qui
//!   n'a pas la forme d'une liste est une erreur, jamais une liste vide.
//! - **Un changement à la fois** (`ignored_changes`) : lire, modifier,
//!   envoyer. Deux changements qui se chevauchent repartiraient de la même
//!   liste, et le second effacerait le premier.
//!
//! Pour l'affichage, la dernière liste lue ou envoyée est gardée en mémoire
//! `CACHE_FOR` : ouvrir plusieurs fiches de suite ne redemande rien au serveur.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use matrix_sdk::{
    Client,
    ruma::{
        UserId,
        events::{AnyGlobalAccountDataEventContent, GlobalAccountDataEventType},
        serde::Raw,
    },
};
use serde_json::{Map, Value, json};

use super::MatrixService;

/// Champ de la liste, dans le contenu du compte.
const USERS: &str = "ignored_users";
/// Durée de vie de la liste gardée en mémoire pour l'affichage.
const CACHE_FOR: Duration = Duration::from_secs(30);

/// Le contenu du compte, lu sur le serveur : un objet JSON, vide si le compte
/// n'a pas encore de liste.
async fn server_content(client: &Client) -> Result<Map<String, Value>> {
    let raw = client
        .account()
        .fetch_account_data(GlobalAccountDataEventType::IgnoredUserList)
        .await
        .context("lecture des personnes ignorées")?;
    let Some(raw) = raw else { return Ok(Map::new()) };
    readable(serde_json::from_str(raw.json().get()).context("liste des personnes ignorées illisible")?)
}

/// Le contenu, s'il a la forme attendue : un objet, dont `ignored_users`, s'il
/// existe, est un objet.
fn readable(content: Value) -> Result<Map<String, Value>> {
    let Value::Object(content) = content else { bail!("liste des personnes ignorées illisible") };
    if !matches!(content.get(USERS), None | Some(Value::Object(_))) {
        bail!("liste des personnes ignorées illisible");
    }
    Ok(content)
}

/// Les identifiants de la liste, triés.
fn users(content: &Map<String, Value>) -> Vec<String> {
    let mut users: Vec<String> =
        content.get(USERS).and_then(Value::as_object).map(|users| users.keys().cloned().collect()).unwrap_or_default();
    users.sort();
    users
}

/// Met ou retire une personne ; vrai si la liste change.
fn set(content: &mut Map<String, Value>, user: &str, ignored: bool) -> bool {
    let Some(users) = content.entry(USERS).or_insert_with(|| json!({})).as_object_mut() else { return false };
    if ignored { users.insert(user.to_owned(), json!({})).is_none() } else { users.remove(user).is_some() }
}

impl MatrixService {
    /// Garde la liste pour l'affichage, et la rend.
    fn remember_ignored(&self, list: Vec<String>) -> Vec<String> {
        *self.ignored_cache.lock().unwrap() = Some((list.clone(), Instant::now()));
        list
    }

    /// Les identifiants des personnes ignorées par le compte, triés.
    pub async fn ignored_users(&self) -> Result<Vec<String>> {
        if let Some((list, since)) = self.ignored_cache.lock().unwrap().as_ref()
            && since.elapsed() < CACHE_FOR
        {
            return Ok(list.clone());
        }
        let client = self.client().await?;
        Ok(self.remember_ignored(users(&server_content(&client).await?)))
    }

    /// La liste que la synchronisation a rangée dans la base locale (#1582) : sans
    /// requête au serveur, pour ne pas proposer une personne ignorée. Jamais pour
    /// un changement : elle peut manquer d'une entrée que le SDK ne sait pas lire.
    pub async fn known_ignored(&self) -> Result<Vec<String>> {
        let client = self.client().await?;
        let stored = client
            .state_store()
            .get_account_data_event(GlobalAccountDataEventType::IgnoredUserList)
            .await
            .context("lecture des personnes ignorées")?;
        let content = stored.and_then(|raw| raw.get_field::<Map<String, Value>>("content").ok().flatten());
        Ok(content.map(|content| users(&content)).unwrap_or_default())
    }

    /// Ignore une personne, ou cesse de l'ignorer, puis rend la liste.
    pub async fn set_user_ignored(&self, user_id: String, ignored: bool) -> Result<Vec<String>> {
        let client = self.client().await?;
        // Ignorer : un identifiant bien formé, et pas le sien. Cesser d'ignorer :
        // toute entrée de la liste, même mal formée par un autre client.
        if ignored {
            let user = UserId::parse(&user_id).context("identifiant de personne invalide")?;
            if client.user_id() == Some(&*user) {
                bail!("Vous ne pouvez pas vous ignorer vous-même.");
            }
        }
        let _one_at_a_time = self.ignored_changes.lock().await;
        let mut content = server_content(&client).await?;
        if set(&mut content, &user_id, ignored) {
            let list = users(&content);
            let raw =
                serde_json::value::to_raw_value(&Value::Object(content)).context("liste des personnes ignorées")?;
            client
                .account()
                .set_account_data_raw(
                    GlobalAccountDataEventType::IgnoredUserList,
                    Raw::<AnyGlobalAccountDataEventContent>::from_json(raw),
                )
                .await
                .context(if ignored {
                    "Tchap a refusé d'ignorer cette personne"
                } else {
                    "Tchap a refusé de ne plus ignorer cette personne"
                })?;
            return Ok(self.remember_ignored(list));
        }
        Ok(self.remember_ignored(users(&content)))
    }
}

#[cfg(test)]
mod tests {
    use crate::matrix::session_tests::mock_server;
    use std::sync::{Arc, Mutex};

    use matrix_sdk::test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, Request, ResponseTemplate,
            matchers::{method, path_regex},
        },
    };
    use serde_json::{Value, json};

    use super::{
        super::{rooms_tests::open_session, session_tests::user_id},
        readable, set, users,
    };

    const KNOWN: &str = "@deja:localhost";
    const OTHER: &str = "@autre:localhost";
    const LIST: &str = r"^/_matrix/client/v3/user/[^/]+/account_data/m\.ignored_user_list$";

    /// Le compte, sur le faux serveur : il rend sa liste, et prend celle qu'on lui
    /// envoie. `None` : pas encore de liste (`M_NOT_FOUND`).
    async fn account(server: &MatrixMockServer, content: Option<Value>) -> Arc<Mutex<Option<Value>>> {
        let stored = Arc::new(Mutex::new(content));
        let read = stored.clone();
        Mock::given(method("GET"))
            .and(path_regex(LIST))
            .respond_with(move |_: &Request| match read.lock().unwrap().clone() {
                Some(content) => ResponseTemplate::new(200).set_body_json(content),
                None => ResponseTemplate::new(404)
                    .set_body_json(json!({ "errcode": "M_NOT_FOUND", "error": "Account data not found" })),
            })
            .mount(server.server())
            .await;
        let written = stored.clone();
        Mock::given(method("PUT"))
            .and(path_regex(LIST))
            .respond_with(move |request: &Request| {
                *written.lock().unwrap() = serde_json::from_slice(&request.body).ok();
                ResponseTemplate::new(200).set_body_json(json!({}))
            })
            .mount(server.server())
            .await;
        stored
    }

    /// Nombre de listes envoyées au compte.
    async fn lists_sent(server: &MatrixMockServer) -> usize {
        let requests = server.server().received_requests().await.unwrap_or_default();
        requests
            .iter()
            .filter(|request| request.method.as_str() == "PUT" && request.url.path().contains("ignored"))
            .count()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn une_personne_s_ignore_dans_le_compte_puis_ne_l_est_plus() {
        let server = mock_server().await;
        let stored = account(&server, Some(json!({ "ignored_users": { KNOWN: {} } }))).await;
        let bench = open_session(&server).await;

        // La liste de Tchap web.
        assert_eq!(bench.service.ignored_users().await.unwrap(), [KNOWN]);

        // Ignorée : la liste entière part au compte, et celle rendue la porte déjà.
        let ignored = bench.service.set_user_ignored(OTHER.into(), true).await.unwrap();
        assert_eq!(ignored, [OTHER, KNOWN]);
        assert_eq!(*stored.lock().unwrap(), Some(json!({ "ignored_users": { KNOWN: {}, OTHER: {} } })));

        // Plus ignorée : elle sort de la liste du compte, l'autre y reste.
        let left = bench.service.set_user_ignored(KNOWN.into(), false).await.unwrap();
        assert_eq!(left, [OTHER]);
        assert_eq!(*stored.lock().unwrap(), Some(json!({ "ignored_users": { OTHER: {} } })));
        assert_eq!(bench.service.ignored_users().await.unwrap(), [OTHER]);

        // Déjà ignorée : aucune liste de plus ne part.
        bench.service.set_user_ignored(OTHER.into(), true).await.unwrap();
        assert_eq!(lists_sent(&server).await, 2);

        // Ni soi-même, ni un identifiant mal formé : rien ne part.
        assert!(bench.service.set_user_ignored(user_id(), true).await.is_err());
        assert!(bench.service.set_user_ignored("pas un identifiant".into(), true).await.is_err());
        assert_eq!(lists_sent(&server).await, 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_compte_sans_liste_en_recoit_une() {
        let server = mock_server().await;
        let stored = account(&server, None).await;
        let bench = open_session(&server).await;
        assert_eq!(bench.service.ignored_users().await.unwrap(), Vec::<String>::new());
        assert_eq!(bench.service.set_user_ignored(OTHER.into(), true).await.unwrap(), [OTHER]);
        assert_eq!(*stored.lock().unwrap(), Some(json!({ "ignored_users": { OTHER: {} } })));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ce_que_ce_client_ne_sait_pas_lire_reste_dans_la_liste() {
        const ODD: &str = "pas-un-identifiant";
        let server = mock_server().await;
        // Un identifiant mal formé et un champ inconnu, écrits par un autre client.
        let content = json!({ "ignored_users": { KNOWN: { "depuis": 12 }, ODD: {} }, "org.exemple.note": "à garder" });
        let stored = account(&server, Some(content)).await;
        let bench = open_session(&server).await;
        assert_eq!(bench.service.ignored_users().await.unwrap(), [KNOWN, ODD]);

        bench.service.set_user_ignored(OTHER.into(), true).await.unwrap();
        assert_eq!(
            *stored.lock().unwrap(),
            Some(
                json!({ "ignored_users": { KNOWN: { "depuis": 12 }, ODD: {}, OTHER: {} }, "org.exemple.note": "à garder" })
            )
        );

        // L'entrée mal formée se retire quand même.
        let left = bench.service.set_user_ignored(ODD.into(), false).await.unwrap();
        assert_eq!(left, [OTHER, KNOWN]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn une_liste_illisible_ou_injoignable_n_est_jamais_ecrasee() {
        // Illisible : `ignored_users` n'est pas un objet.
        let server = mock_server().await;
        let stored = account(&server, Some(json!({ "ignored_users": "illisible" }))).await;
        let bench = open_session(&server).await;
        assert!(bench.service.ignored_users().await.is_err());
        assert!(bench.service.set_user_ignored(OTHER.into(), true).await.is_err());
        assert_eq!(lists_sent(&server).await, 0, "rien ne doit partir au compte");
        assert_eq!(*stored.lock().unwrap(), Some(json!({ "ignored_users": "illisible" })));

        // Injoignable : le serveur ne rend pas la liste (ici, une réponse qui n'est pas du Matrix).
        let server = mock_server().await;
        Mock::given(method("PUT"))
            .and(path_regex(LIST))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
            .mount(server.server())
            .await;
        let bench = open_session(&server).await;
        assert!(bench.service.set_user_ignored(OTHER.into(), true).await.is_err());
        assert_eq!(lists_sent(&server).await, 0, "rien ne doit partir au compte");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn deux_changements_en_meme_temps_ne_s_ecrasent_pas() {
        const THIRD: &str = "@tiers:localhost";
        let server = mock_server().await;
        let stored = account(&server, Some(json!({ "ignored_users": { KNOWN: {} } }))).await;
        let bench = open_session(&server).await;

        let (first, second) = tokio::join!(
            bench.service.set_user_ignored(OTHER.into(), true),
            bench.service.set_user_ignored(THIRD.into(), true),
        );
        first.unwrap();
        second.unwrap();
        assert_eq!(*stored.lock().unwrap(), Some(json!({ "ignored_users": { KNOWN: {}, OTHER: {}, THIRD: {} } })));
        let mut all = vec![OTHER.to_owned(), KNOWN.to_owned(), THIRD.to_owned()];
        all.sort();
        assert_eq!(bench.service.ignored_users().await.unwrap(), all);
    }

    #[test]
    fn la_forme_de_la_liste() {
        assert!(readable(json!({})).is_ok());
        assert!(readable(json!({ "ignored_users": {} })).is_ok());
        for odd in [json!([]), json!("x"), json!({ "ignored_users": [] }), json!({ "ignored_users": null })] {
            assert!(readable(odd.clone()).is_err(), "{odd}");
        }
        let mut content = readable(json!({ "autre": 1 })).unwrap();
        assert!(set(&mut content, OTHER, true));
        assert!(!set(&mut content, OTHER, true));
        assert_eq!(users(&content), [OTHER]);
        assert!(set(&mut content, OTHER, false));
        assert!(!set(&mut content, OTHER, false));
        assert_eq!(Value::Object(content), json!({ "autre": 1, "ignored_users": {} }));
    }
}
