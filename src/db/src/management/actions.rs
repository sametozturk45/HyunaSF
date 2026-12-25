//! Carrying out what a management tool asks for.
//!
//! **A character in the game** belongs to its connection on a core: the core is ordered to do it and stores the result
//! like everything else the character does. **A character that is not in the game** belongs to this service; its row
//! and its items may still be in the write-behind cache, which would overwrite a change made in the tables alone. So
//! the change is made in both, while nobody loads the character and the cache writes nothing
//! ([`crate::cache::CacheService::edit_stored_characters`]). In between (selected but not in the game yet, or changing
//! maps) the answer is [`ManagementFailure::CharacterBusy`].
//!
//! Either way the changed rows of the character are written to the database before the answer goes out
//! ([`crate::cache::CacheService::write_character`]): a tool that reads the tables sees at once what it did.

use std::sync::Arc;

use futures::future::join_all;
use hyunasf_common::game_text;
use hyunasf_protocol::generated::tables::PlayerItem;
use hyunasf_protocol::management::{BiologistChange, BiologistMission, BiologistProgress, CharacterOrder, CoreAnswer, CoreOrder, HandledItem, ItemEdit, ItemGift, ItemState, MAXIMUM_ANNOUNCEMENT_LENGTH, ManagementFailure, ManagementRequest, ManagementResponse, MoneyChange, OnlineCharacter};
use hyunasf_protocol::message_codec::Packed;
use tracing::error;

use crate::peer::PeerHandle;
use crate::repository::character::CharacterIdentity;
use crate::state::DbState;

/// The answer to a request, and the character it was about (for the log).
pub struct Outcome {
    pub response: ManagementResponse,
    pub target: Option<CharacterIdentity>,
}

/// Something went wrong in the database: the tool learns that it failed, the log of the service why.
fn database_failure(error: sqlx::Error) -> ManagementFailure {
    error!(%error, "a request of the management failed in the database");
    ManagementFailure::Internal
}

pub async fn perform(state: &DbState, request: &ManagementRequest) -> Outcome {
    let (response, target) = match request.check() {
        Ok(()) => match request {
            ManagementRequest::ListCharacters => (Ok(ManagementResponse::Characters { characters: characters_in_the_game(state) }), None),
            ManagementRequest::Announce { text } => (announce(state, text).await, None),
            ManagementRequest::GiveItem { player_id, .. } | ManagementRequest::RemoveItem { player_id, .. } | ManagementRequest::SetMoney { player_id, .. } | ManagementRequest::Kick { player_id }
            | ManagementRequest::EditItem { player_id, .. } | ManagementRequest::SetBiologist { player_id, .. } => {
                match state.characters.identity(*player_id).await {
                    Ok(Some(target)) => {
                        let response = change_character(state, *player_id, request).await;
                        if response.is_ok() {
                            state.cache.write_character(*player_id).await;
                        }
                        (response, Some(target))
                    }
                    Ok(None) => (Err(ManagementFailure::UnknownCharacter), None),
                    Err(error) => (Err(database_failure(error)), None),
                }
            }
        },
        Err(failure) => (Err(failure), None),
    };
    Outcome { response: response.unwrap_or_else(|failure| ManagementResponse::Failed { failure }), target }
}

fn characters_in_the_game(state: &DbState) -> Vec<OnlineCharacter> {
    let peers = state.peers.newest_first();
    let describe = |(peer_id, character): (u32, hyunasf_protocol::game_events::CharacterPresence)| {
        // The characters of a core that just disconnected are about to be forgotten.
        let info = peers.iter().find(|peer| peer.id() == peer_id)?.info();
        Some(OnlineCharacter {
            player_id: character.player_id,
            character_name: character.character_name,
            account_id: character.account_id,
            account_name: character.account_name,
            level: character.level,
            channel: info.channel,
            core_name: info.core_name,
            map_index: character.map_index,
        })
    };
    state.presence.all().into_iter().filter_map(describe).collect()
}

