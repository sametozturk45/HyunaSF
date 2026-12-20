//! Jewel sockets of accessories (original "accessory refine", `ACCESSORY_REFINE` in `item.cpp` / `char_item.cpp`):
//! bracelets, necklaces, earrings and belts have up to three jewel sockets. A diamond (`USE_ADD_ACCESSORY_SOCKET`)
//! opens one more, a jewel of the right ore (`USE_PUT_INTO_ACCESSORY_SOCKET`, for belts `USE_PUT_INTO_BELT_SOCKET`)
//! fills the next open one by chance. Every filled socket makes the accessory's own bonuses stronger (original
//! `ModifyPoints`: `aiAccessorySocketEffectivePct`).
//!
//! An accessory uses its first three sockets for this, not for stones: socket 0 is how many jewels are in, socket 1
//! how many sockets are open, socket 2 how many seconds of wearing are left until a jewel wears off (original
//! `GetAccessorySocketGrade`, `GetAccessorySocketMaxGrade`, `GetAccessorySocketDownGradeTime`).
//!
//! Jewels wear off while the accessory is worn: after 24, 12 or 6 hours of wearing (with 1, 2 or 3 jewels in) one is
//! gone ([`wear_down`]).
//!
//! The rules here are pure; the caller hands in the tables, the random generator and the time worn.

use hyunasf_protocol::generated::constants::{ARMOR_EAR, ARMOR_NECK, ARMOR_WRIST, ITEM_ARMOR, ITEM_BELT, ITEM_RING, ITEM_USE, USE_ADD_ACCESSORY_SOCKET, USE_PUT_INTO_ACCESSORY_SOCKET, USE_PUT_INTO_BELT_SOCKET};
use hyunasf_protocol::generated::tables::ItemTable;

/// How many jewel sockets an accessory can have (original `ITEM_ACCESSORY_SOCKET_MAX_NUM`).
pub const ACCESSORY_SOCKET_MAX_NUM: usize = 3;
/// The socket that counts the jewels in.
pub const GRADE_SOCKET: usize = 0;
/// The socket that counts the open sockets.
pub const MAX_GRADE_SOCKET: usize = 1;
/// The socket with the seconds of wearing left until a jewel wears off.
pub const DOWNGRADE_TIME_SOCKET: usize = 2;

/// How much stronger the accessory's bonuses are with 0, 1, 2, 3 jewels, in percent (original
/// `aiAccessorySocketEffectivePct`); a bonus grows at least by the number of jewels.
pub const EFFECTIVE_PERCENTS: [i32; ACCESSORY_SOCKET_MAX_NUM + 1] = [0, 10, 20, 40];
/// Seconds of wearing a jewel lasts when there are 1, 2, 3 of them (original `aiAccessorySocketDegradeTime`).
pub const DEGRADE_SECONDS: [i32; ACCESSORY_SOCKET_MAX_NUM + 1] = [0, 3600 * 24, 3600 * 12, 3600 * 6];
/// Out of a hundred, how often a jewel goes in when 0, 1, 2 are in already (original `aiAccessorySocketPutPct`).
pub const PUT_PERCENTS: [u32; ACCESSORY_SOCKET_MAX_NUM + 1] = [90, 80, 70, 0];

/// The first ore jewel; the ores follow in the order of the accessory kinds (original `50623 + type`).
const FIRST_ORE_JEWEL_VNUM: u32 = 50623;
/// Where the vnums of bracelets, necklaces and earrings start (original `CanPutInto`).
const WRIST_VNUM_BASE: u32 = 14000;
const NECK_VNUM_BASE: u32 = 16000;
const EAR_VNUM_BASE: u32 = 17000;
/// Accessory kinds come in blocks of 20 vnums; there are twelve kinds in the first part of the table.
const VNUMS_PER_KIND: u32 = 20;
const FIRST_PART_KINDS: u32 = 11;
/// Where the second part of the table starts over at kind 0 (original `(vnum - 170) / 20`).
const SECOND_PART_OFFSET: u32 = 170;
/// Two necklace blocks that take another ore than their place says (original vnum checks).
const NECKLACES_FOR_JEWEL_50625: std::ops::RangeInclusive<u32> = 16210..=16219;
const NECKLACES_FOR_JEWEL_50626: std::ops::RangeInclusive<u32> = 16230..=16239;

