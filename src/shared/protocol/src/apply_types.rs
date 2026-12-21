//! Item apply types (`APPLY_*`) this project adds to the original list of Nidavelir2.
//!
//! The original server knows the apply types 0..=118 (`EApplyTypes` in `length.h`; generated into
//! [`crate::generated::constants`], their names in `hyunasf_proto::tables::ITEM_APPLY_TYPE_NAMES`). The random base
//! bonuses of the serpent and Yohara items (`docs/plans/apply-random.md`) need seven more. They take the numbers
//! Owsap's server gives them (v6.2.6, `EApplyTypes`; decision 7 of the plan, user, 2026-12-21): Owsap's list is the
//! same as ours up to 118, so an item or a table written for that server means the same here. The numbers between
//! 119 and 213 and between 215 and 238 stay unnamed until a system that uses them is ported (with Owsap's number).
//!
//! This is a hand-written module next to the generated ones on purpose: the original headers the generator reads do
//! not have these values.

/// Strong against metin stones (percent added to hits on a metin stone; Owsap `APPLY_ATTBONUS_STONE`).
pub const APPLY_ATTBONUS_STONE: u32 = 214;
/// SungMa will of the Yohara continent: strength, health, movement, immunity (Owsap `APPLY_SUNGMA_*`). The points
/// are kept; what the Yohara maps do with them comes with the SungMa system (AR6 of the plan).
pub const APPLY_SUNGMA_STR: u32 = 239;
pub const APPLY_SUNGMA_HP: u32 = 240;
pub const APPLY_SUNGMA_MOVE: u32 = 241;
pub const APPLY_SUNGMA_IMMUNE: u32 = 242;
/// Precision (Owsap `APPLY_HIT_PCT`): on a Yohara map that asks for more than the character has, hits may miss.
pub const APPLY_HIT_PCT: u32 = 243;
/// The apply of an item table row whose bonus is rolled when the item is made: the row's value is the number of a
/// group of `item_apply_random.txt` (Owsap `APPLY_RANDOM`). It gives nothing by itself.
pub const APPLY_RANDOM: u32 = 244;

/// The added apply types with the names the data files use, in number order.
pub const APPLY_TYPE_EXTENSIONS: [(u32, &str); 7] = [
    (APPLY_ATTBONUS_STONE, "APPLY_ATTBONUS_STONE"),
    (APPLY_SUNGMA_STR, "APPLY_SUNGMA_STR"),
    (APPLY_SUNGMA_HP, "APPLY_SUNGMA_HP"),
    (APPLY_SUNGMA_MOVE, "APPLY_SUNGMA_MOVE"),
    (APPLY_SUNGMA_IMMUNE, "APPLY_SUNGMA_IMMUNE"),
    (APPLY_HIT_PCT, "APPLY_HIT_PCT"),
    (APPLY_RANDOM, "APPLY_RANDOM"),
];

/// The number of an added apply type, by its name (`APPLY_RANDOM` -> 244); `None` for any other name.
pub fn extension_by_name(name: &str) -> Option<u32> {
    APPLY_TYPE_EXTENSIONS.iter().find(|(_, known)| *known == name).map(|(value, _)| *value)
}

/// The name of an added apply type, by its number; `None` for any other number.
pub fn extension_name(value: u32) -> Option<&'static str> {
    APPLY_TYPE_EXTENSIONS.iter().find(|(known, _)| *known == value).map(|(_, name)| *name)
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/apply_types.rs"]
mod tests;
