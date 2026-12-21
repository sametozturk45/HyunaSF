//! Random base bonuses of items (`APPLY_RANDOM`; `docs/plans/apply-random.md`, AR2). Not in the original
//! Nidavelir2: the rules follow Owsap's server v6.2.6 (`item_apply_random_table.cpp`: `GetApplyRandom`,
//! `GetApplyRandomValue`; `item_manager.cpp`: the `APPLY_RANDOM` block of `CreateItem`; `item_attribute.cpp`:
//! `GetRandomApplyTable`; `item.cpp`: the `APPLY_RANDOM` branch of `ModifyPoints`).
//!
//! An item table row whose apply type is [`APPLY_RANDOM`] carries the number of a group of
//! `item_apply_random.txt` as its value. When such an item is made, every one of those applies rolls on its own: one
//! apply type of the group (all equally likely), one path of that type (all equally likely; path 2 is the better
//! row), and the value of that path at the item's refine level. The item keeps (type, value, path); refining keeps
//! the type and the path and reads the value at the new level, so a well rolled item stays well rolled.
//!
//! Everything here is pure: the table is text handed in, the generator comes from outside.
//!
//! The rolls travel with the item itself: `PlayerItem::apply_random` (db service, ground, refine) and the item
//! packets (`ItemSet`); the `item` table keeps them in nine columns (AR3 / AR4). [`rolled`] and [`set_rolled`] turn
//! the wire form into the [`RandomApplies`] the rules here work with and back.
//!
//! Deliberate differences from Owsap (see the plan, "Kurallar"):
//! - Paths are stored counted from 1 (the number in the file); 0 means "nothing rolled". Owsap stores the row index
//!   counted from 0, which leaves no value for "not rolled".
//! - The value after a refine is read at the level of the *new* item (its name's `+N`), not at the old item's level
//!   plus or minus one: the same number for every real refine chain, and right for chains that skip a level too.
//! - A broken table stops the service (unknown apply name, missing or extra column, a proto group that is not in the
//!   table); Owsap logged most of these and went on with empty groups.

use std::collections::BTreeMap;

use hyunasf_protocol::apply_types::APPLY_RANDOM;
use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem, PlayerItemApplyRandom};
use thiserror::Error;

use crate::refine::refine_level;

/// The file of the table, in the locale folder (`GROUP_DIR`).
pub const ITEM_APPLY_RANDOM_FILE_NAME: &str = "item_apply_random.txt";
/// Applies of one item table row (original `ITEM_APPLY_MAX_NUM`), so random applies per item.
pub const RANDOM_APPLY_SLOTS: usize = 3;
/// Refine levels a path has a value for: +0 .. +15 (Owsap `ITEM_REFINE_MAX_LEVEL`); higher levels read +15.
pub const REFINE_LEVELS: usize = 16;
/// Columns of a table line: group, apply type, path, then one value per refine level.
const COLUMNS: usize = 3 + REFINE_LEVELS;
/// Lines starting with this are comments.
const COMMENT_MARK: char = '#';

/// One rolled bonus of an item. All zero: nothing rolled (the item table row is not random, or the item was made
/// before rolling existed; those are not repaired, decision 4 of the plan).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RandomApply {
    /// The apply type (`APPLY_*`).
    pub kind: u8,
    pub value: i16,
    /// The path of the type that was rolled, counted from 1 as in the file.
    pub path: u8,
}

impl RandomApply {
    pub fn is_rolled(&self) -> bool {
        self.kind != 0
    }
}

/// The rolled bonuses of one item, one per apply of its item table row (only the `APPLY_RANDOM` ones are filled).
pub type RandomApplies = [RandomApply; RANDOM_APPLY_SLOTS];

impl From<&PlayerItemApplyRandom> for RandomApply {
    fn from(wire: &PlayerItemApplyRandom) -> Self {
        Self { kind: wire.kind, value: wire.value, path: wire.path }
    }
}

impl From<RandomApply> for PlayerItemApplyRandom {
    fn from(apply: RandomApply) -> Self {
        Self { kind: apply.kind, value: apply.value, path: apply.path }
    }
}

/// What `item` rolled (all empty for an item that rolled nothing).
pub fn rolled(item: &PlayerItem) -> RandomApplies {
    std::array::from_fn(|slot| RandomApply::from(&item.apply_random[slot]))
}

/// Writes what `item` rolled into the item (so it goes to the db service and into the item packets with it).
pub fn set_rolled(item: &mut PlayerItem, applies: &RandomApplies) {
    item.apply_random = applies.map(PlayerItemApplyRandom::from);
}

