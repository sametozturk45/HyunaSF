//! The relation index over the game data: for an item, where it comes from and what it is used for; for a mob, what
//! it drops and where it spawns. The ToolKit's detail pages and filters and the `game-data` command are built on it.
//!
//! | relation            | source                                             | meaning defined by                                  |
//! |---------------------|----------------------------------------------------|-----------------------------------------------------|
//! | mob drops           | `mob_drop_item.txt`, `etc_drop_item.txt`           | `hyunasf_game_service::drop_tables` ([`drops`])      |
//! | spawns, mob groups  | `map/<map>/{regen,npc,boss,stone}.txt`, `group*.txt` | `hyunasf_game_service::spawn_rules` ([`spawns`])   |
//! | quest items         | `quest/object/**`                                  | the scripts themselves ([`quest_items`])            |
//! | upgrades, bonuses, shops | database                                      | `src/db/src/repository/boot.rs` ([`database`])      |
//! | chests              | `special_item_group.txt`                           | `hyunasf_game_service::treasure_chests` ([`chests`]) |
//! | crafting, blends, fishing | `cube.txt`, `blend.txt`, `fishing.txt` | nothing yet: the Rust server does not read them, so their numbers are passed on as file values |
//!
//! [`GameDataIndex::load`] reads the files (never the database) and never fails as a whole: a source that cannot be
//! read is listed in [`GameDataIndex::load_problems`] and contributes nothing. The database part is
//! [`database::DatabaseTables`], loaded separately so a program can retry it.

pub mod catalog;
pub mod chests;
pub mod database;
pub mod drops;
pub mod quest_items;
pub mod spawns;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use hyunasf_game_service::spawn_rules::{MobGroups, parse_spawn_file};
use hyunasf_proto::item_proto::{ItemProtoSources, load_item_proto};
use hyunasf_proto::mob_proto::load_mob_proto;
use serde::Serialize;

use crate::context::DataPaths;
use crate::formats::blend_table::{BlendEntry, parse_blend_table};
use crate::formats::cube_recipes::{CubeRecipe, parse_cube_recipes};
use crate::formats::fishing_table::{FishingRow, parse_fishing_table};
use crate::formats::latin1::decode_latin1;
use crate::formats::special_item_group::{SpecialItemGroup, parse_special_item_groups};
use crate::proto::kind::ProtoKind;
use crate::proto::loader::read_proto_files;
use crate::quest::loader::read_object_tree;
use catalog::{ItemCatalog, MobCatalog};
use chests::ChestIndex;
use drops::DropIndex;
use quest_items::QuestItemIndex;
use spawns::{SPAWN_FILES, SpawnIndex, parse_map_index};

/// A source that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceProblem {
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct GameDataIndex {
    pub items: ItemCatalog,
    pub mobs: MobCatalog,
    pub drops: DropIndex,
    pub chests: ChestIndex,
    pub spawns: SpawnIndex,
    pub quest_items: QuestItemIndex,
    special_item_groups: Vec<SpecialItemGroup>,
    groups_by_vnum: BTreeMap<u32, Vec<usize>>,
    /// Item vnum -> positions of the groups that name it.
    groups_by_content: BTreeMap<u32, BTreeSet<usize>>,
    cube_recipes: Vec<CubeRecipe>,
    recipes_by_reward: BTreeMap<u32, Vec<usize>>,
    recipes_by_material: BTreeMap<u32, Vec<usize>>,
    blends: Vec<BlendEntry>,
    fishing: Vec<FishingRow>,
    load_problems: Vec<SourceProblem>,
}

/// The raw text of every file source (so building is pure and testable).
#[derive(Debug, Clone, Default)]
pub struct GameDataTexts {
    pub mob_drops: String,
    pub etc_drops: String,
    pub special_item_groups: String,
    pub cube: String,
    pub blend: String,
    pub fishing: String,
}

