//! Chests a player opens with a double click (original `ITEM_GIFTBOX` in `CHARACTER::UseItemEx`,
//! `CHARACTER::GiveItemFromSpecialItemGroup`, `CSpecialItemGroup`, `ITEM_MANAGER::ReadSpecialDropItemFile`).
//!
//! `special_item_group.txt` says what a chest holds; the group has the vnum of the chest. A plain group gives one of
//! its rows, chosen by weight; a `pct` group rolls every row on its own. A row is an item, or `mob`: a monster that
//! comes out and attacks. [`TreasureChests`] reads and rolls the groups, [`open_chest`] opens a carried chest.
//!
//! Deliberate differences from the original:
//! - A row that names nothing the server knows is left out and reported (the original gave the whole file up).
//! - A `pct` group in which no roll succeeds counts as an empty chest, which stays; the original returned a value it
//!   had never set. (No group of today's file can come out empty.)

use std::collections::HashMap;

use hyunasf_protocol::generated::constants::{ITEM_GIFTBOX, LIMIT_LEVEL};

use crate::boot_tables::BootTables;
use crate::chat::{self, CHAT_TYPE_INFO, CHAT_TYPE_TALKING};
use crate::inventory::{ItemChange, Slot, WINDOW_INVENTORY};
use crate::item_ids::ItemIdAllocator;
use crate::player_character::PlayerCharacter;
use crate::text_blocks::{Block, blocks};

/// The file of the chests, next to the other group files.
pub const TREASURE_CHESTS_FILE_NAME: &str = "special_item_group.txt";
/// The original reads the rows `1`, `2`, ... up to the first number that is missing, at most so many.
const ROW_LIMIT: u32 = 999;
/// "Your level is too low to use this item."
const LEVEL_TOO_LOW_LINE: &str = "[LS;1013]";
/// "You got nothing."
const NOTHING_INSIDE_LINE: &str = "[LS;56]";
/// "A monster came out of the chest."
const MONSTER_INSIDE_LINE: &str = "[LS;1299]";
/// "You got <item>." and "You got <count> of <item>."
const ONE_ITEM_LINE_START: &[u8] = b"[LS;35;";
const SEVERAL_ITEMS_LINE_START: &[u8] = b"[LS;204;";

/// Something a chest may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reward {
    Item { vnum: u32, count: u32 },
    Monster { vnum: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// One of the rows; the value of a row is its weight.
    One,
    /// Every row on its own; the value of a row is its chance in percent (original type `pct`).
    EachByChance,
}

/// What one kind of chest holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChestGroup {
    pub choice: Choice,
    /// The rows and their values (see [`Choice`]).
    pub rows: Vec<(Reward, u32)>,
}

impl ChestGroup {
    /// What comes out this time (original `GetMultiIndex`).
    pub fn roll(&self, random: &mut fastrand::Rng) -> Vec<Reward> {
        match self.choice {
            Choice::EachByChance => self.rows.iter().filter(|(_, chance)| random.u32(1..=100) <= *chance).map(|(reward, _)| *reward).collect(),
            Choice::One => {
                let total: u32 = self.rows.iter().map(|(_, weight)| weight).sum();
                if total == 0 {
                    return Vec::new();
                }
                let mut left = random.u32(1..=total);
                let chosen = self.rows.iter().find(|(_, weight)| {
                    let is_chosen = left <= *weight;
                    left = left.saturating_sub(*weight);
                    is_chosen
                });
                chosen.map(|(reward, _)| *reward).into_iter().collect()
            }
        }
    }
}

/// The chests of `special_item_group.txt` by vnum.
#[derive(Debug, Default)]
pub struct TreasureChests {
    groups: HashMap<u32, ChestGroup>,
}

impl TreasureChests {
    /// Reads the file. `resolve_item` turns the item field of a row (a vnum or a name) into a vnum. The second result
    /// describes the rows that were left out. The groups of other types (`attr`, `quest`, `special`) are no chests.
    pub fn parse(text: &str, resolve_item: &dyn Fn(&str) -> Option<u32>) -> (Self, Vec<String>) {
        let mut chests = Self::default();
        let mut problems = Vec::new();
        for block in blocks(text) {
            let field_of = |key: &str| block.value_of(key).and_then(|fields| fields.first());
            let Some(vnum) = field_of("vnum").and_then(|field| field.parse().ok()) else {
                problems.push("a group without a vnum".to_string());
                continue;
            };
            let choice = match field_of("type").map(|kind| kind.to_lowercase()).as_deref() {
                Some("pct") => Choice::EachByChance,
                Some("attr" | "quest" | "special") => continue,
                _ => Choice::One,
            };
            let rows = rows_of(&block, vnum, resolve_item, &mut problems);
            // The first group of a vnum wins (original `emplace`).
            chests.groups.entry(vnum).or_insert(ChestGroup { choice, rows });
        }
        (chests, problems)
    }

    pub fn group(&self, chest_vnum: u32) -> Option<&ChestGroup> {
        self.groups.get(&chest_vnum)
    }