/// Every core that serves players.
fn channel_cores(state: &DbState) -> Vec<Arc<PeerHandle>> {
    state.peers.newest_first().into_iter().filter(|peer| peer.is_set_up()).collect()
}

async fn announce(state: &DbState, text: &str) -> Result<ManagementResponse, ManagementFailure> {
    let text = game_text::encode(text).ok_or(ManagementFailure::BadText { maximum: MAXIMUM_ANNOUNCEMENT_LENGTH })?;
    let cores = channel_cores(state);
    let order = CoreOrder::Announce { text };
    let answers = join_all(cores.iter().map(|core| state.core_orders.send(core, &order))).await;
    let reached: Vec<u32> = answers.iter().filter_map(|answer| if let Ok(CoreAnswer::Announced { reached }) = answer { Some(*reached) } else { None }).collect();
    match (cores.is_empty(), reached.is_empty()) {
        (true, _) => Err(ManagementFailure::NoGameCore),
        (false, true) => Err(ManagementFailure::OutcomeUnknown),
        (false, false) => Ok(ManagementResponse::Announced { reached: reached.iter().sum() }),
    }
}

async fn change_character(state: &DbState, player_id: u32, request: &ManagementRequest) -> Result<ManagementResponse, ManagementFailure> {
    let order = match request {
        ManagementRequest::GiveItem { gift, .. } => CharacterOrder::GiveItem { gift: gift.clone() },
        ManagementRequest::RemoveItem { item_id, .. } => CharacterOrder::RemoveItem { item_id: *item_id },
        ManagementRequest::SetMoney { gold, cheque, .. } => CharacterOrder::SetMoney { gold: *gold, cheque: *cheque },
        ManagementRequest::Kick { .. } => CharacterOrder::Kick,
        ManagementRequest::EditItem { item_id, count, bonuses, stones, .. } => CharacterOrder::EditItem { item_id: *item_id, edit: ItemEdit { count: *count, bonuses: bonuses.clone(), stones: stones.clone() } },
        ManagementRequest::SetBiologist { mission, collected, end_wait, .. } => {
            CharacterOrder::SetBiologist { change: BiologistChange { mission: *mission, collected: *collected, end_wait: *end_wait }, missions: biologist_missions(state)? }
        }
        ManagementRequest::ListCharacters | ManagementRequest::Announce { .. } => return Err(ManagementFailure::Internal),
    };
    if let Some((peer_id, _)) = state.presence.find(player_id) {
        let core = state.peers.newest_first().into_iter().find(|peer| peer.id() == peer_id).ok_or(ManagementFailure::CharacterBusy)?;
        let answer = state.core_orders.send(&core, &CoreOrder::ToCharacter { player_id, order }).await;
        return match answer {
            Ok(CoreAnswer::ItemGiven { item }) => Ok(ManagementResponse::ItemGiven { item, in_game: true }),
            Ok(CoreAnswer::ItemRemoved { item }) => Ok(ManagementResponse::ItemRemoved { item, in_game: true }),
            Ok(CoreAnswer::MoneySet { money }) => Ok(ManagementResponse::MoneySet { money, in_game: true }),
            Ok(CoreAnswer::Kicked) => Ok(ManagementResponse::Kicked),
            Ok(CoreAnswer::ItemEdited { before, item }) => Ok(ManagementResponse::ItemEdited { before, item, in_game: true }),
            Ok(CoreAnswer::BiologistSet { before, progress }) => Ok(ManagementResponse::BiologistSet { before, progress, in_game: true }),
            Ok(other) => {
                error!(?other, "a core gave an answer that does not fit the order");
                Err(ManagementFailure::OutcomeUnknown)
            }
            // It is known to be in the game but not in the world of its core: between two maps, or leaving.
            Err(ManagementFailure::NotInGame) => Err(ManagementFailure::CharacterBusy),
            Err(failure) => Err(failure),
        };
    }
    match order {
        CharacterOrder::GiveItem { gift } => give_to_stored(state, player_id, &gift).await,
        CharacterOrder::RemoveItem { item_id } => remove_from_stored(state, player_id, item_id).await,
        CharacterOrder::SetMoney { gold, cheque } => set_money_of_stored(state, player_id, gold, cheque).await,
        CharacterOrder::Kick => Err(if state.logins.is_playing(player_id) { ManagementFailure::CharacterBusy } else { ManagementFailure::NotInGame }),
        CharacterOrder::EditItem { item_id, edit } => edit_stored_item(state, player_id, item_id, edit).await,
        CharacterOrder::SetBiologist { change, missions } => set_biologist_of_stored(state, player_id, &change, &missions).await,
    }
}

