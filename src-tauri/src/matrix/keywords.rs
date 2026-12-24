//! Mots-clés de notification du compte (#785) : les voir, en ajouter, en
//! retirer, comme dans les préférences de Mattermost et d'Element.
//!
//! Un mot-clé est une règle de contenu des règles de notification du compte
//! (`pushrules/global/content/{mot}`), celle que Tchap web et Element écrivent :
//! il vaut donc sur tous les appareils, et Alpaga le suivait déjà
//! (`alerts_tests`). La comparaison ignore la casse et se fait par mots
//! entiers ; « * » et « ? » y sont des jokers.

use anyhow::{Context, Result, bail};

use super::MatrixService;

/// Longueur maximale d'un mot-clé : une expression courte, pas une phrase.
const MAX_CHARS: usize = 60;

/// Le mot-clé tel qu'il part au serveur, ou pourquoi il est refusé. Son texte
/// sert d'identifiant à la règle : ni « / » ni « \ », que l'adresse de la règle
/// ne porte pas, ni point en tête, réservé aux règles du serveur.
fn clean_keyword(keyword: &str) -> Result<String> {
    let keyword = keyword.split_whitespace().collect::<Vec<_>>().join(" ");
    if keyword.is_empty() {
        bail!("Écrivez le mot à suivre.");
    }
    if keyword.chars().count() > MAX_CHARS {
        bail!("Un mot-clé fait {MAX_CHARS} caractères au plus.");
    }
    if keyword.starts_with('.') {
        bail!("Un mot-clé ne commence pas par un point.");
    }
    if keyword.contains(['/', '\\']) {
        bail!("Un mot-clé ne contient pas de barre oblique.");
    }
    Ok(keyword)
}

impl MatrixService {
    /// Les mots-clés suivis par le compte, par ordre alphabétique.
    pub async fn notify_keywords(&self) -> Result<Vec<String>> {
        let settings = self.active.lock().await.as_ref().context("non connecté")?.notification_settings.clone();
        let mut keywords: Vec<String> = settings.enabled_keywords().await.into_iter().collect();
        keywords.sort_by_key(|keyword| keyword.to_lowercase());
        Ok(keywords)
    }

    /// Ajoute un mot-clé aux règles du compte, puis rend la liste. Déjà suivi,
    /// rien ne change.
    pub async fn add_notify_keyword(&self, keyword: String) -> Result<Vec<String>> {
        let keyword = clean_keyword(&keyword)?;
        let settings = self.active.lock().await.as_ref().context("non connecté")?.notification_settings.clone();
        {
            let _one_at_a_time = self.rule_changes.lock().await;
            settings.add_keyword(keyword).await.context("Tchap a refusé le mot-clé")?;
        }
        self.notify_keywords().await
    }

    /// Retire un mot-clé des règles du compte, puis rend la liste.
    pub async fn remove_notify_keyword(&self, keyword: String) -> Result<Vec<String>> {
        let settings = self.active.lock().await.as_ref().context("non connecté")?.notification_settings.clone();
        {
            let _one_at_a_time = self.rule_changes.lock().await;
            settings.remove_keyword(&keyword).await.context("Tchap a refusé le retrait du mot-clé")?;
        }
        self.notify_keywords().await
    }
}

#[cfg(test)]
mod tests {
    use crate::matrix::session_tests::mock_server;
    use matrix_sdk::{
        ruma::api::client::push::RuleKind,
        test_utils::mocks::{MatrixMockServer, PushRuleIdSpec},
    };
    use serde_json::{Value, json};

    use super::{
        super::rooms_tests::{open_session, sync},
        clean_keyword,
    };

    /// Règles du compte : deux mots-clés suivis, un troisième coupé.
    fn push_rules() -> Value {
        let keyword = |word: &str, enabled: bool| json!({ "rule_id": word, "pattern": word, "enabled": enabled, "default": false, "actions": ["notify"] });
        json!({ "type": "m.push_rules", "content": { "global": {
            "override": [], "room": [], "sender": [], "underride": [],
            "content": [keyword("Séminaire", true), keyword("astreinte", true), keyword("ancien", false)],
        } } })
    }

    /// Les changements de règles de contenu reçus par le faux serveur : méthode et mot-clé.
    async fn keyword_requests(server: &MatrixMockServer) -> Vec<(String, String)> {
        const RULES: &str = "/_matrix/client/v3/pushrules/global/content/";
        server
            .server()
            .received_requests()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|request| request.method.as_str() != "GET")
            .filter_map(|request| {
                let word = request.url.path().strip_prefix(RULES)?;
                let word = url::form_urlencoded::parse(word.as_bytes()).next()?.0.into_owned();
                Some((request.method.to_string(), word))
            })
            .collect()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn les_mots_cles_du_compte_se_lisent_s_ajoutent_et_se_retirent() {
        let server = mock_server().await;
        let bench = open_session(&server).await;
        sync(&bench, &server, json!({ "next_batch": "s1", "account_data": { "events": [push_rules()] } })).await;
        server.mock_set_push_rules(RuleKind::Content, PushRuleIdSpec::Any).ok().mount().await;
        server.mock_delete_push_rules(RuleKind::Content, PushRuleIdSpec::Any).ok().mount().await;

        // Ceux de Tchap web, par ordre alphabétique, sans le mot coupé.
        assert_eq!(bench.service.notify_keywords().await.unwrap(), ["astreinte", "Séminaire"]);

        // Ajouté : la règle part au serveur, et la liste suit sans attendre la synchronisation.
        let added = bench.service.add_notify_keyword("  mise  en production ".into()).await.unwrap();
        assert_eq!(added, ["astreinte", "mise en production", "Séminaire"]);
        assert_eq!(keyword_requests(&server).await, [("PUT".to_owned(), "mise en production".to_owned())]);

        // Déjà suivi : aucune requête de plus.
        bench.service.add_notify_keyword("astreinte".into()).await.unwrap();
        assert_eq!(keyword_requests(&server).await.len(), 1);

        // Retiré : la règle est supprimée sur le serveur.
        let left = bench.service.remove_notify_keyword("Séminaire".into()).await.unwrap();
        assert_eq!(left, ["astreinte", "mise en production"]);
        assert_eq!(keyword_requests(&server).await.last(), Some(&("DELETE".to_owned(), "Séminaire".to_owned())));

        // Refusé avant tout envoi.
        assert!(bench.service.add_notify_keyword("a/b".into()).await.is_err());
        assert_eq!(keyword_requests(&server).await.len(), 2);
    }

    #[test]
    fn un_mot_cle_est_nettoye_ou_refuse() {
        assert_eq!(clean_keyword("  mise \t en   production\n").unwrap(), "mise en production");
        for refused in ["", "   ", ".m.rule.contains_user_name", "a/b", "a\\b", &"x".repeat(61)] {
            assert!(clean_keyword(refused).is_err(), "{refused:?}");
        }
        assert!(clean_keyword(&"é".repeat(60)).is_ok());
    }
}