/// The newer accessories with their own jewel: (jewel, bracelet, necklace, earring), every accessory vnum rounded
/// down to its block of ten (original `JewelAccessoryInfo`).
const JEWEL_ACCESSORIES: [(u32, u32, u32, u32); 6] =
    [(50634, 14420, 16220, 17220), (50635, 14500, 16500, 17500), (50636, 14520, 16520, 17520), (50637, 14540, 16540, 17540), (50638, 14560, 16560, 17560), (50639, 14570, 16570, 17570)];

/// "The socket was added." / "The socket was not added."
pub const SOCKET_ADDED_LINE: &str = "[LS;406]";
pub const SOCKET_NOT_ADDED_LINE: &str = "[LS;407]";
/// "No more sockets can be added to this item."
pub const NO_MORE_SOCKETS_LINE: &str = "[LS;408]";
/// "No socket can be added to this item."
pub const NO_SOCKETS_HERE_LINE: &str = "[LS;409]";
/// "The jewel went in." / "The jewel did not go in."
pub const JEWEL_SET_LINE: &str = "[LS;410]";
pub const JEWEL_LOST_LINE: &str = "[LS;411]";
/// "Add a socket first, with a diamond."
pub const ADD_SOCKET_FIRST_LINE: &str = "[LS;412]";
/// "This item has no free jewel socket." and "Add a socket with a diamond to use it."
pub const NO_FREE_SOCKET_LINE: &str = "[LS;413]";
pub const USE_A_DIAMOND_LINE: &str = "[LS;415]";
/// "No more jewels fit into this item."
pub const FULL_LINE: &str = "[LS;416]";
/// "These items do not go together."
pub const DO_NOT_FIT_LINE: &str = "[LS;417]";

/// Original `IsAccessoryForSocket`: bracelets, necklaces, earrings and belts.
pub fn is_accessory_for_socket(proto: &ItemTable) -> bool {
    let sub_type = u32::from(proto.sub_type);
    (u32::from(proto.kind) == ITEM_ARMOR && matches!(sub_type, ARMOR_WRIST | ARMOR_NECK | ARMOR_EAR)) || u32::from(proto.kind) == ITEM_BELT
}

/// Jewels in (`socket 0`), never more than the sockets an accessory can have.
pub fn grade(sockets: &[i32; 6]) -> usize {
    usize::try_from(sockets[GRADE_SOCKET]).unwrap_or(0).min(ACCESSORY_SOCKET_MAX_NUM)
}

/// Open sockets (`socket 1`).
pub fn max_grade(sockets: &[i32; 6]) -> usize {
    usize::try_from(sockets[MAX_GRADE_SOCKET]).unwrap_or(0).min(ACCESSORY_SOCKET_MAX_NUM)
}

/// Original `SetAccessorySocketGrade`: the jewels in, at most the open sockets; the time until one wears off starts
/// over at the time for that many jewels.
pub fn set_grade(sockets: &mut [i32; 6], grade: usize) {
    let grade = grade.min(max_grade(sockets));
    sockets[GRADE_SOCKET] = grade as i32;
    sockets[DOWNGRADE_TIME_SOCKET] = DEGRADE_SECONDS[grade];
}

/// How often a worn accessory's jewels wear (original `accessory_socket_expire_event`: every 60 seconds).
pub const WEAR_DOWN_INTERVAL_SECONDS: i32 = 60;
/// "A jewel of %s wore off." (the item's name and `]` follow).
pub const JEWEL_WORN_OFF_LINE_START: &[u8] = b"[LS;471;";