/// The missions of the boot tables, which the game cores were given too.
fn biologist_missions(state: &DbState) -> Result<Vec<BiologistMission>, ManagementFailure> {
    let Some(tables) = state.boot_data() else {
        error!("the biologist's missions are not loaded");
        return Err(ManagementFailure::Internal);
    };
    Ok(tables.biolog_missions.iter().map(BiologistMission::from).collect())
}

/// To be asked while the stored characters are held: whether this one is really only stored.
fn ensure_stored(state: &DbState, player_id: u32) -> Result<(), ManagementFailure> {
    if state.presence.find(player_id).is_some() || state.logins.is_playing(player_id) { Err(ManagementFailure::CharacterBusy) } else { Ok(()) }
}

/// The carried and worn items, by id: from the cache when it has them, it is ahead of the table.
async fn stored_items(state: &DbState, player_id: u32) -> Result<Vec<PlayerItem>, ManagementFailure> {
    let mut items = if state.cache.has_owner_set(player_id) { state.cache.items_of_owner(player_id) } else { state.items.load_for_owner(player_id).await.map_err(database_failure)? };
    items.retain(|item| item.vnum != 0);
    items.sort_by_key(|item| item.id);
    Ok(items)
}

/// A core makes the item and finds its place (it has the item table and the rules of the inventory); it is stored here
/// if nothing changed meanwhile.
async fn give_to_stored(state: &DbState, player_id: u32, gift: &ItemGift) -> Result<ManagementResponse, ManagementFailure> {
    let items = {
        let _held = state.cache.edit_stored_characters().await;
        ensure_stored(state, player_id)?;
        stored_items(state, player_id).await?
    };
    let core = channel_cores(state).into_iter().next().ok_or(ManagementFailure::NoGameCore)?;
    let order = CoreOrder::PrepareGift { player_id, items: items.iter().cloned().map(Packed).collect(), gift: gift.clone() };
    let (item, row) = match state.core_orders.send(&core, &order).await {
        Ok(CoreAnswer::GiftPrepared { item, row: Packed(row) }) => (item, row),
        // Preparing changes nothing, so here the outcome is known.
        Ok(_) | Err(ManagementFailure::OutcomeUnknown) => return Err(ManagementFailure::Internal),
        // The core still waits for its tables.
        Err(failure) => return Err(failure),
    };
    let _held = state.cache.edit_stored_characters().await;
    ensure_stored(state, player_id)?;
    if stored_items(state, player_id).await? != items {
        return Err(ManagementFailure::CharacterBusy);
    }
    state.items.save(&row).await.map_err(database_failure)?;
    if state.cache.has_owner_set(player_id) {
        state.cache.insert_loaded_item(row);
    }
    Ok(ManagementResponse::ItemGiven { item, in_game: false })
}

async fn remove_from_stored(state: &DbState, player_id: u32, item_id: u32) -> Result<ManagementResponse, ManagementFailure> {
    let _held = state.cache.edit_stored_characters().await;
    ensure_stored(state, player_id)?;
    let item = stored_items(state, player_id).await?.into_iter().find(|item| item.id == item_id).ok_or(ManagementFailure::ItemNotFound)?;
    state.items.delete(item_id).await.map_err(database_failure)?;
    state.cache.evict_item(item_id);
    Ok(ManagementResponse::ItemRemoved { item: HandledItem { item_id, vnum: item.vnum, count: item.count }, in_game: false })
}

