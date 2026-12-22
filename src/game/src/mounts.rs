//! Riding a mount: the rules that change while a character sits on one (original `CHARACTER::MountVnum`,
//! `IsRiding`, `CanUseHorseSkill`, `CItem::IsNewMountItem`, `g_alNoWarpMountMaps`, the mount part of
//! `NEW_GET_EXP`).
//!
//! Every mount of this version is a costume (`ENABLE_MOUNT_COSTUME_EX_SYSTEM`): the item is worn in a cell of its own
//! and its `APPLY_MOUNT` bonus names the animal (`POINT_MOUNT`, a mob number). A character rides exactly as long as
//! something it wears or feels gives that point, so nothing about riding is stored; death does not end it either
//! (`DISABLE_STOP_RIDING_WHEN_DIE`).
//!
//! Not here yet: the horse of the stable (`char_horse.cpp`, `horse_rider.cpp`), which is summoned, fed and ridden by
//! commands and quests of its own.
//!
//! Pure logic only: the character says what it rides, the connection and the commands ask here what follows.

use hyunasf_protocol::generated::constants::{COSTUME_MOUNT, ITEM_COSTUME};
use hyunasf_protocol::generated::tables::ItemTable;

/// Locale strings the client expands itself; the original sent exactly these.
/// "Call your horse first": `/ride` found nothing to ride.
pub const LOCALE_NOTHING_TO_RIDE: &str = "[LS;501]";
/// "You cannot warp to this map on a mount."
pub const LOCALE_MAP_CLOSED_TO_MOUNTS: &str = "[LS;4257]";
/// "You cannot ride in a wedding dress or a tuxedo." The original has this line for the horse; its line for putting the
/// clothes on while riding is broken in the source, and this one says the same.
pub const LOCALE_NO_WEDDING_CLOTHES: &str = "[LS;883]";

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

#[cfg(test)]
#[path = "../../../tests/unit/game/mounts.rs"]
mod tests;
