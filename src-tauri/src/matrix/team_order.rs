//! Ordre des équipes dans la colonne de gauche (#1816).
//!
//! L'ordre est celui d'Element (MSC3230) : chaque espace porte, dans les
//! données du compte, une petite chaîne de caractères, et les espaces se
//! rangent par ordre de ces chaînes. Le choix vaut donc sur tous les appareils
//! du compte, et dans Tchap web. Le SDK lit déjà ces chaînes pour ranger les
//! équipes : il reste à les écrire.
//!
//! Un espace sans chaîne vient après les autres, par identifiant. Déplacer une
//! équipe n'écrit que ce qu'il faut : le plus souvent sa seule chaîne, choisie
//! entre celles de ses voisines.

use std::{pin::pin, sync::Arc};

use anyhow::{Context, Result};
use futures_util::StreamExt;
use matrix_sdk::{
    Room,
    ruma::{SpaceChildOrder, events::space_order::SpaceOrderEventContent},
};
use matrix_sdk_ui::spaces::SpaceService;

use super::{MatrixService, SETTLE_PAUSE, SETTLE_STEPS};

/// Caractères permis dans une chaîne d'ordre : de l'espace au tilde.
const FIRST: i32 = 0x20;
const COUNT: i32 = 0x7E - FIRST + 1;
const MAX_LENGTH: usize = 50;

impl MatrixService {
    /// Les équipes changent, ou changent de place, ici ou ailleurs : la liste
    /// se recalcule une fois que le SDK les a rangées.
    pub(super) async fn teams_changed(self: Arc<Self>, spaces: Arc<SpaceService>) {
        let (_, changes) = spaces.subscribe_to_space_filters().await;
        let mut changes = pin!(changes);
        while changes.next().await.is_some() {
            self.rooms_refresh.notify_one();
        }
    }

    /// Range les équipes dans cet ordre. Une équipe inconnue de l'interface
    /// (rejointe entre-temps) garde sa place, après les autres.
    pub async fn set_team_order(&self, team_ids: Vec<String>) -> Result<()> {
        let _turn = self.section_writes.lock().await;
        let (client, spaces) = {
            let active = self.active.lock().await;
            let active = active.as_ref().context("non connecté")?;
            (active.client.clone(), active.spaces.clone())
        };
        let mut teams: Vec<Room> = spaces
            .space_filters()
            .await
            .iter()
            .filter(|filter| filter.level == 0)
            .filter_map(|filter| client.get_room(&filter.space_room.room_id))
            .collect();
        // Le tri est stable : celles que l'interface ne cite pas gardent leur ordre.
        teams.sort_by_key(|team| {
            team_ids.iter().position(|id| id.as_str() == team.room_id().as_str()).unwrap_or(usize::MAX)
        });
        let mut wanted = Vec::with_capacity(teams.len());
        for team in &teams {
            wanted.push((team.room_id().to_string(), order_of(team).await));
        }
        let changes = changes(&wanted);
        for (at, order) in &changes {
            let content = SpaceOrderEventContent::new(SpaceChildOrder::parse(order)?);
            teams[*at].set_account_data(content).await.context("Tchap a refusé le changement")?;
        }
        // L'interface garde l'ordre demandé jusqu'à ce que la synchronisation le rapporte.
        for _ in 0..SETTLE_STEPS {
            let mut synced = true;
            for (at, order) in &changes {
                synced &= order_of(&teams[*at]).await.as_deref() == Some(order);
            }
            if synced {
                break;
            }
            tokio::time::sleep(SETTLE_PAUSE).await;
        }
        Ok(())
    }
}

/// La chaîne d'ordre de cette équipe. Une chaîne invalide ne compte pas, comme
/// pour le SDK.
async fn order_of(team: &Room) -> Option<String> {
    let raw = team.account_data_static::<SpaceOrderEventContent>().await.ok().flatten()?;
    Some(raw.deserialize().ok()?.content.order.to_string())
}

/// Ce qu'il faut écrire pour que ces équipes (identifiant, chaîne actuelle) se
/// rangent dans cet ordre : leur place, et leur nouvelle chaîne.
fn changes(wanted: &[(String, Option<String>)]) -> Vec<(usize, String)> {
    // Les dernières peuvent rester sans chaîne, si leurs identifiants se suivent.
    let mut end = wanted.len();
    while end > 0 && wanted[end - 1].1.is_none() && wanted.get(end).is_none_or(|next| wanted[end - 1].0 < next.0) {
        end -= 1;
    }
    let orders: Vec<Option<&str>> = wanted[..end].iter().map(|(_, order)| order.as_deref()).collect();
    around(&orders, &longest_rise(&orders))
        // Plus de place entre deux voisines : toutes reçoivent une nouvelle chaîne.
        .or_else(|| around(&orders, &[]))
        .unwrap_or_default()
}

/// Les places dont la chaîne peut rester : la plus longue suite déjà rangée.
fn longest_rise(orders: &[Option<&str>]) -> Vec<usize> {
    let mut best: Vec<Vec<usize>> = Vec::new();
    for (at, order) in orders.iter().enumerate() {
        let mut rise = Vec::new();
        if order.is_some() {
            for before in 0..at {
                if orders[before].is_some() && orders[before] < *order && best[before].len() > rise.len() {
                    rise.clone_from(&best[before]);
                }
            }
            rise.push(at);
        }
        best.push(rise);
    }
    best.into_iter().max_by_key(Vec::len).unwrap_or_default()
}

