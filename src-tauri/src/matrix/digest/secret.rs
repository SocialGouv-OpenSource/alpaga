//! La clé du service de la synthèse (#1020, #1021) : rangée chiffrée avec
//! l'adresse pour laquelle elle a été saisie, et rendue à cette adresse
//! seulement.
//!
//! Rien hors de ce fichier ne lit la clé rangée. Le reste de la synthèse sait
//! pour quelle adresse il y en a une ([`bound`]) ; pour s'en servir, il la
//! reçoit liée à cette adresse, dans un service qui ne la montre pas
//! ([`service`]).

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};

use super::super::saved::SavedStore;
#[cfg(all(desktop, not(sans_tauri)))]
use crate::iterion::workflow::Service;

/// La clé du service, dans la base du compte.
const SECRET_KEY: &[u8] = b"alpaga.digest.key";

/// La clé du service, avec l'adresse pour laquelle elle a été saisie. Elle ne
/// s'affiche pas (ni `Debug`, ni type envoyé à la page).
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredKey {
    base_url: String,
    key: String,
}

/// La clé rangée, s'il y en a une ; illisible, c'est une erreur.
async fn read(store: &SavedStore<'_>) -> Result<Option<StoredKey>> {
    // La cause n'est pas jointe : une erreur de lecture cite la valeur lue, ici la clé.
    store.read_value(SECRET_KEY).await.map_err(|_| anyhow!("clé du service illisible"))
}

/// L'adresse pour laquelle une clé est rangée ; rien sans clé.
pub(super) async fn bound(store: &SavedStore<'_>) -> Result<Option<String>> {
    Ok(read(store).await?.map(|stored| stored.base_url))
}

/// Range `key` pour le service de `base_url`, à la place de la clé déjà là.
pub(super) async fn keep(store: &SavedStore<'_>, base_url: &str, key: &str) -> Result<()> {
    store.write_value(SECRET_KEY, &StoredKey { base_url: base_url.to_owned(), key: key.to_owned() }).await
}

/// La clé rangée est `key`, saisie pour `base_url`.
#[cfg(all(desktop, not(sans_tauri)))]
pub(super) async fn holds(store: &SavedStore<'_>, base_url: &str, key: &str) -> Result<bool> {
    Ok(read(store).await?.is_some_and(|stored| stored.base_url == base_url && stored.key == key))
}

/// Efface la clé rangée, sans la relire : illisible, elle s'efface aussi.
pub(super) async fn forget(store: &SavedStore<'_>) -> Result<()> {
    store.remove_value(SECRET_KEY).await
}

/// Le service de `base_url`, son adresse et sa clé ensemble : le seul accès à
/// la clé rangée. `base_url` est l'adresse normalisée, telle que les réglages
/// la rangent. Rien si aucune clé n'est rangée, ou si elle a été saisie pour
/// une autre adresse : aucune adresse ne reçoit la clé d'une autre.
#[cfg(all(desktop, not(sans_tauri)))]
pub(super) async fn service(store: &SavedStore<'_>, base_url: &str) -> Result<Option<Service>> {
    let stored = read(store).await?.filter(|stored| stored.base_url == base_url);
    Ok(stored.map(|stored| Service::new(stored.base_url, stored.key)))
}

/// Le refus de réglages dont un texte saisi porte une clé.
#[cfg(all(desktop, not(sans_tauri)))]
pub(super) const SETTINGS_HOLD_KEY: &str =
    "Réglages refusés\u{a0}: la consigne ou une réponse contient la clé du service.";

/// Le refus de réglages dont l'adresse du service porte une clé.
#[cfg(all(desktop, not(sans_tauri)))]
pub(super) const ADDRESS_HOLDS_KEY: &str = "Adresse du service refusée\u{a0}: elle contient la clé du service.";

/// L'adresse `url` porte la clé `key`, telle que l'adresse est rangée : quelle
/// que soit la casse, la vérification de l'adresse mettant son hôte en
/// minuscules ; et sans les « / » ni les « : » qui finissent la clé, que
/// l'adresse rangée perd en fin de chemin (`checked_url`) ou d'hôte (un port
/// vide). Une clé tapée comme sous-domaine, ou collée en fin d'adresse, y
/// arrive ainsi.
#[cfg(all(desktop, not(sans_tauri)))]
pub(super) fn address_holds_key(url: &str, key: &str) -> bool {
    let key = key.trim_end_matches(['/', ':']);
    Service::new(String::new(), key.to_lowercase()).names_key(&url.to_lowercase())
}

/// Le refus de réglages dont un texte saisi porte la clé `key` du service de
/// `base_url` ; rien sinon. L'adresse du service et le nom du modèle vont à la
/// page, le second aussi en argument à iterion ; la consigne et les réponses
/// de l'assistant vont à la page, à chaque état. Aucun ne doit la porter.
#[cfg(all(desktop, not(sans_tauri)))]
pub(super) fn key_refusal(base_url: &str, key: &str, config: &super::DigestConfig) -> Option<&'static str> {
    let service = Service::new(base_url.to_owned(), key.to_owned());
    if address_holds_key(&config.service.base_url, key) {
        return Some(ADDRESS_HOLDS_KEY);
    }
    if service.names_key(&config.service.model) {
        return Some(crate::iterion::workflow::MODEL_HOLDS_KEY);
    }
    let answers = &config.answers;
    let typed = [&config.brief, &answers.role, &answers.matters_more, &answers.ignore_more];
    let mut texts = typed.into_iter().chain(&answers.matters).chain(&answers.ignore);
    texts.any(|text| service.names_key(text)).then_some(SETTINGS_HOLD_KEY)
}

/// Refuse des réglages dont un texte saisi porte la clé rangée
/// ([`key_refusal`]), quelle que soit l'adresse pour laquelle elle a été
/// saisie : l'ancienne clé tapée comme nom de modèle en changeant d'adresse
/// partirait sinon vers la nouvelle, et à la page. Sans clé rangée, rien à
/// comparer : la fenêtre de confirmation le vérifie quand la clé arrive.
#[cfg(all(desktop, not(sans_tauri)))]
pub(super) async fn check_texts(store: &SavedStore<'_>, config: &super::DigestConfig) -> Result<()> {
    match read(store).await?.and_then(|stored| key_refusal(&stored.base_url, &stored.key, config)) {
        Some(refusal) => Err(anyhow!(refusal)),
        None => Ok(()),
    }
}

/// Essais : la clé rangée et l'adresse qu'elle sert.
#[cfg(test)]
pub(super) async fn stored(store: &SavedStore<'_>) -> Option<(String, String)> {
    read(store).await.unwrap().map(|stored| (stored.key, stored.base_url))
}