/// Why the table cannot be used. Any of these stops the service with this message.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ItemApplyRandomError {
    #[error("{ITEM_APPLY_RANDOM_FILE_NAME}: line {line}: {found} columns, expected {COLUMNS} (group, apply type, path, +0 .. +15)")]
    ColumnCount { line: usize, found: usize },
    #[error("{ITEM_APPLY_RANDOM_FILE_NAME}: line {line}: unknown apply type `{name}`")]
    UnknownApplyType { line: usize, name: String },
    #[error("{ITEM_APPLY_RANDOM_FILE_NAME}: line {line}: column {column}: `{text}` is not a number in range")]
    InvalidNumber { line: usize, column: usize, text: String },
    #[error("{ITEM_APPLY_RANDOM_FILE_NAME}: line {line}: path {path} of {name} in group {group} should be path {expected} (paths count up from 1)")]
    PathOrder { line: usize, group: u32, name: String, path: u8, expected: u8 },
    #[error("{ITEM_APPLY_RANDOM_FILE_NAME}: the file has no groups")]
    Empty,
    #[error("item {vnum} rolls from group {group}, which {ITEM_APPLY_RANDOM_FILE_NAME} does not have")]
    MissingGroup { vnum: u32, group: i32 },
}

/// One apply type of a group with its paths (the values at +0 .. +15), in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
struct GroupType {
    kind: u8,
    paths: Vec<[i16; REFINE_LEVELS]>,
}

/// `item_apply_random.txt`: the groups by number (original `CApplyRandomTable`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemApplyRandomTable {
    groups: BTreeMap<u32, Vec<GroupType>>,
}

