//! Setting a spirit stone into a weapon or an armor (original `UseItemEx`, `ITEM_METIN`): a carried stone is
//! used on a carried item, takes one of that item's free sockets and is used up. It does not always work: a
//! stone that breaks leaves a piece of broken stone in the socket.
//!
//! A socket's number says what it holds: 0 nothing (no socket), 1 a free socket, 2 a free socket for the better
//! stones, anything above the vnum of the stone in it.

use hyunasf_protocol::generated::constants::{ITEM_ARMOR, ITEM_METIN, ITEM_STONES_MAX_NUM, ITEM_WEAPON, WEARABLE_BODY, WEARABLE_WEAPON};
use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};

use crate::boot_tables::BootTables;

/// What is left in a socket when a stone breaks while it is set.
pub const BROKEN_STONE_VNUM: u32 = 28960;
/// Out of a hundred tries, how many set the stone.
pub const SUCCESS_PERCENT: u32 = 30;
/// The highest number a free socket has; everything above is a stone.
const HIGHEST_FREE_SOCKET_NUMBER: i32 = 2;
/// The value of a stone that says which kind it is (the stones +0 to +4 of one kind share it); an item takes one
/// stone of a kind.
const STONE_KIND_VALUE_INDEX: usize = 5;
/// The value of a stone that says which sockets take it: only those with at least this number.
const NEEDED_SOCKET_VALUE_INDEX: usize = 2;

pub const SAME_KIND_LINE: &str = "[LS;426]";
pub const NOT_FOR_THIS_ITEM_LINE: &str = "[LS;427]";
pub const NOT_FOR_WEAPONS_LINE: &str = "[LS;428]";
pub const SET_LINE: &str = "[LS;429]";
pub const BROKEN_LINE: &str = "[LS;430]";
pub const NO_FREE_SOCKET_LINE: &str = "[LS;431]";

pub fn is_stone(proto: &ItemTable) -> bool {
    u32::from(proto.kind) == ITEM_METIN
}

/// The socket of `target` that would take `stone`, or the chat line that says why none does.
pub fn socket_for_stone(stone: &ItemTable, target: &PlayerItem, target_proto: &ItemTable, tables: &BootTables) -> Result<usize, &'static str> {
    let sockets = &target.sockets[..ITEM_STONES_MAX_NUM as usize];
    let set_stones = sockets.iter().filter(|socket| **socket > HIGHEST_FREE_SOCKET_NUMBER).filter_map(|socket| tables.item(u32::try_from(*socket).ok()?));
    if set_stones.into_iter().any(|set_stone| set_stone.values[STONE_KIND_VALUE_INDEX] == stone.values[STONE_KIND_VALUE_INDEX]) {
        return Err(SAME_KIND_LINE);
    }
    match u32::from(target_proto.kind) {
        ITEM_ARMOR if stone.wear_flags & WEARABLE_BODY == 0 || target_proto.wear_flags & WEARABLE_BODY == 0 => return Err(NOT_FOR_THIS_ITEM_LINE),
        ITEM_WEAPON if stone.wear_flags & WEARABLE_WEAPON == 0 => return Err(NOT_FOR_WEAPONS_LINE),
        ITEM_ARMOR | ITEM_WEAPON => {}
        _ => return Err(NO_FREE_SOCKET_LINE),
    }
    let needed = stone.values[NEEDED_SOCKET_VALUE_INDEX];
    sockets.iter().position(|socket| (1..=HIGHEST_FREE_SOCKET_NUMBER).contains(socket) && *socket >= needed).ok_or(NO_FREE_SOCKET_LINE)
}

/// Whether a try to set a stone works this time.
pub fn stone_holds(random: &mut fastrand::Rng) -> bool {
    random.u32(1..=100) <= SUCCESS_PERCENT
}

#[cfg(test)]
#[path = "../../../tests/unit/game/stone_setting.rs"]
mod tests;