impl GameDataIndex {
    /// Reads every file source under `paths`.
    pub fn load(paths: &DataPaths) -> Self {
        let mut problems = Vec::new();
        let locale = paths.locale_directory();
        let mut read = |name: &str| -> String {
            match std::fs::read(locale.join(name)) {
                // One byte per character: names in the files are compared as bytes, numbers and tabs read as usual
                // (the server reads its drop files the same way).
                Ok(bytes) => decode_latin1(&bytes),
                Err(error) => {
                    problems.push(SourceProblem { source: name.to_string(), message: error.to_string() });
                    String::new()
                }
            }
        };
        let texts = GameDataTexts { mob_drops: read("mob_drop_item.txt"), etc_drops: read("etc_drop_item.txt"), special_item_groups: read("special_item_group.txt"), cube: read("cube.txt"), blend: read("blend.txt"), fishing: read("fishing.txt") };
        let group_text = read("group.txt");
        let group_group_text = read("group_group.txt");

        let conf = paths.conf_directory();
        let items = match load_item_catalog(&conf) {
            Ok(catalog) => catalog,
            Err(error) => {
                problems.push(SourceProblem { source: "item_proto.txt".to_string(), message: format!("{error:#}") });
                ItemCatalog::default()
            }
        };
        let mobs = match load_mob_catalog(&conf) {
            Ok(catalog) => catalog,
            Err(error) => {
                problems.push(SourceProblem { source: "mob_proto.txt".to_string(), message: format!("{error:#}") });
                MobCatalog::default()
            }
        };

        let mut index = Self::build(items, mobs, &texts);
        problems.extend(index.chests.skipped_rows.iter().map(|row| SourceProblem { source: "special_item_group.txt".to_string(), message: row.clone() }));
        index.load_problems = problems;
        index.spawns = load_spawns(&locale.join("map"), &group_text, &group_group_text, &mut index.load_problems);
        match read_object_tree(&paths.quest_directory()) {
            Ok(files) => index.quest_items = QuestItemIndex::build(&files),
            Err(error) => index.load_problems.push(SourceProblem { source: "quest/object".to_string(), message: format!("{error:#}") }),
        }
        index
    }

    /// Builds the file based relations from texts already in memory (no spawns, no quests).
    pub fn build(items: ItemCatalog, mobs: MobCatalog, texts: &GameDataTexts) -> Self {
        let resolve_item = |field: &str| -> Option<u32> {
            if let Some(vnum) = field.parse::<u32>().ok().filter(|vnum| items.contains(*vnum)) {
                return Some(vnum);
            }
            let bytes: Vec<u8> = field.chars().map(|character| character as u32 as u8).collect();
            items.vnum_by_name(&bytes)
        };
        let drops = DropIndex::parse(&texts.mob_drops, &texts.etc_drops, &resolve_item, &mobs);
        let chests = ChestIndex::parse(&texts.special_item_groups, &resolve_item, &items);
        let special_item_groups = parse_special_item_groups(&texts.special_item_groups).groups;
        let mut groups_by_vnum: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        let mut groups_by_content: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();
        for (group_position, group) in special_item_groups.iter().enumerate() {
            groups_by_vnum.entry(group.vnum).or_default().push(group_position);
            for vnum in group.rows.iter().filter_map(|row| row.item_vnum()) {
                groups_by_content.entry(items.canonical_vnum(vnum)).or_default().insert(group_position);
            }
        }
        let cube_recipes = parse_cube_recipes(&texts.cube).recipes;
        let mut recipes_by_reward: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        let mut recipes_by_material: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (position, recipe) in cube_recipes.iter().enumerate() {
            for reward in &recipe.rewards {
                recipes_by_reward.entry(reward.vnum).or_default().push(position);
            }
            for material in &recipe.materials {
                recipes_by_material.entry(material.vnum).or_default().push(position);
            }
        }
        Self {
            items,
            mobs,
            drops,
            chests,
            special_item_groups,
            groups_by_vnum,
            groups_by_content,
            cube_recipes,
            recipes_by_reward,
            recipes_by_material,
            blends: parse_blend_table(&texts.blend).entries,
            fishing: parse_fishing_table(&texts.fishing),
            ..Self::default()
        }
    }

    pub fn load_problems(&self) -> &[SourceProblem] {
        &self.load_problems
    }

