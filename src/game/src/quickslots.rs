//! The hotbar (original `char_quickslot.cpp`): 36 slots, each holding an item, a skill or a command. The client asks
//! to add, delete and swap slots; the server stores them with the character and answers every change with the same
//! packet type, which is what makes the client draw the slot.

use hyunasf_protocol::generated::common_packets::{QuickslotAdd, QuickslotDel, QuickslotSwap};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::Quickslot;
use hyunasf_protocol::wire::WireCodec;

/// Number of hotbar slots (original `QUICKSLOT_MAX_NUM`).
pub const QUICKSLOT_COUNT: usize = 36;
/// What a slot holds (original `QUICKSLOT_TYPE_*`; 0 is an empty slot).
const SLOT_TYPE_ITEM: u8 = 1;
const SLOT_TYPE_SKILL: u8 = 2;
const SLOT_TYPE_COMMAND: u8 = 3;
/// Skills are numbered below this (original `SKILL_MAX_NUM`).
const SKILL_NUMBER_LIMIT: u8 = 255;
/// The carried inventory cells an item slot may point at (original `IsDefaultInventoryPosition`).
const ITEM_CELL_LIMIT: u8 = 90;

/// Stores a slot (original `SetQuickslot`). Returns the packets for the client, or `None` when the slot is refused.
/// A slot that already holds the same thing elsewhere is emptied first.
pub fn set_slot(slots: &mut [Quickslot], position: u8, slot: Quickslot) -> Option<Vec<Vec<u8>>> {
    if usize::from(position) >= QUICKSLOT_COUNT.min(slots.len()) {
        return None;
    }
    let allowed = match slot.kind {
        SLOT_TYPE_ITEM => slot.pos < ITEM_CELL_LIMIT,
        SLOT_TYPE_SKILL => slot.pos < SKILL_NUMBER_LIMIT,
        SLOT_TYPE_COMMAND => true,
        _ => false,
    };
    if !allowed {
        return None;
    }
    let mut packets = Vec::new();
    for other in 0..QUICKSLOT_COUNT.min(slots.len()) {
        if slots[other].kind == slot.kind && slots[other].pos == slot.pos {
            slots[other] = Quickslot::default();
            packets.push(QuickslotDel { header: game_to_client::QUICKSLOT_DEL, pos: other as u8 }.to_wire_bytes());
        }
    }
    slots[usize::from(position)] = slot.clone();
    packets.push(QuickslotAdd { header: game_to_client::QUICKSLOT_ADD, pos: position, slot }.to_wire_bytes());
    Some(packets)
}

/// Empties a slot (original `DelQuickslot`).
pub fn delete_slot(slots: &mut [Quickslot], position: u8) -> Option<Vec<u8>> {
    if usize::from(position) >= QUICKSLOT_COUNT.min(slots.len()) {
        return None;
    }
    slots[usize::from(position)] = Quickslot::default();
    Some(QuickslotDel { header: game_to_client::QUICKSLOT_DEL, pos: position }.to_wire_bytes())
}

/// Exchanges two slots (original `SwapQuickslot`).
pub fn swap_slots(slots: &mut [Quickslot], first: u8, second: u8) -> Option<Vec<u8>> {
    let limit = QUICKSLOT_COUNT.min(slots.len());
    if usize::from(first) >= limit || usize::from(second) >= limit {
        return None;
    }
    slots.swap(usize::from(first), usize::from(second));
    Some(QuickslotSwap { header: game_to_client::QUICKSLOT_SWAP, pos: first, pos_to: second }.to_wire_bytes())
}

/// Original `SyncQuickslot` for an item that went from one carried cell to another: every slot that pointed at
/// `old_cell` points at `new_cell` now. Returns the packets for the client. Cells a slot cannot point at
/// ([`ITEM_CELL_LIMIT`]) empty the slot instead.
pub fn sync_moved_item(slots: &mut [Quickslot], old_cell: u16, new_cell: u16) -> Vec<Vec<u8>> {
    let positions: Vec<u8> = item_slot_positions(slots).filter(|(_, cell)| *cell == old_cell).map(|(position, _)| position).collect();
    let mut packets = Vec::new();
    for position in positions {
        let moved = u8::try_from(new_cell).ok().and_then(|pos| set_slot(slots, position, Quickslot { kind: SLOT_TYPE_ITEM, pos }));
        match moved {
            Some(answers) => packets.extend(answers),
            None => packets.extend(delete_slot(slots, position)),
        }
    }
    packets
}

/// [`sync_moved_item`] for items that moved at the same time, given as `(old cell, new cell)`: they may have taken each
/// other's cells, so every slot is looked up before the first one changes.
pub fn sync_moved_items(slots: &mut [Quickslot], moves: &[(u16, u16)]) -> Vec<Vec<u8>> {
    let followed: Vec<(u8, u16)> = item_slot_positions(slots).filter_map(|(position, cell)| Some((position, moves.iter().find(|(old_cell, _)| *old_cell == cell)?.1))).collect();
    let mut packets = Vec::new();
    // Setting a slot empties another one that shows the same cell; if that one follows an item too, its turn fills it again.
    for (position, new_cell) in followed {
        match u8::try_from(new_cell).ok().and_then(|pos| set_slot(slots, position, Quickslot { kind: SLOT_TYPE_ITEM, pos })) {
            Some(answers) => packets.extend(answers),
            None => packets.extend(delete_slot(slots, position)),
        }
    }
    packets
}

/// Original `SyncQuickslot` for items that are gone (used up, dropped, worn, sold): every item slot whose cell
/// `is_occupied` does not hold anything any more is emptied. Returns the packets for the client.
pub fn forget_empty_item_cells(slots: &mut [Quickslot], is_occupied: impl Fn(u16) -> bool) -> Vec<Vec<u8>> {
    let positions: Vec<u8> = item_slot_positions(slots).filter(|(_, cell)| !is_occupied(*cell)).map(|(position, _)| position).collect();
    positions.into_iter().filter_map(|position| delete_slot(slots, position)).collect()
}

/// The slots that point at an item: their position on the hotbar and the carried cell they point at.
fn item_slot_positions(slots: &[Quickslot]) -> impl Iterator<Item = (u8, u16)> + '_ {
    slots.iter().take(QUICKSLOT_COUNT).enumerate().filter(|(_, slot)| slot.kind == SLOT_TYPE_ITEM).map(|(position, slot)| (position as u8, u16::from(slot.pos)))
}

/// The packets that show the stored hotbar to the client after the character was loaded (original `CInputDB::PlayerLoad`).
pub fn login_packets(slots: &[Quickslot]) -> Vec<Vec<u8>> {
    slots
        .iter()
        .take(QUICKSLOT_COUNT)
        .enumerate()
        .filter(|(_, slot)| slot.kind != 0)
        .map(|(position, slot)| QuickslotAdd { header: game_to_client::QUICKSLOT_ADD, pos: position as u8, slot: slot.clone() }.to_wire_bytes())
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/game/quickslots.rs"]
mod tests;
