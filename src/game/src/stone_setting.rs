//! Setting a spirit stone into a weapon or an armor (original `UseItemEx`, `ITEM_METIN`): a carried stone is
//! used on a carried item, takes one of that item's free sockets and is used up. It does not always work: a
//! stone that breaks leaves a piece of broken stone in the socket.
//!
//! A socket's number says what it holds: 0 nothing (no socket), 1 a free socket, 2 a free socket for the better
//! stones, anything above the vnum of the stone in it.
//!
//! Taking the stones out again (original `RefineItem`, `USE_DETACHMENT`): a stone remover used on an item gives
//! every set stone back; each emptied socket keeps a broken piece, as in the original (its commented-out code would
//! have freed the socket), so the socket cannot take a new stone.
//!
//! Cleaning the broken pieces out (original `UseItemEx` `USE_CLEAN_SOCKET`): a cleaning scroll used on an item with
//! a broken piece moves the set stones to the front and turns every other socket that had something back into a
//! free one.

use hyunasf_protocol::generated::constants::{ITEM_ARMOR, ITEM_FLAG_REFINEABLE, ITEM_METIN, ITEM_STONES_MAX_NUM, ITEM_USE, ITEM_WEAPON, USE_CLEAN_SOCKET, USE_DETACHMENT, WEARABLE_BODY, WEARABLE_WEAPON};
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
pub const NO_STONES_LINE: &str = "[LS;1108]";
/// "There are no broken stone pieces to clean out."
pub const NO_BROKEN_PIECES_LINE: &str = "[LS;395]";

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

/// Is this item a stone remover (original `ITEM_USE` / `USE_DETACHMENT`)?
pub fn is_stone_remover(proto: &ItemTable) -> bool {
    u32::from(proto.kind) == ITEM_USE && u32::from(proto.sub_type) == USE_DETACHMENT
}

/// The stones a remover took out of an item, and the item's sockets afterwards.
#[derive(Debug, PartialEq, Eq)]
pub struct TakenStones {
    pub stones: Vec<u32>,
    pub sockets: [i32; 6],
}

/// Original `RefineItem` for a stone remover: the stones set into an item (only items with the refinable flag
/// count) and its sockets afterwards. `Ok(None)`: not an item stones come out of (nothing is said); `Err`: it has
/// no stones.
pub fn take_stones_out(target: &PlayerItem, target_proto: &ItemTable) -> Result<Option<TakenStones>, &'static str> {
    if target_proto.flags & ITEM_FLAG_REFINEABLE == 0 {
        return Ok(None);
    }
    let mut sockets = target.sockets;
    let mut stones = Vec::new();
    for socket in &mut sockets[..ITEM_STONES_MAX_NUM as usize] {
        if *socket > HIGHEST_FREE_SOCKET_NUMBER && *socket != BROKEN_STONE_VNUM as i32 {
            stones.push(*socket as u32);
            *socket = BROKEN_STONE_VNUM as i32;
        }
    }
    if stones.is_empty() {
        return Err(NO_STONES_LINE);
    }
    Ok(Some(TakenStones { stones, sockets }))
}

/// Is this item a cleaning scroll (original `ITEM_USE` / `USE_CLEAN_SOCKET`)?
pub fn is_socket_cleaner(proto: &ItemTable) -> bool {
    u32::from(proto.kind) == ITEM_USE && u32::from(proto.sub_type) == USE_CLEAN_SOCKET
}

/// Original `USE_CLEAN_SOCKET`: the stone sockets of `sockets` without their broken pieces. The other stones keep
/// their order and move to the front; every socket after them that had something (a free socket or a broken piece)
/// becomes a free socket again, and the ones that had nothing stay without. `Err` when no stone socket holds a broken
/// piece.
pub fn clean_broken_pieces(sockets: &[i32; 6]) -> Result<[i32; 6], &'static str> {
    let stone_sockets = ITEM_STONES_MAX_NUM as usize;
    let broken = BROKEN_STONE_VNUM as i32;
    if !sockets[..stone_sockets].contains(&broken) {
        return Err(NO_BROKEN_PIECES_LINE);
    }
    let mut cleaned = *sockets;
    let mut next = 0;
    for &socket in &sockets[..stone_sockets] {
        if socket != broken && socket != 0 {
            cleaned[next] = socket;
            next += 1;
        }
    }
    for socket in &mut cleaned[next..stone_sockets] {
        if *socket > 0 {
            *socket = 1;
        }
    }
    Ok(cleaned)
}

/// Whether a try to set a stone works this time.
pub fn stone_holds(random: &mut fastrand::Rng) -> bool {
    random.u32(1..=100) <= SUCCESS_PERCENT
}

#[cfg(test)]
#[path = "../../../tests/unit/game/stone_setting.rs"]
mod tests;