    pub fn len(&self) -> usize {
        self.groups.len()
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }
}

/// The number a field starts with; the original reads it with `strtol`, so a weight of `2.5` is 2.
fn whole_part(field: &str) -> Option<u32> {
    let digits = field.find(|character: char| !character.is_ascii_digit()).unwrap_or(field.len());
    field[..digits].parse().ok()
}

fn rows_of(block: &Block, group_vnum: u32, resolve_item: &dyn Fn(&str) -> Option<u32>, problems: &mut Vec<String>) -> Vec<(Reward, u32)> {
    let mut rows = Vec::new();
    for (number, fields) in (1..=ROW_LIMIT).map_while(|number| Some((number, block.value_of(&number.to_string())?))) {
        let number_at = |position: usize| fields.get(position).and_then(|field| whole_part(field));
        let (Some(name), Some(amount), Some(value)) = (fields.first(), number_at(1), number_at(2)) else {
            problems.push(format!("group {group_vnum}, row {number}: not readable"));
            continue;
        };
        let reward = match resolve_item(name) {
            Some(vnum) => Reward::Item { vnum, count: amount },
            None if name == "mob" => Reward::Monster { vnum: amount },
            None => {
                problems.push(format!("group {group_vnum}, row {number}: unknown content {name}"));
                continue;
            }
        };
        // A row without a chance does not count (original `AddItem`).
        if value > 0 {
            rows.push((reward, value));
        }
    }
    rows
}

/// What opening a chest did.
#[derive(Debug, Default)]
pub struct OpenedChest {
    pub change: ItemChange,
    /// Empty when the chest stayed closed.
    pub rewards: Vec<Reward>,
}

impl OpenedChest {
    pub fn monsters(&self) -> impl Iterator<Item = u32> + '_ {
        self.rewards.iter().filter_map(|reward| match reward {
            Reward::Monster { vnum } => Some(*vnum),
            Reward::Item { .. } => None,
        })
    }
}

/// Whether the carried item is a chest.
pub fn is_chest(character: &PlayerCharacter, slot: Slot, tables: &BootTables) -> bool {
    slot.0 == WINDOW_INVENTORY && character.inventory.get(slot).and_then(|item| tables.item(item.vnum)).is_some_and(|proto| u32::from(proto.kind) == ITEM_GIFTBOX)
}

/// Opens the chest at `slot`: its contents go to the character (to its feet when there is no room), the stack shrinks
/// by one. The monsters are left to the caller. As in the original the contents come first and the chest goes last.
pub fn open_chest(character: &mut PlayerCharacter, slot: Slot, chests: &TreasureChests, item_ids: &ItemIdAllocator, tables: &BootTables, random: &mut fastrand::Rng) -> OpenedChest {
    let Some(chest) = character.inventory.get(slot).cloned() else { return OpenedChest::default() };
    let Some(proto) = tables.item(chest.vnum) else { return OpenedChest::default() };
    if character.vitals.is_dead() {
        return OpenedChest::default();
    }
    if proto.limits.iter().any(|limit| u32::from(limit.kind) == LIMIT_LEVEL && i32::from(character.level_value()) < limit.value) {
        return OpenedChest { change: ItemChange { info_line: Some(LEVEL_TOO_LOW_LINE), ..ItemChange::default() }, ..OpenedChest::default() };
    }
    let empire = character.empire();
    let rewards = chests.group(chest.vnum).map(|group| group.roll(random)).unwrap_or_default();
    if rewards.is_empty() {
        let line = chat::chat_packet(CHAT_TYPE_TALKING, 0, empire, NOTHING_INSIDE_LINE);
        return OpenedChest { change: ItemChange { packets: vec![line], ..ItemChange::default() }, rewards };
    }
    let mut change = ItemChange::default();
    for reward in &rewards {
        if let Reward::Item { vnum, count } = reward {
            change.append(character.auto_give_item(*vnum, *count, item_ids, Some(tables)));
        }
    }
    // The contents may have joined the stack of the chest: what lies there now counts.
    let left = character.inventory.get(slot).map_or(0, |item| item.count.saturating_sub(1));
    change.append(character.set_item_count(slot.1, left, Some(tables)));
    change.packets.extend(rewards.iter().map(|reward| chat::chat_packet_bytes(CHAT_TYPE_INFO, 0, empire, &reward_line(reward, tables))));
    OpenedChest { change, rewards }
}

/// The line that tells the player about a reward.
fn reward_line(reward: &Reward, tables: &BootTables) -> Vec<u8> {
    match reward {
        Reward::Monster { .. } => MONSTER_INSIDE_LINE.as_bytes().to_vec(),
        Reward::Item { vnum, count } => {
            let name = tables.item(*vnum).map(|proto| proto.locale_name.as_bytes()).unwrap_or_default();
            match count {
                0 | 1 => [ONE_ITEM_LINE_START, name, b"]"].concat(),
                _ => [SEVERAL_ITEMS_LINE_START, name, format!(";{count}]").as_bytes()].concat(),
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/treasure_chests.rs"]
mod tests;
