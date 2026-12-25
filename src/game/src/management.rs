//! Interventions of a management tool in this core (HyunaSF; the original had the text commands of its P2P port,
//! `CInputP2P` / `ProcessTextLine`). The db service knows which core a character is on and sends the order here
//! ([`CoreOrder`]); the connection of the character carries it out between two packets, like everything else that
//! happens to a character (`connection::orders`), and the answer goes back after what it stored.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::constants::{ITEM_FLAG_STACKABLE, ITEM_METIN};
use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem, PlayerItemAttribute, PlayerTable};
use hyunasf_protocol::management::headers::GAME_TO_DB_ORDER_ANSWER;
use hyunasf_protocol::management::{CoreAnswer, CoreOrder, HandledItem, ItemBonus, ItemEdit, ItemGift, MAXIMUM_STONES, ManagementFailure};
use hyunasf_protocol::message_codec::{MessageCodec, Packed};
use tracing::{info, warn};

use crate::boot_tables::BootTables;
use crate::chat;
use crate::db_client::DbClient;
use crate::inventory;
use crate::item_attributes::NewItemBonuses;
use crate::item_ids::ItemIdAllocator;
use crate::player_character::PlayerCharacter;
use crate::service_context::ServiceContext;
use crate::world::PlayerEvent;

/// Where the answer to an order goes. An order that is dropped without an answer (the character left the game while
/// the order was on its way) answers that the character is not there.
#[derive(Clone)]
pub struct OrderReply(Arc<PendingReply>);

struct PendingReply {
    db: DbClient,
    order_number: u32,
    is_answered: AtomicBool,
}

impl PendingReply {
    fn answer(&self, answer: &CoreAnswer) {
        if !self.is_answered.swap(true, Ordering::Relaxed) {
            self.db.send_frame(DbFrame { header: GAME_TO_DB_ORDER_ANSWER, handle: self.order_number, payload: Bytes::from(answer.to_message_bytes()) });
        }
    }
}

impl Drop for PendingReply {
    fn drop(&mut self) {
        self.answer(&CoreAnswer::Failed { failure: ManagementFailure::NotInGame });
    }
}

impl OrderReply {
    pub fn new(db: DbClient, order_number: u32) -> Self {
        Self(Arc::new(PendingReply { db, order_number, is_answered: AtomicBool::new(false) }))
    }

    /// Only the first answer counts.
    pub fn answer(&self, answer: &CoreAnswer) {
        self.0.answer(answer);
    }
}

impl PartialEq for OrderReply {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for OrderReply {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "OrderReply({})", self.0.order_number)
    }
}

/// Takes an order of the db service: what needs a character goes to its connection, the rest is done here.
pub fn receive_order(context: &ServiceContext, frame: &DbFrame) {
    let reply = OrderReply::new(context.db.clone(), frame.handle);
    let order = match CoreOrder::from_message_bytes(&frame.payload) {
        Ok(order) => order,
        Err(error) => {
            warn!(%error, "an order of the db service cannot be read");
            return reply.answer(&CoreAnswer::Failed { failure: ManagementFailure::Internal });
        }
    };
    match order {
        CoreOrder::ToCharacter { player_id, order } => {
            // Without such a character the event is dropped, and with it the reply: "not in the game".
            context.world.notify_player_id(player_id, PlayerEvent::Management { order: Box::new(order), reply });
        }
        CoreOrder::Announce { text } => {
            let reached = context.world.send_to_all(&chat::chat_packet_bytes(chat::CHAT_TYPE_NOTICE, 0, 0, &text));
            info!(reached, "announcement of the management");
            reply.answer(&CoreAnswer::Announced { reached: reached as u32 });
        }
        CoreOrder::PrepareGift { player_id, items, gift } => {
            let tables = context.tables.current();
            let answer = match prepare_gift(player_id, items.into_iter().map(|Packed(item)| item).collect(), &gift, &context.item_ids, tables.as_deref()) {
                Ok((item, row)) => CoreAnswer::GiftPrepared { item, row: Packed(row) },
                Err(failure) => CoreAnswer::Failed { failure },
            };
            reply.answer(&answer);
        }
        CoreOrder::PrepareEdit { item: Packed(item), edit } => {
            let answer = match context.tables.current().ok_or(ManagementFailure::CharacterBusy).and_then(|tables| edited_item(&item, &edit, &tables)) {
                Ok(row) => CoreAnswer::EditPrepared { row: Packed(row) },
                Err(failure) => CoreAnswer::Failed { failure },
            };
            reply.answer(&answer);
        }
    }
}

fn is_stackable(proto: &ItemTable) -> bool {
    proto.flags & ITEM_FLAG_STACKABLE != 0
}

fn check_stack(count: u32, proto: &ItemTable) -> Result<(), ManagementFailure> {
    if count > 1 && !is_stackable(proto) { Err(ManagementFailure::NotStackable) } else { Ok(()) }
}

/// The bonus slots of an item that has exactly these bonuses.
fn chosen_bonuses(bonuses: &[ItemBonus], proto: &ItemTable) -> Result<[PlayerItemAttribute; 7], ManagementFailure> {
    if is_stackable(proto) && !bonuses.is_empty() {
        return Err(ManagementFailure::BonusesOnStack);
    }
    let mut attributes: [PlayerItemAttribute; 7] = Default::default();
    for (slot, bonus) in attributes.iter_mut().zip(bonuses) {
        *slot = PlayerItemAttribute { kind: bonus.kind, value: bonus.value };
    }
    Ok(attributes)
}

