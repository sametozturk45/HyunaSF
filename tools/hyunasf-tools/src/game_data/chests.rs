//! What every chest holds, with the chance a player sees. The rules are the Rust server's
//! (`hyunasf_game_service::treasure_chests`): `TreasureChests::parse` reads `special_item_group.txt`,
//! `ChestGroup::roll` opens a chest. This module turns the values of the server's rows into percentages; a test opens
//! the server's own chests to check that they agree.
//!
//! | server choice         | rule                                              | shown                         |
//! |-----------------------|---------------------------------------------------|-------------------------------|
//! | `Choice::One`         | one row comes out, the value is its weight        | `value / sum of the values`   |
//! | `Choice::EachByChance`| every row on its own, the value is a percentage   | the value (at most 100)       |
//!
//! A group is a chest only when the item with its number is one: some old groups carry the number of an armor or a
//! book by accident. The server opens `ITEM_GIFTBOX` items; boxes that need a key (`ITEM_TREASURE_BOX`) are read from
//! the same file but the server does not open them yet, which [`Chest::is_opened_by_server`] says.

use std::collections::BTreeMap;

use hyunasf_game_service::treasure_chests::{ChestGroup, Choice, Reward, TreasureChests};
use hyunasf_protocol::generated::constants::{ITEM_GIFTBOX, ITEM_TREASURE_BOX};
use serde::Serialize;

use super::catalog::ItemCatalog;

/// How the rows of a chest are chosen (the server's [`Choice`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChestChoice {
    /// Exactly one of the rows comes out.
    OneRow,
    /// Every row is rolled on its own.
    EachRow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChestContentKind {
    Item,
    /// A monster comes out and attacks.
    Monster,
}

/// One row of a chest.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChestRow {
    pub kind: ChestContentKind,
    /// The item or the monster.
    pub vnum: u32,
    pub count: u32,
    /// The value the server read: a weight or a percentage (see [`ChestChoice`]).
    pub server_value: u32,
    /// Chance per opened chest in percent (0 ..= 100).
    pub chance_percent: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Chest {
    pub vnum: u32,
    pub choice: ChestChoice,
    /// `false`: a box that needs a key, which the server does not open yet.
    pub is_opened_by_server: bool,
    pub rows: Vec<ChestRow>,
}

impl Chest {
    fn new(vnum: u32, group: &ChestGroup, is_opened_by_server: bool) -> Self {
        let total: f64 = group.rows.iter().map(|(_, value)| f64::from(*value)).sum();
        let rows = group.rows.iter().map(|(reward, value)| {
            let (kind, vnum, count) = match *reward {
                Reward::Item { vnum, count } => (ChestContentKind::Item, vnum, count),
                Reward::Monster { vnum } => (ChestContentKind::Monster, vnum, 1),
            };
            // The server leaves rows of value 0 out, so a group with a row has a total above 0.
            let chance_percent = match group.choice {
                Choice::One => f64::from(*value) / total * 100.0,
                Choice::EachByChance => f64::from(*value).min(100.0),
            };
            ChestRow { kind, vnum, count, server_value: *value, chance_percent }
        });
        let choice = match group.choice {
            Choice::One => ChestChoice::OneRow,
            Choice::EachByChance => ChestChoice::EachRow,
        };
        Self { vnum, choice, is_opened_by_server, rows: rows.collect() }
    }
}

/// The chests by vnum and by what they hold.
#[derive(Debug, Clone, Default)]
pub struct ChestIndex {
    chests: BTreeMap<u32, Chest>,
    /// Canonical item vnum -> (chest vnum, position of the row).
    rows_by_item: BTreeMap<u32, Vec<(u32, usize)>>,
    /// The rows the server leaves out, in its words.
    pub skipped_rows: Vec<String>,
}

impl ChestIndex {
    /// Reads `special_item_group.txt` with the server's reader. `resolve_item` turns the item field of a row (a vnum or
    /// a name) into a vnum.
    pub fn parse(text: &str, resolve_item: &dyn Fn(&str) -> Option<u32>, items: &ItemCatalog) -> Self {
        let (groups, skipped_rows) = TreasureChests::parse(text, resolve_item);
        let mut index = Self { skipped_rows, ..Self::default() };
        for facts in items.iter() {
            let is_opened_by_server = match u32::from(facts.item_type) {
                ITEM_GIFTBOX => true,
                ITEM_TREASURE_BOX => false,
                _ => continue,
            };
            for vnum in facts.vnum..=facts.range_end {
                if let Some(group) = groups.group(vnum) {
                    index.add(Chest::new(vnum, group, is_opened_by_server), items);
                }
            }
        }
        index
    }

    fn add(&mut self, chest: Chest, items: &ItemCatalog) {
        for (position, row) in chest.rows.iter().enumerate().filter(|(_, row)| row.kind == ChestContentKind::Item) {
            self.rows_by_item.entry(items.canonical_vnum(row.vnum)).or_default().push((chest.vnum, position));
        }
        self.chests.insert(chest.vnum, chest);
    }

    pub fn len(&self) -> usize {
        self.chests.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chests.is_empty()
    }

    pub fn get(&self, chest_vnum: u32) -> Option<&Chest> {
        self.chests.get(&chest_vnum)
    }

    /// Every chest, by vnum.
    pub fn iter(&self) -> impl Iterator<Item = &Chest> {
        self.chests.values()
    }

