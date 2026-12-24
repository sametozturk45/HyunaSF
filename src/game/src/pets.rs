//! Pets: the companion a pet item calls (original `PetSystem.cpp`: `CPetSystem`, `CPetActor`, and
//! `CHARACTER::SummonPetFromItem` / `EnterPet`).
//!
//! A double click on a pet item (`ITEM_PET` / `PET_PAY`) calls the animal its value 0 names; the next double click on
//! any pet item sends it away. While it is there the item's bonuses count for its owner and one of the item's sockets
//! says so, which is how the pet comes back after a login. It leaves when its owner falls or no longer carries the item.
//!
//! This module holds the rules; the animal itself is a [`crate::non_player::NonPlayer`] the
//! [`crate::population::Population`] owns and leads, and the connection of the owner keeps it; both, and how it follows,
//! are described in [`crate::companions`].
//!
//! Not here: the pets that grow (`growth_petsystem.cpp`), the look change of a pet item (`ENABLE_CHANGE_LOOK_SYSTEM`)
//! and the `pet.*` functions of the quests.

use hyunasf_protocol::generated::constants::{ITEM_PET, PET_PAY};
use hyunasf_protocol::generated::game_to_client::SpecificEffect;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemPos, ItemTable, PlayerItem};
use hyunasf_protocol::wire::{FixedCString, WireCodec};

use crate::boot_tables::BootTables;
use crate::inventory::{self, ItemChange, Slot, WINDOW_INVENTORY};
use crate::player_character::PlayerCharacter;

/// The socket of a pet item that is 1 while its pet is out (original `PET_SEAL_ACTIVE_SOCKET_IDX`).
pub const ACTIVE_SOCKET: usize = 2;
/// Pets whose bonuses count in a dungeon only (original `__PetCheckBuff`). There are no dungeons yet, so they give none.
const DUNGEON_ONLY_PETS: [i32; 2] = [34_004, 34_009];
/// What everybody sees where a pet appears.
const APPEAR_EFFECT_FILE: &str = "d:\\ymir work\\effect\\etc\\appear_die\\npc2_appear.mse";

/// Whether the item calls a pet.
pub fn is_pet_item(proto: &ItemTable) -> bool {
    u32::from(proto.kind) == ITEM_PET && u32::from(proto.sub_type) == PET_PAY
}

/// The mob number of the pet the item calls; `None` when the item names none.
pub fn pet_vnum(proto: &ItemTable) -> Option<u32> {
    u32::try_from(proto.values[0]).ok().filter(|vnum| *vnum != 0)
}

fn gives_bonuses(proto: &ItemTable) -> bool {
    !DUNGEON_ONLY_PETS.contains(&proto.values[0])
}

/// `GC_SPECIFIC_EFFECT`: the puff in which the pet `vid` appears.
pub fn appear_effect_packet(vid: u32) -> Vec<u8> {
    SpecificEffect { header: game_to_client::SPECIFIC_EFFECT, vid, effect_file: FixedCString::from_text(APPEAR_EFFECT_FILE) }.to_wire_bytes()
}

impl PlayerCharacter {
    /// The place of the pet item at `cell`, when there is a carried one.
    pub fn pet_item_at(&self, cell: &ItemPos, tables: Option<&BootTables>) -> Option<Slot> {
        let slot = inventory::slot_of_client_cell(cell).filter(|slot| slot.0 == WINDOW_INVENTORY)?;
        tables?.item(self.inventory.get(slot)?.vnum).is_some_and(is_pet_item).then_some(slot)
    }

    /// The carried item whose pet was out when the character was saved.
    pub fn marked_pet_item(&self, tables: Option<&BootTables>) -> Option<Slot> {
        let tables = tables?;
        self.inventory.items_of_window(WINDOW_INVENTORY).find(|item| item.sockets[ACTIVE_SOCKET] == 1 && tables.item(item.vnum).is_some_and(is_pet_item)).map(|item| (item.window, item.pos))
    }

    /// The pet of the item at `slot` is out now: the item says so and its bonuses count.
    pub fn pet_summoned(&mut self, slot: Slot, tables: Option<&BootTables>) -> ItemChange {
        let Some(item_id) = self.inventory.get(slot).map(|item| item.id) else { return ItemChange::default() };
        self.active_pet_item = Some(item_id);
        let change = self.mark_pet_item(slot, true, tables);
        self.finish_equipment_change(change, tables)
    }

    /// The same at the login, where the item says so already and the health was saved with the bonuses.
    pub fn pet_resumed(&mut self, slot: Slot, tables: Option<&BootTables>) -> ItemChange {
        self.active_pet_item = self.inventory.get(slot).map(|item| item.id);
        self.gear_resumed(tables);
        ItemChange { packets: vec![self.points_packet().to_wire_bytes()], ..ItemChange::default() }
    }

    /// The pet is gone: its item (if it is still carried) says so and its bonuses end.
    pub fn pet_dismissed(&mut self, tables: Option<&BootTables>) -> ItemChange {
        let Some(item_id) = self.active_pet_item.take() else { return ItemChange::default() };
        let change = self.inventory.slot_of_id(item_id).map(|slot| self.mark_pet_item(slot, false, tables)).unwrap_or_default();
        self.finish_equipment_change(change, tables)
    }

    /// Whether the item of the pet that is out is no longer carried.
    pub fn has_lost_pet_item(&self) -> bool {
        self.active_pet_item.is_some_and(|item_id| self.inventory.slot_of_id(item_id).is_none_or(|slot| slot.0 != WINDOW_INVENTORY))
    }

    /// The item of the pet that is out, when its bonuses count.
    pub(crate) fn pet_item_with_bonuses(&self, tables: Option<&BootTables>) -> Option<&PlayerItem> {
        let item = self.inventory.get(self.inventory.slot_of_id(self.active_pet_item?)?)?;
        tables?.item(item.vnum).is_some_and(gives_bonuses).then_some(item)
    }

    fn mark_pet_item(&mut self, slot: Slot, is_out: bool, tables: Option<&BootTables>) -> ItemChange {
        let Some(mut item) = self.inventory.take(slot) else { return ItemChange::default() };
        item.sockets[ACTIVE_SOCKET] = i32::from(is_out);
        self.inventory.put(item.clone());
        ItemChange { packets: vec![inventory::item_set_packet(&item, tables).to_wire_bytes()], saves: vec![item], ..ItemChange::default() }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/pets.rs"]
mod tests;