/// Original `accessory_socket_expire_event` + `AccessorySocketDegrade`: a worn accessory with jewels in was worn for
/// `seconds` more. When its time is up one jewel wears off and the next one's time starts at its full length. The
/// original divided that length by 60 on a test server; here it is always the full length (user decision,
/// 2026-12-20). Returns the sockets afterwards and whether a jewel wore off.
pub fn wear_down(mut sockets: [i32; 6], seconds: i32) -> ([i32; 6], bool) {
    let jewels = grade(&sockets);
    if jewels == 0 || max_grade(&sockets) == 0 {
        return (sockets, false);
    }
    let left = sockets[DOWNGRADE_TIME_SOCKET].saturating_sub(seconds);
    if left <= 1 {
        set_grade(&mut sockets, jewels - 1);
        return (sockets, true);
    }
    sockets[DOWNGRADE_TIME_SOCKET] = left;
    (sockets, false)
}

/// One of the accessory's own bonuses with its jewels (original `ModifyPoints`: `value += MAX(grade, value * pct /
/// 100)`).
pub fn boosted_bonus(value: i32, grade: usize) -> i32 {
    if grade == 0 {
        return value;
    }
    let grade = grade.min(ACCESSORY_SOCKET_MAX_NUM);
    value + (grade as i32).max(value * EFFECTIVE_PERCENTS[grade] / 100)
}

/// Original `CanPutInto`: does this jewel go into that accessory? A belt takes only the belt jewel, a ring nothing.
/// Bracelets, necklaces and earrings take the ore of their kind: the newer ones their own jewel (see
/// [`JEWEL_ACCESSORIES`]), the older ones the ore their vnum block says.
pub fn can_put_into(jewel: &ItemTable, accessory: &ItemTable) -> bool {
    match u32::from(accessory.kind) {
        ITEM_BELT => return u32::from(jewel.sub_type) == USE_PUT_INTO_BELT_SOCKET,
        ITEM_RING => return false,
        ITEM_ARMOR => {}
        _ => return false,
    }
    let sub_type = u32::from(accessory.sub_type);
    let block = accessory.vnum / 10 * 10;
    for (own_jewel, wrist, neck, ear) in JEWEL_ACCESSORIES {
        let own_block = match sub_type {
            ARMOR_WRIST => wrist,
            ARMOR_NECK => neck,
            ARMOR_EAR => ear,
            _ => continue,
        };
        if own_block == block {
            return own_jewel == jewel.vnum;
        }
    }
    let base = match sub_type {
        ARMOR_WRIST => WRIST_VNUM_BASE,
        ARMOR_NECK => NECK_VNUM_BASE,
        ARMOR_EAR => EAR_VNUM_BASE,
        _ => return false,
    };
    // Unsigned as in the original: a vnum below the base wraps around and matches no ore.
    let offset = accessory.vnum.wrapping_sub(base);
    let kind = offset / VNUMS_PER_KIND;
    if kind > FIRST_PART_KINDS {
        let kind = offset.wrapping_sub(SECOND_PART_OFFSET) / VNUMS_PER_KIND;
        return FIRST_ORE_JEWEL_VNUM.wrapping_add(kind) == jewel.vnum;
    }
    if NECKLACES_FOR_JEWEL_50625.contains(&accessory.vnum) {
        return jewel.vnum == 50625;
    }
    if NECKLACES_FOR_JEWEL_50626.contains(&accessory.vnum) {
        return jewel.vnum == 50626;
    }
    FIRST_ORE_JEWEL_VNUM + kind == jewel.vnum
}

/// The accessory scrolls (`ITEM_USE` with one of these sub types).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessoryScroll {
    /// `USE_ADD_ACCESSORY_SOCKET` (diamond): one more socket.
    AddSocket,
    /// `USE_PUT_INTO_ACCESSORY_SOCKET`, `USE_PUT_INTO_BELT_SOCKET`: a jewel into the next open socket.
    PutJewel,
}

