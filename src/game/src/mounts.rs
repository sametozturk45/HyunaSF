//! Riding a mount: the rules that change while a character sits on one (original `CHARACTER::MountVnum`,
//! `IsRiding`, `CanUseHorseSkill`, `CItem::IsNewMountItem`, `g_alNoWarpMountMaps`, the mount part of
//! `NEW_GET_EXP`).
//!
//! Every mount of this version is a costume (`ENABLE_MOUNT_COSTUME_EX_SYSTEM`): the item is worn in a cell of its own
//! and its `APPLY_MOUNT` bonus names the animal (`POINT_MOUNT`, a mob number). A character rides exactly as long as
//! something it wears or feels gives that point; death does not end it (`DISABLE_STOP_RIDING_WHEN_DIE`).
//!
//! Getting off (**on purpose not the original**, the user's wish of 2026-12-23): the original put the item back into the
//! inventory, and only the horse of the stable walked beside its owner. Here the item stays worn and its animal walks
//! beside the character ([`crate::companions`]). A socket of the item says so, and an item that says so gives none of its
//! bonuses: they count on the mount only, as before.
//!
//! Not here yet: the horse of the stable (`char_horse.cpp`, `horse_rider.cpp`), which is summoned, fed and ridden by
//! commands and quests of its own.
//!
//! Pure logic only: the character says what it rides, the connection and the commands ask here what follows.

use hyunasf_protocol::generated::constants::{APPLY_MOUNT, COSTUME_MOUNT, ITEM_COSTUME};
use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};
use hyunasf_protocol::wire::WireCodec;

use crate::boot_tables::BootTables;
use crate::equipment::{self, WEAR_COSTUME_MOUNT};
use crate::inventory::{self, ItemChange, Slot, WINDOW_EQUIPMENT};
use crate::player_character::PlayerCharacter;
use crate::point_types::POINT_MOUNT;

/// Locale strings the client expands itself; the original sent exactly these.
/// "Call your horse first": `/ride` found nothing to ride.
pub const LOCALE_NOTHING_TO_RIDE: &str = "[LS;501]";
/// "You cannot warp to this map on a mount."
pub const LOCALE_MAP_CLOSED_TO_MOUNTS: &str = "[LS;4257]";
/// "You cannot ride in a wedding dress or a tuxedo." The original has this line for the horse; its line for putting the
/// clothes on while riding is broken in the source, and this one says the same.
pub const LOCALE_NO_WEDDING_CLOTHES: &str = "[LS;883]";

/// The socket of a worn mount that is 1 while the animal walks beside its owner. The first two belong to items with a time
/// limit; it is the one the pets use too.
pub const WALKS_BESIDE_SOCKET: usize = crate::pets::ACTIVE_SOCKET;
const MOUNT_SLOT: Slot = (WINDOW_EQUIPMENT, WEAR_COSTUME_MOUNT as u16);

/// The tuxedos and wedding dresses nobody rides in (original: item numbers in `EquipItem` and `StartRiding`).
const WEDDING_CLOTHES: std::ops::RangeInclusive<u32> = 11_901..=11_904;
/// Maps a riding character is not let into (original `g_alNoWarpMountMaps`: the underworld, the guild war and the
/// empire war).
const MAPS_CLOSED_TO_MOUNTS: [i32; 3] = [218, 110, 103];
/// Horse levels per grade (original `GetHorseGrade`): 1-10 beginner, 11-20 combat, 21-30 military.
const HORSE_LEVELS_PER_GRADE: u8 = 10;
/// Only riders of a military horse use skills on a mount, whatever mount it is.
const HORSE_GRADE_FOR_SKILLS: u8 = 3;
/// The lions and royal tigers that teach their rider more (original `NEW_GET_EXP`).
const EXPERIENCE_MOUNTS: [u32; 7] = [20_114, 20_120, 20_121, 20_122, 20_123, 20_124, 20_125];
const EXPERIENCE_MOUNT_BONUS_PERCENT: u32 = 30;

/// Whether the item is something to ride (original `IsNewMountItem`; the table has no item of the old kind).
pub fn is_mount_item(proto: &ItemTable) -> bool {
    u32::from(proto.kind) == ITEM_COSTUME && u32::from(proto.sub_type) == COSTUME_MOUNT
}

