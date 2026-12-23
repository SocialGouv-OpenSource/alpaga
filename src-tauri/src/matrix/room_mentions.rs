//! Ignorer @room dans un canal (#500).
//!
//! Tchap web et Element n'ont ce réglage que pour tout le compte (la règle
//! `.m.rule.is_room_mention`). Par canal, Alpaga pose deux règles `override`
//! dans les règles de notification du compte. Elles passent avant celles du
//! serveur, et valent donc aussi dans Tchap web et sur le téléphone :
//!
//! - « ce salon, et le message mentionne tout le salon » : une notification
//!   simple, sans son ni mise en avant. @room n'y vaut plus une mention : le
//!   message compte comme un message ordinaire du canal. La règle garde
//!   l'action `notify` : sans elle, le SDK (donc Alpaga et Element X) lirait
//!   une sourdine.
//! - « ce salon, et le message mentionne l'utilisateur » : la copie de
//!   `.m.rule.is_user_mention`. Sans elle, un message qui mentionne à la fois
//!   le salon et l'utilisateur perdrait sa mise en avant, la première règle
//!   passant avant celle du serveur. Posée en dernier, elle est la première.
//!
//! Le SDK supprime toutes les règles sur mesure d'un salon à chaque changement
//! de niveau : le moteur les repose ensuite, sauf en sourdine (`matrix.rs`,
//! `set_notify_mode`). Décocher la case les désactive, sans requête de
//! suppression que le SDK ne suivrait pas ; le changement de niveau suivant
//! les efface.
//!
//! Limites, vues à l'essai de faisabilité (`room_mention_tests.rs`) :
//!
//! - un mot-clé dans un message qui mentionne le salon n'est plus mis en avant
//!   par le serveur (les mots-clés passent après toute règle `override`) ;
//!   Alpaga garde sa bannière (`notifications.rs`, `chosen_by_user`) ;
//! - un changement de niveau fait depuis Element X efface les deux règles :
//!   la case revient décochée ; de même si Tchap refuse de les reposer après
//!   un changement de niveau fait ici, ce que l'interface dit alors à l'agent
//!   (#1194) ;
//! - seul `m.mentions` est lu : un « @room » écrit par un vieux client, sans
//!   ce champ, n'est pas ignoré.

use anyhow::{Context, Result};
use matrix_sdk::{
    notification_settings::NotificationSettings,
    ruma::{
        RoomId, UserId,
        api::client::push::RuleKind,
        push::{Action, PushCondition, Ruleset},
    },
};
use serde_json::json;

/// Règle « @room ne vaut plus une mention dans ce salon », suivie de
/// l'identifiant du salon.
const QUIET: &str = "fr.gouv.social.alpaga.room_mention.";
/// Règle « une mention de l'utilisateur reste une mention dans ce salon ».
const MENTION: &str = "fr.gouv.social.alpaga.user_mention.";

/// La règle qui a pris ce message est-elle celle d'un @room ignoré ?
pub(crate) fn is_quiet_rule(rule_id: &str) -> bool {
    rule_id.starts_with(QUIET)
}

/// @room est-il ignoré dans ce salon, d'après les règles du compte ?
pub(super) fn is_ignored(rules: &Ruleset, room_id: &RoomId) -> bool {
    let id = format!("{QUIET}{room_id}");
    rules.override_.iter().any(|rule| rule.enabled && rule.rule_id == id)
}

/// Pose les deux règles, ou les repose : même identifiant, même contenu.
pub(super) async fn ignore(settings: &NotificationSettings, own: &UserId, room_id: &RoomId) -> Result<()> {
    let room = json!({ "kind": "event_match", "key": "room_id", "pattern": room_id });
    let rules = [
        (
            format!("{QUIET}{room_id}"),
            json!([room, { "kind": "event_property_is", "key": "content.m\\.mentions.room", "value": true }]),
            json!(["notify"]),
        ),
        // La dernière posée a la priorité la plus haute.
        (
            format!("{MENTION}{room_id}"),
            json!([room, { "kind": "event_property_contains", "key": "content.m\\.mentions.user_ids", "value": own }]),
            json!(["notify", { "set_tweak": "sound", "value": "default" }, { "set_tweak": "highlight" }]),
        ),
    ];
    for (id, conditions, actions) in rules {
        let conditions: Vec<PushCondition> = serde_json::from_value(conditions).context("règle mal formée")?;
        let actions: Vec<Action> = serde_json::from_value(actions).context("règle mal formée")?;
        // Désactivée par une case décochée : le serveur la garderait
        // désactivée, même reposée.
        if matches!(settings.is_push_rule_enabled(RuleKind::Override, &id).await, Ok(false)) {
            settings.set_push_rule_enabled(RuleKind::Override, &id, true).await?;
        }
        settings.create_custom_conditional_push_rule(id, RuleKind::Override, actions, conditions).await?;
    }
    Ok(())
}

/// Désactive les deux règles : @room vaut de nouveau une mention.
pub(super) async fn notice(settings: &NotificationSettings, room_id: &RoomId) -> Result<()> {
    for id in [format!("{QUIET}{room_id}"), format!("{MENTION}{room_id}")] {
        if matches!(settings.is_push_rule_enabled(RuleKind::Override, &id).await, Ok(true)) {
            settings.set_push_rule_enabled(RuleKind::Override, &id, false).await?;
        }
    }
    Ok(())
}