    pub fn special_item_groups(&self) -> &[SpecialItemGroup] {
        &self.special_item_groups
    }

    /// The groups of `special_item_group.txt` with this number, as the file wrote them. Whether the item is a chest and
    /// what comes out of it is in [`Self::chests`].
    pub fn groups_numbered(&self, item_vnum: u32) -> Vec<&SpecialItemGroup> {
        self.groups_by_vnum.get(&item_vnum).into_iter().flatten().map(|position| &self.special_item_groups[*position]).collect()
    }

    /// The groups of `special_item_group.txt` that name `item_vnum`, chests or not.
    pub fn groups_containing(&self, item_vnum: u32) -> Vec<&SpecialItemGroup> {
        self.groups_by_content.get(&self.items.canonical_vnum(item_vnum)).into_iter().flatten().map(|position| &self.special_item_groups[*position]).collect()
    }

    pub fn cube_recipes(&self) -> &[CubeRecipe] {
        &self.cube_recipes
    }

    pub fn recipes_rewarding(&self, item_vnum: u32) -> Vec<&CubeRecipe> {
        self.recipes_by_reward.get(&item_vnum).into_iter().flatten().map(|position| &self.cube_recipes[*position]).collect()
    }

    pub fn recipes_using(&self, item_vnum: u32) -> Vec<&CubeRecipe> {
        self.recipes_by_material.get(&item_vnum).into_iter().flatten().map(|position| &self.cube_recipes[*position]).collect()
    }

    pub fn blends_of(&self, item_vnum: u32) -> Vec<&BlendEntry> {
        self.blends.iter().filter(|entry| entry.item_vnum == item_vnum).collect()
    }

    /// The fishing rows that name `item_vnum` in one of their item columns.
    pub fn fishing_rows_with(&self, item_vnum: u32) -> Vec<&FishingRow> {
        self.fishing.iter().filter(|row| row.item_vnums().any(|(_, vnum)| vnum == item_vnum)).collect()
    }

    /// Items at least one mob drops.
    pub fn droppable_item_vnums(&self) -> BTreeSet<u32> {
        self.drops.dropped_item_vnums().collect()
    }

    /// Items that are in at least one chest.
    pub fn chest_content_item_vnums(&self) -> BTreeSet<u32> {
        self.chests.content_item_vnums().collect()
    }

    /// Items that are chests with known contents.
    pub fn chest_item_vnums(&self) -> BTreeSet<u32> {
        self.chests.iter().map(|chest| chest.vnum).collect()
    }

    /// Items a cube recipe makes.
    pub fn craftable_item_vnums(&self) -> BTreeSet<u32> {
        self.recipes_by_reward.keys().copied().collect()
    }

    /// Items a quest gives, asks for, or is started from.
    pub fn quest_item_vnums(&self) -> BTreeSet<u32> {
        self.quest_items.item_vnums().chain(self.quest_items.trigger_vnums().filter(|vnum| self.items.contains(*vnum) && !self.mobs.contains(*vnum))).collect()
    }

    /// (special item groups, cube recipes, blend entries, fishing rows).
    pub fn file_counts(&self) -> (usize, usize, usize, usize) {
        (self.special_item_groups.len(), self.cube_recipes.len(), self.blends.len(), self.fishing.len())
    }
}

/// Reads the spawn files of every map folder.
/// The item catalog from `item_proto.txt` + `item_names.txt` in `conf_directory`, read by the server's own loader.
pub fn load_item_catalog(conf_directory: &Path) -> anyhow::Result<ItemCatalog> {
    let files = read_proto_files(conf_directory, ProtoKind::Item)?;
    let tables = load_item_proto(&ItemProtoSources { proto: &files.proto, names: &files.names, language_names: &[] })?.items;
    Ok(ItemCatalog::from_tables(&tables))
}

/// The mob catalog from `mob_proto.txt` + `mob_names.txt` in `conf_directory`, read by the server's own loader.
pub fn load_mob_catalog(conf_directory: &Path) -> anyhow::Result<MobCatalog> {
    let files = read_proto_files(conf_directory, ProtoKind::Mob)?;
    Ok(MobCatalog::from_tables(&load_mob_proto(&files.proto, &files.names)?.mobs))
}