/// The mob number of the animal the mount item calls (its `APPLY_MOUNT` bonus); `None` when it names none.
pub fn animal_of(proto: &ItemTable) -> Option<u32> {
    proto.applies.iter().find(|apply| u32::from(apply.kind) == APPLY_MOUNT).and_then(|apply| u32::try_from(apply.value).ok()).filter(|vnum| *vnum != 0)
}

/// Whether the body armor `vnum` cannot be put on while riding.
pub fn is_wedding_clothing(vnum: u32) -> bool {
    WEDDING_CLOTHES.contains(&vnum)
}

/// Whether a riding character is refused a warp to the map.
pub fn is_map_closed_to_mounts(map_index: i32) -> bool {
    MAPS_CLOSED_TO_MOUNTS.contains(&map_index)
}

/// Original `GetHorseGrade`: 0 without a horse, then 1 to 3.
pub fn horse_grade(horse_level: u8) -> u8 {
    horse_level.div_ceil(HORSE_LEVELS_PER_GRADE)
}

/// Whether a character may use skills while it rides (original `CanUseHorseSkill`). It is the level of the
/// character's own horse that counts, on every mount.
pub fn can_use_skills_while_riding(horse_level: u8) -> bool {
    horse_grade(horse_level) == HORSE_GRADE_FOR_SKILLS
}

/// Percent the mount adds to the experience of a kill, besides what its item says. The original gave 10 percent for
/// the boar, wolf, tiger and lion too, but only with their item in a unique cell, where a costume never is.
pub fn experience_bonus_percent(mount_vnum: u32) -> u32 {
    if EXPERIENCE_MOUNTS.contains(&mount_vnum) { EXPERIENCE_MOUNT_BONUS_PERCENT } else { 0 }
}

/// Whether the worn mount `item` walks beside its owner instead of carrying it.
pub fn walks_beside(item: &PlayerItem) -> bool {
    item.sockets[WALKS_BESIDE_SOCKET] == 1
}

/// An item that is put into the mount's cell is ridden, and one that leaves it is an ordinary item again.
pub(crate) fn forget_walking_beside(item: &mut PlayerItem, wear_slot: Slot) {
    if wear_slot == MOUNT_SLOT {
        item.sockets[WALKS_BESIDE_SOCKET] = 0;
    }
}

impl PlayerCharacter {
    /// The mob number of the animal that walks beside the character: that of the worn mount, or the one the wardrobe
    /// shows in its place.
    pub fn walking_mount_vnum(&self, tables: Option<&BootTables>) -> Option<u32> {
        let (item, tables) = (self.inventory.get(MOUNT_SLOT).filter(|item| walks_beside(item))?, tables?);
        let animal: i32 = equipment::worn_item_bonuses(item, tables.item(item.vnum)?, tables).into_iter().filter(|(point, _)| *point == POINT_MOUNT).map(|(_, value)| value).sum();
        u32::try_from(animal).ok().filter(|vnum| *vnum != 0).map(|own| self.mount_look.unwrap_or(own))
    }

    /// Gets off the mount, which stays worn and walks beside the character from now on. On foot nothing happens.
    pub fn dismount(&mut self, tables: Option<&BootTables>) -> ItemChange {
        if self.is_riding() { self.let_mount_walk(true, tables) } else { ItemChange::default() }
    }

    /// Gets on the mount that walks beside the character, else on the first one it carries (original `do_ride`: the horse
    /// that is there comes first). `None` when there is nothing to ride.
    pub fn ride_mount(&mut self, tables: Option<&BootTables>) -> Option<ItemChange> {
        if self.walking_mount_vnum(tables).is_some() { Some(self.let_mount_walk(false, tables)) } else { self.ride_carried_mount(tables) }
    }

    fn let_mount_walk(&mut self, walks: bool, tables: Option<&BootTables>) -> ItemChange {
        let Some(mut item) = self.inventory.take(MOUNT_SLOT) else { return ItemChange::default() };
        item.sockets[WALKS_BESIDE_SOCKET] = i32::from(walks);
        self.inventory.put(item.clone());
        let change = ItemChange { packets: vec![inventory::item_set_packet(&item, tables).to_wire_bytes()], saves: vec![item], ..ItemChange::default() };
        self.finish_equipment_change(change, tables)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/mounts.rs"]
mod tests;