impl ItemApplyRandomTable {
    /// Reads the table. Lines are tab separated: group, apply type name, path, the values at +0 .. +15. Empty lines
    /// and lines starting with `#` are skipped. Paths of a type count up from 1 in file order.
    pub fn parse(text: &str) -> Result<Self, ItemApplyRandomError> {
        let mut groups: BTreeMap<u32, Vec<GroupType>> = BTreeMap::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let content = raw.trim_end_matches('\r');
            if content.trim().is_empty() || content.trim_start().starts_with(COMMENT_MARK) {
                continue;
            }
            let fields: Vec<&str> = content.split('\t').map(str::trim).collect();
            if fields.len() != COLUMNS {
                return Err(ItemApplyRandomError::ColumnCount { line, found: fields.len() });
            }
            let number = |column: usize| -> Result<i64, ItemApplyRandomError> {
                fields[column].parse::<i64>().map_err(|_| ItemApplyRandomError::InvalidNumber { line, column: column + 1, text: fields[column].to_string() })
            };
            let in_range = |column: usize, value: i64, range: std::ops::RangeInclusive<i64>| -> Result<i64, ItemApplyRandomError> {
                if range.contains(&value) { Ok(value) } else { Err(ItemApplyRandomError::InvalidNumber { line, column: column + 1, text: fields[column].to_string() }) }
            };
            let group = in_range(0, number(0)?, 1..=i64::from(u32::MAX))? as u32;
            let name = fields[1];
            let kind = match hyunasf_proto::item_proto::apply_type_value(name) {
                value @ 1..=255 => value as u8,
                _ => return Err(ItemApplyRandomError::UnknownApplyType { line, name: name.to_string() }),
            };
            let path = in_range(2, number(2)?, 1..=i64::from(u8::MAX))? as u8;
            let mut values = [0i16; REFINE_LEVELS];
            for (level, value) in values.iter_mut().enumerate() {
                let column = 3 + level;
                *value = in_range(column, number(column)?, i64::from(i16::MIN)..=i64::from(i16::MAX))? as i16;
            }

            let types = groups.entry(group).or_default();
            let position = match types.iter().position(|known| known.kind == kind) {
                Some(position) => position,
                None => {
                    types.push(GroupType { kind, paths: Vec::new() });
                    types.len() - 1
                }
            };
            let paths = &mut types[position].paths;
            let expected = paths.len() + 1;
            if usize::from(path) != expected {
                return Err(ItemApplyRandomError::PathOrder { line, group, name: name.to_string(), path, expected: expected.min(255) as u8 });
            }
            paths.push(values);
        }
        if groups.is_empty() {
            return Err(ItemApplyRandomError::Empty);
        }
        Ok(Self { groups })
    }

    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Every item whose table row rolls from a group must find the group here (checked when the item table
    /// arrives); the first item that does not is the error.
    pub fn check_items<'a>(&self, items: impl IntoIterator<Item = &'a ItemTable>) -> Result<(), ItemApplyRandomError> {
        let mut items: Vec<&ItemTable> = items.into_iter().collect();
        items.sort_by_key(|item| item.vnum);
        for item in items {
            for apply in item.applies.iter().filter(|apply| u32::from(apply.kind) == APPLY_RANDOM) {
                if u32::try_from(apply.value).ok().and_then(|group| self.groups.get(&group)).is_none() {
                    return Err(ItemApplyRandomError::MissingGroup { vnum: item.vnum, group: apply.value });
                }
            }
        }
        Ok(())
    }

    /// Original `GetApplyRandom`: a type of the group, a path of the type, the path's value at `level` (above +15
    /// reads +15). `None` for a group the table does not have.
    pub fn roll(&self, group: u32, level: i32, random: &mut fastrand::Rng) -> Option<RandomApply> {
        let types = self.groups.get(&group).filter(|types| !types.is_empty())?;
        let chosen = &types[random.usize(..types.len())];
        let path_index = random.usize(..chosen.paths.len());
        Some(RandomApply { kind: chosen.kind, value: chosen.paths[path_index][level_index(level)], path: (path_index + 1) as u8 })
    }

    /// Original `GetApplyRandomValue`: the value of `kind`'s `path` in `group` at `level`. `None` when the group has
    /// no such type or path.
    pub fn value(&self, group: u32, kind: u8, path: u8, level: i32) -> Option<i16> {
        let paths = &self.groups.get(&group)?.iter().find(|known| known.kind == kind)?.paths;
        let values = paths.get(usize::from(path).checked_sub(1)?)?;
        Some(values[level_index(level)])
    }

    /// The bonuses a brand-new item of `proto` rolls (original `CreateItem`, the `APPLY_RANDOM` block): every
    /// `APPLY_RANDOM` apply of the row on its own, at the item's refine level. The other slots stay empty.
    pub fn roll_item(&self, proto: &ItemTable, random: &mut fastrand::Rng) -> RandomApplies {
        let level = refine_level(proto);
        let mut rolled = RandomApplies::default();
        for (slot, apply) in rolled.iter_mut().zip(&proto.applies) {
            // A negative group cannot be in the table ([`Self::check_items`] refuses it before items are made).
            if u32::from(apply.kind) == APPLY_RANDOM
                && let Ok(group) = u32::try_from(apply.value)
            {
                *slot = self.roll(group, level, random).unwrap_or_default();
            }
        }
        rolled
    }

    /// What the bonuses of an item become when it turns into `next` (a refine, or a failed scroll refine sending it
    /// a grade back; original `GetRandomApplyTable(GET_NEXT / GET_PREVIOUS)`): every rolled bonus keeps its type and
    /// path and takes the value at `next`'s refine level. A slot of `next` that is not random, or a bonus never
    /// rolled, stays empty; a type or path the group of `next` does not have keeps its type and path with value 0
    /// (like Owsap). Also the preview of the refine window (rule 3 of the plan).
    pub fn carry_over(&self, rolled: &RandomApplies, next: &ItemTable) -> RandomApplies {
        let level = refine_level(next);
        let mut carried = RandomApplies::default();
        for ((slot, apply), old) in carried.iter_mut().zip(&next.applies).zip(rolled) {
            if u32::from(apply.kind) != APPLY_RANDOM || !old.is_rolled() {
                continue;
            }
            let value = u32::try_from(apply.value).ok().and_then(|group| self.value(group, old.kind, old.path, level)).unwrap_or(0);
            *slot = RandomApply { kind: old.kind, value, path: old.path };
        }
        carried
    }
}

/// The column of a refine level: below 0 reads +0, above +15 reads +15 (Owsap clamps the same way).
fn level_index(level: i32) -> usize {
    level.clamp(0, REFINE_LEVELS as i32 - 1) as usize
}

/// The applies an item really gives, as (apply type, value) per slot of its table row: the row's own, except that
/// an `APPLY_RANDOM` slot gives what this item rolled there (nothing when it rolled nothing). Original `ModifyPoints`:
/// the group number of the row is never a bonus by itself.
pub fn effective_applies(proto: &ItemTable, rolled: &RandomApplies) -> [(u8, i32); RANDOM_APPLY_SLOTS] {
    let mut applies = [(0u8, 0i32); RANDOM_APPLY_SLOTS];
    for ((effective, apply), random) in applies.iter_mut().zip(&proto.applies).zip(rolled) {
        *effective = if u32::from(apply.kind) == APPLY_RANDOM { (random.kind, i32::from(random.value)) } else { (apply.kind, apply.value) };
    }
    applies
}

#[cfg(test)]
#[path = "../../../tests/unit/game/item_apply_random.rs"]
mod tests;
