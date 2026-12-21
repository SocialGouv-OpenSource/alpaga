//! Personnes ignorées (#783), comme « Ignorer » dans Tchap et Element.
//!
//! La liste est une donnée du compte (`m.ignored_user_list`) : elle vaut sur
//! tous les appareils et dans Tchap. Le serveur ne transmet plus les messages
//! ni les invitations d'une personne ignorée, et le SDK retire ses messages des
//! conversations déjà chargées.

use anyhow::{Context, Result};
use matrix_sdk::{
    Client,
    ruma::{
        OwnedUserId, UserId,
        events::ignored_user_list::{IgnoredUser, IgnoredUserListEventContent},
    },
};

use super::MatrixService;

/// La liste du compte, telle que la dernière synchronisation l'a laissée.
async fn stored_list(client: &Client) -> Result<IgnoredUserListEventContent> {
    Ok(client
        .account()
        .account_data::<IgnoredUserListEventContent>()
        .await
        .context("lecture des personnes ignorées")?
        .and_then(|raw| raw.deserialize().ok())
        .unwrap_or_else(|| IgnoredUserListEventContent::new(Default::default())))
}

impl MatrixService {
    /// La liste du compte, avec les changements faits ici que la
    /// synchronisation n'a pas encore rapportés. Sans cela, deux changements
    /// rapprochés s'écraseraient : chacun repartirait de l'ancienne liste.
    async fn ignored_list(&self, client: &Client) -> Result<IgnoredUserListEventContent> {
        let mut list = stored_list(client).await?;
        let mut pending = self.ignored_pending.lock().unwrap();
        // Rapporté par la synchronisation : plus rien à retenir.
        pending.retain(|user, ignored| list.ignored_users.contains_key(user) != *ignored);
        for (user, ignored) in pending.iter() {
            if *ignored {
                list.ignored_users.insert(user.clone(), IgnoredUser::new());
            } else {
                list.ignored_users.remove(user);
            }
        }
        Ok(list)
    }

    /// Les identifiants des personnes ignorées par le compte, triés.
    pub async fn ignored_users(&self) -> Result<Vec<String>> {
        let client = self.client().await?;
        Ok(self.ignored_list(&client).await?.ignored_users.keys().map(ToString::to_string).collect())
    }

    /// Ignore une personne, ou cesse de l'ignorer, puis rend la liste.
    pub async fn set_user_ignored(&self, user_id: String, ignored: bool) -> Result<Vec<String>> {
        let client = self.client().await?;
        let user: OwnedUserId = UserId::parse(&user_id).context("identifiant de personne invalide")?;
        if client.user_id() == Some(&*user) {
            anyhow::bail!("Vous ne pouvez pas vous ignorer vous-même.");
        }
        let mut list = self.ignored_list(&client).await?;
        let changed = if ignored {
            list.ignored_users.insert(user.clone(), IgnoredUser::new()).is_none()
        } else {
            list.ignored_users.remove(&user).is_some()
        };
        if changed {
            let users = list.ignored_users.keys().map(ToString::to_string).collect();
            client.account().set_account_data(list).await.context(if ignored {
                "Tchap a refusé d'ignorer cette personne"
            } else {
                "Tchap a refusé de ne plus ignorer cette personne"
            })?;
            self.ignored_pending.lock().unwrap().insert(user, ignored);
            return Ok(users);
        }
        Ok(list.ignored_users.keys().map(ToString::to_string).collect())
    }
}

#[cfg(test)]
mod tests {
    use matrix_sdk::test_utils::{
        mocks::MatrixMockServer,
        wiremock::{
            Mock, ResponseTemplate,
            matchers::{method, path_regex},
        },
    };
    use serde_json::{Value, json};

    use super::super::{
        rooms_tests::{open_session, sync},
        session_tests::user_id,
    };

    const KNOWN: &str = "@deja:localhost";
    const OTHER: &str = "@autre:localhost";

    /// Les listes envoyées au faux serveur, dans l'ordre : les identifiants ignorés.
    async fn lists_sent(server: &MatrixMockServer) -> Vec<Vec<String>> {
        server
            .server()
            .received_requests()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|request| request.method.as_str() == "PUT" && request.url.path().ends_with("/m.ignored_user_list"))
            .map(|request| {
                let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
                let mut users: Vec<String> =
                    body["ignored_users"].as_object().map(|users| users.keys().cloned().collect()).unwrap_or_default();
                users.sort();
                users
            })
            .collect()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn une_personne_s_ignore_dans_le_compte_puis_ne_l_est_plus() {
        let server = MatrixMockServer::new().await;
        Mock::given(method("PUT"))
            .and(path_regex(r"^/_matrix/client/v3/user/[^/]+/account_data/m\.ignored_user_list$"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
            .mount(server.server())
            .await;
        let bench = open_session(&server).await;
        let list = json!({ "type": "m.ignored_user_list", "content": { "ignored_users": { KNOWN: {} } } });
        sync(&bench, &server, json!({ "next_batch": "s1", "account_data": { "events": [list] } })).await;

        // La liste de Tchap web.
        assert_eq!(bench.service.ignored_users().await.unwrap(), [KNOWN]);

        // Ignorée : la liste entière part au compte, et celle rendue la porte déjà.
        let ignored = bench.service.set_user_ignored(OTHER.into(), true).await.unwrap();
        assert_eq!(ignored, [OTHER, KNOWN]);
        assert_eq!(lists_sent(&server).await, [vec![OTHER.to_owned(), KNOWN.to_owned()]]);

        // Plus ignorée : elle sort de la liste du compte. La première, que la
        // synchronisation n'a pas encore rapportée, y reste.
        let left = bench.service.set_user_ignored(KNOWN.into(), false).await.unwrap();
        assert_eq!(left, [OTHER]);
        assert_eq!(lists_sent(&server).await.last(), Some(&vec![OTHER.to_owned()]));
        assert_eq!(bench.service.ignored_users().await.unwrap(), [OTHER]);

        // Déjà ignorée : aucune requête de plus.
        bench.service.set_user_ignored(OTHER.into(), true).await.unwrap();
        assert_eq!(lists_sent(&server).await.len(), 2);

        // Tchap web cesse de l'ignorer : la synchronisation l'emporte sur ce qui était retenu ici.
        let list = json!({ "type": "m.ignored_user_list", "content": { "ignored_users": { OTHER: {} } } });
        sync(&bench, &server, json!({ "next_batch": "s2", "account_data": { "events": [list] } })).await;
        assert_eq!(bench.service.ignored_users().await.unwrap(), [OTHER]);
        let list = json!({ "type": "m.ignored_user_list", "content": { "ignored_users": {} } });
        sync(&bench, &server, json!({ "next_batch": "s3", "account_data": { "events": [list] } })).await;
        assert_eq!(bench.service.ignored_users().await.unwrap(), Vec::<String>::new());

        // Ni soi-même, ni un identifiant mal formé : rien ne part.
        assert!(bench.service.set_user_ignored(user_id(), true).await.is_err());
        assert!(bench.service.set_user_ignored("pas un identifiant".into(), true).await.is_err());
        assert_eq!(lists_sent(&server).await.len(), 2);
    }
}