/// De nouvelles chaînes pour toutes les places sauf celles de `kept` ; `None`
/// s'il n'y a pas la place.
fn around(orders: &[Option<&str>], kept: &[usize]) -> Option<Vec<(usize, String)>> {
    let mut changes = Vec::new();
    let mut from = 0;
    let mut low = "";
    for stop in kept.iter().copied().chain([orders.len()]) {
        let high = orders.get(stop).copied().flatten();
        let mut made = Vec::new();
        spread(low, high, stop - from, &mut made)?;
        changes.extend((from..stop).zip(made));
        from = stop + 1;
        low = high.unwrap_or_default();
    }
    Some(changes)
}

/// `count` chaînes, dans l'ordre, entre `low` et `high`.
fn spread(low: &str, high: Option<&str>, count: usize, made: &mut Vec<String>) -> Option<()> {
    if count == 0 {
        return Some(());
    }
    let middle = between(low, high)?;
    spread(low, Some(&middle), count / 2, made)?;
    made.push(middle.clone());
    spread(&middle, high, count - count / 2 - 1, made)
}

/// Une chaîne entre `low` (vide : aucune borne) et `high`, aussi loin que
/// possible des deux, pour garder de la place aux déplacements suivants.
fn between(low: &str, high: Option<&str>) -> Option<String> {
    let digit = |text: &str, at: usize| text.as_bytes().get(at).map(|byte| i32::from(*byte) - FIRST);
    let mut high = high;
    let mut made = String::new();
    for at in 0..MAX_LENGTH {
        // Une chaîne finie vient avant toutes celles qui la prolongent.
        let after = digit(low, at).filter(|_| low.as_bytes().starts_with(made.as_bytes())).unwrap_or(-1);
        let before = match high {
            Some(high) => digit(high, at)?,
            None => COUNT,
        };
        let middle = (after + before).div_euclid(2);
        let chosen = if before - after > 1 { middle } else { after.max(0) };
        made.push(char::from(u8::try_from(FIRST + chosen).ok()?));
        // Jamais le premier caractère à la fin : rien ne se glisserait avant.
        if before - after > 1 && chosen > 0 {
            return Some(made);
        }
        if chosen < before {
            high = None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{between, changes};

    /// Range comme le SDK : par chaîne, puis sans chaîne ; puis par identifiant.
    fn sorted(mut teams: Vec<(String, Option<String>)>) -> Vec<String> {
        teams.sort_by(|a, b| (a.1.is_none(), &a.1, &a.0).cmp(&(b.1.is_none(), &b.1, &b.0)));
        teams.into_iter().map(|(id, _)| id).collect()
    }

    fn teams(list: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
        list.iter().map(|(id, order)| (id.to_string(), order.map(str::to_owned))).collect()
    }

    /// Applique les changements, vérifie l'ordre obtenu et dit combien il en a fallu.
    fn apply(wanted: &mut [(String, Option<String>)]) -> usize {
        let made = changes(wanted);
        for (at, order) in &made {
            assert!((1..=50).contains(&order.len()) && order.bytes().all(|b| (0x20..=0x7E).contains(&b)), "{order:?}");
            wanted[*at].1 = Some(order.clone());
        }
        let ids: Vec<String> = wanted.iter().map(|(id, _)| id.clone()).collect();
        assert_eq!(sorted(wanted.to_vec()), ids, "{wanted:?}");
        made.len()
    }

    #[test]
    fn n_ecrit_que_ce_qu_il_faut() {
        // Rien à changer : déjà dans l'ordre, avec ou sans chaînes.
        assert_eq!(apply(&mut teams(&[("a", None), ("b", None)])), 0);
        assert_eq!(apply(&mut teams(&[("z", Some("b")), ("y", Some("c")), ("a", None)])), 0);
        // La dernière passe en tête : elle seule.
        assert_eq!(apply(&mut teams(&[("c", None), ("a", None), ("b", None)])), 1);
        // Une équipe change de place entre deux autres : elle seule.
        assert_eq!(apply(&mut teams(&[("a", Some("b")), ("c", Some("x")), ("b", Some("m")), ("d", Some("z"))])), 1);
        // Entre deux voisines collées : on allonge.
        assert_eq!(apply(&mut teams(&[("a", Some("a")), ("c", Some("z")), ("b", Some("b"))])), 1);
        // Deux chaînes égales ne rangent rien.
        assert_eq!(apply(&mut teams(&[("b", Some("a")), ("a", Some("a"))])), 1);
    }

    #[test]
    fn sans_place_toutes_recoivent_une_chaine() {
        // Rien ne se range avant « espace », ni entre « a » et « a espace ».
        assert_eq!(between("", Some(" ")), None);
        assert_eq!(between("a", Some("a ")), None);
        assert_eq!(apply(&mut teams(&[("b", None), ("a", Some(" ")), ("c", Some("  "))])), 3);
    }

    #[test]
    fn mille_deplacements_gardent_l_ordre() {
        let mut list: Vec<(String, Option<String>)> = (0..12).map(|i| (format!("!{i:02}"), None)).collect();
        let mut seed = 7_usize;
        let mut writes = 0;
        for _ in 0..1000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 2_147_483_648;
            let moved = list.remove(seed / 7 % 12);
            list.insert(seed / 91 % 12, moved);
            writes += apply(&mut list);
        }
        assert!(writes < 1100, "{writes} écritures");
        // Toujours au même endroit, le cas qui use la place le plus vite.
        for _ in 0..500 {
            let moved = list.remove(11);
            list.insert(1, moved);
            apply(&mut list);
        }
    }
}