/// Which accessory scroll an item is, if any.
pub fn accessory_scroll(proto: &ItemTable) -> Option<AccessoryScroll> {
    if u32::from(proto.kind) != ITEM_USE {
        return None;
    }
    match u32::from(proto.sub_type) {
        USE_ADD_ACCESSORY_SOCKET => Some(AccessoryScroll::AddSocket),
        USE_PUT_INTO_ACCESSORY_SOCKET | USE_PUT_INTO_BELT_SOCKET => Some(AccessoryScroll::PutJewel),
        _ => None,
    }
}

/// Whether the scroll works on a worn accessory (original `IsSkipEquipItems`): the diamond and the ore jewels do,
/// the belt jewel does not.
pub fn works_on_worn_items(scroll: &ItemTable) -> bool {
    matches!(u32::from(scroll.sub_type), USE_ADD_ACCESSORY_SOCKET | USE_PUT_INTO_ACCESSORY_SOCKET)
}

/// What an accessory scroll did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessoryOutcome {
    /// The lines for the chat window, in order.
    pub lines: Vec<&'static str>,
    /// The accessory's sockets afterwards.
    pub sockets: [i32; 6],
    /// One scroll is used up.
    pub used_up: bool,
}

impl AccessoryOutcome {
    fn refused(lines: Vec<&'static str>, sockets: [i32; 6]) -> Self {
        Self { lines, sockets, used_up: false }
    }
}

/// Original `UseItemEx` for an accessory scroll on `target` (with its sockets `sockets`).
pub fn use_scroll(kind: AccessoryScroll, scroll: &ItemTable, target: &ItemTable, sockets: [i32; 6], random: &mut fastrand::Rng) -> AccessoryOutcome {
    match kind {
        AccessoryScroll::AddSocket => add_socket(target, sockets),
        AccessoryScroll::PutJewel => put_jewel(scroll, target, sockets, random),
    }
}

/// The diamond: always works while fewer than three sockets are open (`ENABLE_ADDSTONE_FAILURE` is off, so the
/// "not added" line never comes).
fn add_socket(target: &ItemTable, mut sockets: [i32; 6]) -> AccessoryOutcome {
    if !is_accessory_for_socket(target) {
        return AccessoryOutcome::refused(vec![NO_SOCKETS_HERE_LINE], sockets);
    }
    let open = max_grade(&sockets);
    if open >= ACCESSORY_SOCKET_MAX_NUM {
        return AccessoryOutcome::refused(vec![NO_MORE_SOCKETS_LINE], sockets);
    }
    sockets[MAX_GRADE_SOCKET] = (open + 1) as i32;
    AccessoryOutcome { lines: vec![SOCKET_ADDED_LINE], sockets, used_up: true }
}

/// A jewel: goes in by chance (fewer jewels in, better chance); it is used up either way.
fn put_jewel(scroll: &ItemTable, target: &ItemTable, mut sockets: [i32; 6], random: &mut fastrand::Rng) -> AccessoryOutcome {
    if !is_accessory_for_socket(target) || !can_put_into(scroll, target) {
        return AccessoryOutcome::refused(vec![DO_NOT_FIT_LINE], sockets);
    }
    let (jewels, open) = (grade(&sockets), max_grade(&sockets));
    if jewels >= open {
        let lines = match open {
            0 => vec![ADD_SOCKET_FIRST_LINE],
            open if open < ACCESSORY_SOCKET_MAX_NUM => vec![NO_FREE_SOCKET_LINE, USE_A_DIAMOND_LINE],
            _ => vec![FULL_LINE],
        };
        return AccessoryOutcome::refused(lines, sockets);
    }
    let line = if random.u32(1..=100) <= PUT_PERCENTS[jewels] {
        set_grade(&mut sockets, jewels + 1);
        JEWEL_SET_LINE
    } else {
        JEWEL_LOST_LINE
    };
    AccessoryOutcome { lines: vec![line], sockets, used_up: true }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/accessory_sockets.rs"]
mod tests;
