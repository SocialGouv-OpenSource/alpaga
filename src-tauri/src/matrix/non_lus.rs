//! Prototype « Résumer les non-lus » (`ia.rs`) : la lecture des vrais non-lus
//! d'un salon, de sa dernière position lue (`m.fully_read`) à son dernier
//! message, fils compris.
//!
//! Ce lecteur est branché derrière la garde de `ia.rs`, qui refuse toute
//! session Tchap tant que `ia::MESSAGES_REELS` est faux : dans l'app, il
//! n'est jamais appelé. Il est écrit et essayé contre un faux serveur Matrix
//! (`non_lus_tests.rs`), pour que le jour où les avis seront rendus, il n'y
//! ait plus qu'une constante à changer, sous revue.
//!
//! La timeline du SDK fait le gros du travail : un message modifié y a son
//! dernier texte, un message supprimé y est marqué, les réactions y sont
//! comptées. Elle est ouverte ici avec les réponses des fils, que la vue du
//! canal cache, et refermée aussitôt lue.

use std::collections::HashMap;

use anyhow::{Context, Result};
use matrix_sdk::{RoomMemberships, ruma::RoomId};
use matrix_sdk_ui::timeline::{
    RoomExt, TimelineFocus, TimelineItemContent, TimelineReadReceiptTracking, VirtualTimelineItem,
};

use super::{Known, MatrixService, local_access_rule, map_event};
use crate::ia::{
    Salon,
    envoi::{Message, Source, date_locale},
};

/// Messages demandés au serveur à chaque pas vers le passé.
const PAGE: u16 = 50;
/// Pas vers le passé, au plus, pour retrouver la dernière position lue.
const PAGES: usize = 40;

impl MatrixService {
    /// Ce que la garde regarde d'un salon, avant d'en lire quoi que ce soit.
    pub(crate) async fn salon_ia(&self, room_id: &str) -> Result<Salon> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(room_id)?).context("salon introuvable")?;
        // Comme dans la liste des canaux : la règle d'accès de Tchap, lue dans
        // la base, sinon celle que le serveur a donnée ; inconnue autrement.
        let connue = self.access_rules.lock().unwrap().get(room_id).copied();
        let externes = local_access_rule(&room).await.or(connue).flatten();
        Ok(Salon {
            direct: !room.direct_targets().is_empty(),
            externes,
            chiffre: room.encryption_state().is_encrypted(),
        })
    }

    /// Les messages non lus d'un salon, du plus ancien au plus récent, pour le
    /// résumé : ceux qui suivent la dernière position lue. `plafond` : au-delà,
    /// on cesse de remonter. `decalage` : minutes d'écart de l'heure de
    /// l'appareil sur UTC.
    pub(crate) async fn non_lus_ia(&self, room_id: &str, plafond: usize, decalage: i32) -> Result<Source> {
        let client = self.client().await?;
        let room = client.get_room(&RoomId::parse(room_id)?).context("salon introuvable")?;
        let timeline = room
            .timeline_builder()
            .with_focus(TimelineFocus::Live { hide_threaded_events: false })
            .track_read_marker_and_receipts(TimelineReadReceiptTracking::MessageLikeEvents)
            .build()
            .await
            .context("lecture du salon")?;
        let own = room.own_user_id().to_owned();

        // On remonte jusqu'à l'événement de la dernière position lue.
        let mut incomplet = false;
        let mut page = 0;
        let (items, depuis) = loop {
            let items = timeline.items().await;
            // Sans position connue, rien ne dit ce qui est « non lu ».
            let Some(lu) = timeline.fully_read_event_id() else {
                return Ok(Source { incomplet: true, ..Source::default() });
            };
            let rang = items
                .iter()
                .position(|item| item.as_event().and_then(|event| event.event_id()).is_some_and(|id| id == lu));
            if let Some(rang) = rang {
                break (items, rang + 1);
            }
            let au_debut =
                items.iter().any(|item| matches!(item.as_virtual(), Some(VirtualTimelineItem::TimelineStart)));
            let charges = items.iter().filter(|item| item.as_event().is_some()).count();
            // Position plus ancienne que ce qu'on accepte de lire, ou
            // introuvable : tout ce qui est chargé la suit, sans certitude
            // d'avoir tout.
            if au_debut || charges > plafond || page == PAGES {
                incomplet = true;
                break (items, 0);
            }
            if let Err(e) = timeline.paginate_backwards(PAGE).await {
                tracing::warn!("non-lus : historique non chargé : {e}");
                incomplet = true;
                break (items, 0);
            }
            page += 1;
        };

        let mut source = Source { incomplet, ..Source::default() };
        {
            let names = self.names.lock().unwrap();
            let avatars = self.avatars.lock().unwrap();
            let known = Known { names: &names, avatars: &avatars };
            let counts = HashMap::new();
            for item in items.iter().skip(depuis) {
                let Some(event) = item.as_event() else { continue };
                let Some(message) = map_event(&item.unique_id().0, event, &own, &known, &counts) else { continue };
                // Pas encore parti : le lecteur vient de l'écrire.
                if message.send_state.is_some() {
                    continue;
                }
                let texte = match message.kind {
                    // Arrivées et départs : rien à résumer.
                    "membership" | "other" => continue,
                    "redacted" => {
                        source.supprimes += 1;
                        continue;
                    }
                    "utd" => {
                        source.illisibles += 1;
                        continue;
                    }
                    "poll" => format!("Sondage\u{a0}: {}", message.body),
                    // Sans légende, le corps est le nom du fichier : il reste ici.
                    _ if message.attachment.as_ref().is_some_and(|piece| piece.name == message.body) => String::new(),
                    _ => message.body,
                };
                let fil = match event.content() {
                    TimelineItemContent::MsgLike(contenu) => {
                        contenu.thread_root.as_ref().map(|racine| racine.to_string())
                    }
                    _ => None,
                };
                source.messages.push(Message {
                    id: message.event_id,
                    auteur: message.sender,
                    nom: message.sender_name,
                    lecteur: message.own,
                    le: date_locale(message.ts, decalage),
                    texte,
                    piece: message.attachment.is_some(),
                    modifie: message.edited,
                    reactions: message.reactions.into_iter().map(|reaction| (reaction.key, reaction.count)).collect(),
                    fil,
                });
            }
        }
        // Rien que des messages du lecteur : il n'a rien à rattraper.
        if source.messages.iter().all(|message| message.lecteur) {
            source.messages.clear();
        }
        // Les membres connus, pour reconnaître leurs noms dans le texte.
        if let Ok(membres) = room.members_no_sync(RoomMemberships::JOIN).await {
            source.personnes = membres
                .iter()
                .filter(|membre| membre.user_id() != own)
                .map(|membre| (membre.user_id().to_string(), membre.name().to_owned()))
                .collect();
            source.personnes.sort();
        }
        Ok(source)
    }
}
