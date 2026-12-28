//! Personnes déjà connues (#1582) : les membres des canaux de l'équipe ouverte,
//! proposés dans les recherches de personnes avant l'annuaire.
//!
//! Tout se lit dans la base locale, sans aucune requête au serveur. La base ne
//! connaît tous les membres que des canaux déjà ouverts ou dont la liste des
//! membres a été affichée : pour les autres, elle a surtout ceux qui y ont
//! écrit récemment.
//!
//! Une personne est souvent dans presque tous les canaux de son équipe. Son
//! profil n'est donc lu qu'une fois, dans le premier canal qui donne son nom :
//! lire les membres complets de chaque canal prend plusieurs secondes dans une
//! équipe de plusieurs milliers de personnes.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result};
use matrix_sdk::{
    RoomMemberships, RoomState,
    ruma::{OwnedUserId, RoomId},
};

use super::{MatrixService, person_name};
use crate::model::Person;

impl MatrixService {
    /// Les personnes présentes dans ces canaux, chacune une seule fois, sans le
    /// compte ni les personnes ignorées. L'ordre est laissé à l'interface.
    pub async fn known_people(&self, room_ids: Vec<String>) -> Result<Vec<Person>> {
        let client = self.client().await?;
        let me = client.user_id().context("non connecté")?.to_owned();
        let ignored: HashSet<String> = self.known_ignored().await?.into_iter().collect();
        let store = client.state_store();
        // Le nom et la photo, une fois le profil trouvé.
        let mut people: HashMap<OwnedUserId, Option<(String, Option<String>)>> = HashMap::new();
        for room_id in room_ids {
            let Ok(room_id) = RoomId::parse(&room_id) else { continue };
            if client.get_room(&room_id).is_none_or(|room| room.state() != RoomState::Joined) {
                continue;
            }
            // Un canal illisible n'empêche pas de proposer les membres des autres.
            let ids = match store.get_user_ids(&room_id, RoomMemberships::JOIN).await {
                Ok(ids) => ids,
                Err(error) => {
                    tracing::warn!("personnes connues, membres d'un canal : {error}");
                    continue;
                }
            };
            let wanted: Vec<OwnedUserId> = ids
                .into_iter()
                .filter(|id| *id != me && !ignored.contains(id.as_str()) && !matches!(people.get(id), Some(Some(_))))
                .collect();
            if wanted.is_empty() {
                continue;
            }
            let profiles = match store.get_profiles(&room_id, &wanted).await {
                Ok(profiles) => profiles,
                Err(error) => {
                    tracing::warn!("personnes connues, profils d'un canal : {error}");
                    Default::default()
                }
            };
            for id in &wanted {
                // Un profil sans nom ne compte pas : un autre canal a peut-être le nom.
                let profile = profiles.get(&**id).and_then(|event| {
                    let name = event.content.displayname.clone()?;
                    Some((name, event.content.avatar_url.as_ref().map(|url| url.to_string())))
                });
                people.insert(id.clone(), profile);
            }
        }
        Ok(people
            .into_iter()
            .map(|(id, profile)| {
                let (name, avatar) = profile.map_or((None, None), |(name, avatar)| (Some(name), avatar));
                Person {
                    external: self.is_external(&id),
                    name: person_name(name.as_deref(), id.as_str()),
                    avatar,
                    user_id: Some(id.to_string()),
                    email: None,
                }
            })
            .collect())
    }
}