/// What a socket holds that has this stone.
fn socket_of_stone(vnum: u32, tables: &BootTables) -> Result<i32, ManagementFailure> {
    let is_stone = tables.item(vnum).is_some_and(|stone| u32::from(stone.kind) == ITEM_METIN);
    i32::try_from(vnum).ok().filter(|_| is_stone).ok_or(ManagementFailure::NotAStone { vnum })
}

/// Makes the item of a gift: as a shop makes a new one, with the chosen bonuses instead of the usual ones when there
/// are some, and the stones in its first sockets.
pub fn make_gift(gift: &ItemGift, tables: &BootTables, random: &mut fastrand::Rng) -> Result<PlayerItem, ManagementFailure> {
    let proto = tables.item(gift.vnum).ok_or(ManagementFailure::UnknownItemKind { vnum: gift.vnum })?;
    gift.check()?;
    check_stack(gift.count, proto)?;
    let mut item = inventory::new_item_with_bonuses(gift.vnum, gift.count, Some(tables), NewItemBonuses::Addon, random);
    crate::item_apply_random::set_rolled(&mut item, &inventory::roll_random_applies(gift.vnum, Some(tables), random));

    if let Some(bonuses) = &gift.bonuses {
        item.attr = chosen_bonuses(bonuses, proto)?;
    }
    let sockets = u32::from(proto.gain_socket_pct).min(MAXIMUM_STONES);
    if gift.stones.len() > sockets as usize {
        return Err(ManagementFailure::TooManyStones { sockets });
    }
    for (socket, vnum) in item.sockets.iter_mut().zip(&gift.stones) {
        *socket = socket_of_stone(*vnum, tables)?;
    }
    Ok(item)
}

/// What a socket holds that is open and empty.
const OPEN_SOCKET: i32 = 1;

/// How many sockets of an existing item take stones. `table_sockets` (`gain_socket_pct`) is what a new item of its kind
/// has; an item in the game can have got more. Kinds without any keep times and states there, never stones.
pub fn stone_socket_count(table_sockets: u32, sockets: &[i32; 6]) -> u32 {
    if table_sockets == 0 {
        return 0;
    }
    let used = sockets[..MAXIMUM_STONES as usize].iter().rposition(|socket| *socket != 0).map_or(0, |last| last as u32 + 1);
    used.max(table_sockets).min(MAXIMUM_STONES)
}

/// The item after a change, by the rules a new one is made with ([`make_gift`]). It keeps everything the edit does not
/// name.
pub fn edited_item(item: &PlayerItem, edit: &ItemEdit, tables: &BootTables) -> Result<PlayerItem, ManagementFailure> {
    let proto = tables.item(item.vnum).ok_or(ManagementFailure::UnknownItemKind { vnum: item.vnum })?;
    edit.check()?;
    let mut item = item.clone();
    if let Some(count) = edit.count {
        check_stack(count, proto)?;
        item.count = count;
    }
    if let Some(bonuses) = &edit.bonuses {
        item.attr = chosen_bonuses(bonuses, proto)?;
    }
    if let Some(stones) = &edit.stones {
        let sockets = stone_socket_count(u32::from(proto.gain_socket_pct), &item.sockets);
        if stones.len() > sockets as usize {
            return Err(ManagementFailure::TooManyStones { sockets });
        }
        for (socket, vnum) in item.sockets.iter_mut().zip(stones) {
            // A socket that already says so stays as it is, also a closed one and one with a broken stone.
            let is_unchanged = i64::from(*vnum) == i64::from(*socket) || (*vnum == 0 && *socket <= OPEN_SOCKET);
            if !is_unchanged {
                *socket = if *vnum == 0 { OPEN_SOCKET } else { socket_of_stone(*vnum, tables)? };
            }
        }
    }
    Ok(item)
}

/// Puts a gift into the inventory of a character. Returns what the client gets and the row to store.
pub fn give(character: &mut PlayerCharacter, gift: &ItemGift, item_ids: &ItemIdAllocator, tables: Option<&BootTables>, random: &mut fastrand::Rng) -> Result<(HandledItem, Vec<Vec<u8>>, PlayerItem), ManagementFailure> {
    // Until its items arrived nobody knows which cells are free.
    let tables = tables.ok_or(ManagementFailure::CharacterBusy)?;
    if !character.inventory.is_loaded() {
        return Err(ManagementFailure::CharacterBusy);
    }
    let made = make_gift(gift, tables, random)?;
    let proto = tables.item(gift.vnum).ok_or(ManagementFailure::UnknownItemKind { vnum: gift.vnum })?;
    // Asked before, because `receive_item` tells its reasons only as lines for the chat window.
    let has_room = character.inventory.first_free_place_for(proto, gift.vnum, Some(tables)).is_some();
    let (packets, mut rows) = character.receive_item(made, item_ids, Some(tables)).map_err(|reason| {
        if has_room {
            warn!(reason, vnum = gift.vnum, "a gift could not be made");
            ManagementFailure::Internal
        } else {
            ManagementFailure::NoRoom
        }
    })?;
    let row = rows.pop().ok_or(ManagementFailure::Internal)?;
    Ok((HandledItem { item_id: row.id, vnum: row.vnum, count: gift.count }, packets, row))
}

/// [`give`] for a character that is not in the game: only its items matter.
fn prepare_gift(player_id: u32, items: Vec<PlayerItem>, gift: &ItemGift, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> Result<(HandledItem, PlayerItem), ManagementFailure> {
    let mut character = PlayerCharacter::new(0, PlayerTable { id: player_id, ..PlayerTable::default() }, 1);
    character.inventory.load(items, tables);
    give(&mut character, gift, item_ids, tables, &mut fastrand::Rng::new()).map(|(item, _, row)| (item, row))
}

#[cfg(test)]
#[path = "../../../tests/unit/game/management.rs"]
mod tests;