async fn set_money_of_stored(state: &DbState, player_id: u32, gold: Option<u32>, cheque: Option<u32>) -> Result<ManagementResponse, ManagementFailure> {
    let _held = state.cache.edit_stored_characters().await;
    ensure_stored(state, player_id)?;
    let cached = state.cache.peek_player(player_id);
    let (gold_before, cheque_before) = match &cached {
        Some(player) => (player.gold, player.cheque),
        None => state.players.money(player_id).await.map_err(database_failure)?.ok_or(ManagementFailure::UnknownCharacter)?,
    };
    // `check` keeps both within what an `i32` holds.
    let new_amount = |wanted: Option<u32>, before: i32| wanted.map_or(before, |amount| i32::try_from(amount).unwrap_or(i32::MAX));
    let money = MoneyChange { gold_before, cheque_before, gold: new_amount(gold, gold_before), cheque: new_amount(cheque, cheque_before) };
    state.players.set_money(player_id, money.gold, money.cheque).await.map_err(database_failure)?;
    if let Some(mut player) = cached {
        (player.gold, player.cheque) = (money.gold, money.cheque);
        state.cache.put_player(player);
    }
    Ok(ManagementResponse::MoneySet { money, in_game: false })
}

/// One carried or worn item of a stored character.
async fn stored_item(state: &DbState, player_id: u32, item_id: u32) -> Result<PlayerItem, ManagementFailure> {
    stored_items(state, player_id).await?.into_iter().find(|item| item.id == item_id).ok_or(ManagementFailure::ItemNotFound)
}

/// Like [`give_to_stored`]: a core applies the rules, the result is stored here if nothing changed meanwhile.
async fn edit_stored_item(state: &DbState, player_id: u32, item_id: u32, edit: ItemEdit) -> Result<ManagementResponse, ManagementFailure> {
    let before = {
        let _held = state.cache.edit_stored_characters().await;
        ensure_stored(state, player_id)?;
        stored_item(state, player_id, item_id).await?
    };
    let core = channel_cores(state).into_iter().next().ok_or(ManagementFailure::NoGameCore)?;
    let row = match state.core_orders.send(&core, &CoreOrder::PrepareEdit { item: Packed(before.clone()), edit }).await {
        Ok(CoreAnswer::EditPrepared { row: Packed(row) }) => row,
        // Preparing changes nothing, so here the outcome is known.
        Ok(_) | Err(ManagementFailure::OutcomeUnknown) => return Err(ManagementFailure::Internal),
        Err(failure) => return Err(failure),
    };
    let _held = state.cache.edit_stored_characters().await;
    ensure_stored(state, player_id)?;
    if stored_item(state, player_id, item_id).await? != before {
        return Err(ManagementFailure::CharacterBusy);
    }
    state.items.save(&row).await.map_err(database_failure)?;
    let response = ManagementResponse::ItemEdited { before: ItemState::from(&before), item: ItemState::from(&row), in_game: false };
    if state.cache.has_owner_set(player_id) {
        state.cache.insert_loaded_item(row);
    }
    Ok(response)
}

async fn set_biologist_of_stored(state: &DbState, player_id: u32, change: &BiologistChange, missions: &[BiologistMission]) -> Result<ManagementResponse, ManagementFailure> {
    let _held = state.cache.edit_stored_characters().await;
    ensure_stored(state, player_id)?;
    let cached = state.cache.peek_player(player_id);
    let before = match &cached {
        Some(player) => BiologistProgress { mission: player.biolog_actual_mission, collected: player.biolog_collected_items, ready_at: player.biolog_cooldown },
        None => state.players.biologist(player_id).await.map_err(database_failure)?.ok_or(ManagementFailure::UnknownCharacter)?,
    };
    let progress = change.apply(before, missions)?;
    state.players.set_biologist(player_id, progress).await.map_err(database_failure)?;
    if let Some(mut player) = cached {
        (player.biolog_actual_mission, player.biolog_collected_items, player.biolog_cooldown) = (progress.mission, progress.collected, progress.ready_at);
        state.cache.put_player(player);
    }
    Ok(ManagementResponse::BiologistSet { before, progress, in_game: false })
}