    /// The rows that give the item, with their chest. `canonical_item_vnum`: see [`ItemCatalog::canonical_vnum`].
    pub fn holding(&self, canonical_item_vnum: u32) -> Vec<(&Chest, &ChestRow)> {
        self.rows_by_item.get(&canonical_item_vnum).into_iter().flatten().map(|(chest_vnum, position)| (&self.chests[chest_vnum], &self.chests[chest_vnum].rows[*position])).collect()
    }

    /// The items that are in at least one chest.
    pub fn content_item_vnums(&self) -> impl Iterator<Item = u32> + '_ {
        self.rows_by_item.keys().copied()
    }
}

#[cfg(test)]
mod tests {
    use hyunasf_protocol::generated::tables::ItemTable;

    use super::super::catalog::test_support::item;
    use super::*;

    const TEXT: &str = "Group weighted\n{\n\tVnum\t50006\n\t1\t27001\t5\t30\n\t2\tsword\t1\t2.5\n\t3\tmob\t101\t8\n\t4\t27001\t1\t0\n\t6\t27001\t9\t60\n}\n\
                        Group percent\n{\n\tVnum\t50007\n\tType\tPCT\n\t1\t27001\t1\t100\n\t2\t19\t2\t25\n}\n\
                        Group key\n{\n\tVnum\t50012\n\t1\t19\t1\t1\n}\n\
                        Group armor\n{\n\tVnum\t10000\n\t1\t30001\t1\t1\n}\n\
                        Group attributes\n{\n\tVnum\t50008\n\tType\tattr\n\t1\t66\t30\n}\n";

    fn typed(vnum: u32, name: &str, item_type: u32) -> ItemTable {
        ItemTable { kind: u8::try_from(item_type).unwrap(), ..item(vnum, 0, name, 0, 0) }
    }

    fn catalog() -> ItemCatalog {
        ItemCatalog::from_tables(&[
            typed(50006, "chest", ITEM_GIFTBOX),
            typed(50007, "bundle", ITEM_GIFTBOX),
            typed(50008, "set", ITEM_GIFTBOX),
            typed(50012, "locked", ITEM_TREASURE_BOX),
            typed(10000, "armor", 2),
            typed(27001, "potion", 3),
            typed(19, "sword", 1),
            typed(30001, "ore", 5),
        ])
    }

    fn resolve(field: &str) -> Option<u32> {
        let items = catalog();
        field.parse().ok().filter(|vnum| items.contains(*vnum)).or_else(|| items.vnum_by_name(field.as_bytes()))
    }

    #[test]
    fn the_values_become_chances_by_the_kind_of_the_group() {
        let index = ChestIndex::parse(TEXT, &resolve, &catalog());
        assert!(index.skipped_rows.is_empty(), "{:?}", index.skipped_rows);
        let weighted = index.get(50006).unwrap();
        // 2.5 is read as 2, the row of 0 does not count and nothing after the missing row 5 is read: 30 + 2 + 8 = 40.
        let chances: Vec<(ChestContentKind, u32, u32, f64)> = weighted.rows.iter().map(|row| (row.kind, row.vnum, row.count, row.chance_percent)).collect();
        assert_eq!(chances, [(ChestContentKind::Item, 27001, 5, 75.0), (ChestContentKind::Item, 19, 1, 5.0), (ChestContentKind::Monster, 101, 1, 20.0)]);
        assert_eq!(weighted.choice, ChestChoice::OneRow);
        let percent = index.get(50007).unwrap();
        assert_eq!((percent.choice, percent.rows[0].chance_percent, percent.rows[1].chance_percent), (ChestChoice::EachRow, 100.0, 25.0));
    }

    #[test]
    fn only_items_that_are_boxes_are_chests() {
        let index = ChestIndex::parse(TEXT, &resolve, &catalog());
        assert_eq!(index.iter().map(|chest| (chest.vnum, chest.is_opened_by_server)).collect::<Vec<_>>(), [(50006, true), (50007, true), (50012, false)]);
        assert!(index.holding(30001).is_empty(), "the group of an armor is no source");
        assert_eq!(index.holding(27001).iter().map(|(chest, row)| (chest.vnum, row.count)).collect::<Vec<_>>(), [(50006, 5), (50007, 1)]);
    }

    /// The percentages agree with what the server's own chests give.
    #[test]
    fn the_server_rolls_the_same_chances() {
        const OPENINGS: u32 = 200_000;
        let index = ChestIndex::parse(TEXT, &resolve, &catalog());
        let (server, _) = TreasureChests::parse(TEXT, &resolve);
        let mut random = fastrand::Rng::with_seed(7);
        for chest in index.iter() {
            let mut seen = std::collections::HashMap::<u32, u32>::new();
            for _ in 0..OPENINGS {
                for reward in server.group(chest.vnum).unwrap().roll(&mut random) {
                    let (Reward::Item { vnum, .. } | Reward::Monster { vnum }) = reward;
                    *seen.entry(vnum).or_default() += 1;
                }
            }
            for row in &chest.rows {
                let measured = f64::from(seen.get(&row.vnum).copied().unwrap_or(0)) / f64::from(OPENINGS) * 100.0;
                assert!((measured - row.chance_percent).abs() < 0.5, "{} {}: measured {measured}, shown {}", chest.vnum, row.vnum, row.chance_percent);
            }
        }
    }
}