fn load_spawns(map_directory: &Path, group_text: &str, group_group_text: &str, problems: &mut Vec<SourceProblem>) -> SpawnIndex {
    let mut groups = MobGroups::default();
    groups.parse_groups(group_text);
    groups.parse_group_groups(group_group_text);
    let map_indices = std::fs::read(map_directory.join("index")).map(|bytes| parse_map_index(&decode_latin1(&bytes))).unwrap_or_default();
    let mut index = SpawnIndex::new(map_indices);
    let entries = match std::fs::read_dir(map_directory) {
        Ok(entries) => entries,
        Err(error) => {
            problems.push(SourceProblem { source: "map".to_string(), message: error.to_string() });
            return index;
        }
    };
    let mut map_names: Vec<String> = entries.filter_map(Result::ok).filter(|entry| entry.path().is_dir()).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    map_names.sort();
    for map_name in map_names {
        let mut rules = Vec::new();
        for file in SPAWN_FILES {
            if let Ok(bytes) = std::fs::read(map_directory.join(&map_name).join(file)) {
                // Coordinates are not needed here, so the map's base position is left at the origin.
                rules.extend(parse_spawn_file(&String::from_utf8_lossy(&bytes), (0, 0)).0);
            }
        }
        index.add_map(&map_name, &rules, &groups);
    }
    index
}

#[cfg(test)]
mod tests {
    use hyunasf_protocol::generated::constants::ITEM_GIFTBOX;
    use hyunasf_protocol::generated::tables::ItemTable;

    use super::catalog::test_support::{item, mob};
    use super::*;

    #[test]
    fn file_relations_are_indexed_both_ways() {
        let chest = ItemTable { kind: ITEM_GIFTBOX as u8, ..item(50006, 0, "chest", 0, 0) };
        let items = ItemCatalog::from_tables(&[chest, item(27001, 0, "potion", 0, 0), item(19, 0, "sword", 0, 0), item(30001, 0, "ore", 0, 0)]);
        let mobs = MobCatalog::from_tables(&[mob(101, 0)]);
        let texts = GameDataTexts {
            mob_drops: "Group a\n{\n\tMob\t101\n\tType\tdrop\n\t1\tpotion\t1\t40\n}\n".to_string(),
            special_item_groups: "Group chest\n{\n\tVnum\t50006\n\t1\t27001\t5\t30\n\t2\texp\t100\t10\n}\nGroup other\n{\n\tVnum\t99999\n\t1\t19\t1\t1\n}\n".to_string(),
            cube: "section\nnpc\t20018\nitem\t30001\t3\nreward\t19\t1\ngold\t1000\npercent\t60\nend\n".to_string(),
            ..GameDataTexts::default()
        };
        let index = GameDataIndex::build(items, mobs, &texts);
        // The drop row names the item by its internal name.
        assert_eq!(index.drops.of_mob(101)[0].item_vnum, 27001);
        // The file has two rows; the server does not know what `exp` is and leaves that one out.
        assert_eq!(index.groups_numbered(50006)[0].rows.len(), 2);
        assert_eq!((index.chests.get(50006).unwrap().rows.len(), index.chests.skipped_rows.len()), (1, 1));
        assert_eq!(index.groups_containing(27001)[0].vnum, 50006);
        let (chest, row) = index.chests.holding(27001)[0];
        assert_eq!((chest.vnum, row.count, row.chance_percent), (50006, 5, 100.0));
        assert_eq!(index.chest_item_vnums(), BTreeSet::from([50006]));
        // Group 99999 is not an item, so its content is not "from a chest".
        assert_eq!(index.chest_content_item_vnums(), BTreeSet::from([27001]));
        assert_eq!(index.recipes_rewarding(19)[0].raw_percent, Some(60));
        assert_eq!(index.recipes_using(30001).len(), 1);
        assert_eq!(index.craftable_item_vnums(), BTreeSet::from([19]));
        assert_eq!(index.droppable_item_vnums(), BTreeSet::from([27001]));
        assert_eq!(index.file_counts(), (2, 1, 0, 0));
    }
}
