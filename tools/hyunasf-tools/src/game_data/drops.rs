//! What every monster drops, with the chance a player sees. The rules are the Rust server's
//! (`hyunasf_game_service::drop_tables`: `DropTables::parse` reads the files, `DropTables::roll_items` rolls them);
//! this module reads the same blocks with the server's block reader (`hyunasf_game_service::text_blocks`) because
//! `DropTables` keeps its groups private (see `docs/progress/tools-requests.md`), and a test rolls the server's own
//! tables to check that the percentages here agree with it.
//!
//! How `roll_items` decides, and the percentage shown for it (killer of the monster's own level, where the level
//! difference factor is 100 %):
//!
//! | group    | server rule                                                                  | shown                      |
//! |----------|------------------------------------------------------------------------------|----------------------------|
//! | `drop`   | every row on its own: `chance x factor / 100 >= random(1 ..= 4 000 000)`      | `chance / 4 000 000`       |
//! | `limit`  | only for killers of at least `level_limit`; `chance >= random(1 ..= 1 000 000)`, no level factor | `chance / 1 000 000` |
//! | `kill`   | once per kill `40 000 / kill_drop` is rolled like a `drop` row, then one row is picked by its share | trigger x share |
//! | etc      | the mob's `DROP_ITEM` column, with the chance `etc_drop_item.txt` gives it, rolled like a `drop` row | `chance / 4 000 000` |
//!
//! `chance` is the file's number times 10 000 (for `kill` rows the file's number is the share itself).

use std::collections::{BTreeMap, BTreeSet};

use hyunasf_game_service::text_blocks::blocks;
use serde::Serialize;

use super::catalog::MobCatalog;

/// `DROP_RANDOM_RANGE` of the server.
const DROP_RANDOM_RANGE: f64 = 4_000_000.0;
/// `LEVEL_GROUP_RANDOM_RANGE` of the server.
const LEVEL_GROUP_RANDOM_RANGE: f64 = 1_000_000.0;
/// `CHANCE_SCALE` of the server: file percents become ten thousandths of a percent.
const CHANCE_SCALE: f32 = 10_000.0;
/// The numerator the server divides by `kill_drop` for a kill group.
const KILL_GROUP_CHANCE: u32 = 40_000;

/// Which rule of the server a drop row is rolled with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DropGroupKind {
    Drop,
    Limit,
    Kill,
    /// The mob's `DROP_ITEM` column with the chance of `etc_drop_item.txt`.
    Etc,
}

/// One item a mob can drop.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MobDrop {
    pub mob_vnum: u32,
    pub item_vnum: u32,
    pub count: u32,
    pub kind: DropGroupKind,
    /// The server's chance value (ten thousandths of a percent; the share for kill rows).
    pub server_chance: u32,
    /// Chance per kill in percent for a killer of the monster's level (0 ..= 100).
    pub chance_percent: f64,
    /// `limit` groups: the level the killer needs.
    pub minimum_killer_level: Option<u32>,
    /// `kill` groups: the file's `kill_drop`.
    pub kills_per_drop: Option<u32>,
}

/// Percent per kill of a row the server rolls against `random_range`.
fn percent_of(server_chance: f64, random_range: f64) -> f64 {
    (server_chance / random_range * 100.0).min(100.0)
}

/// Every drop row of the two files, by mob and by item.
#[derive(Debug, Clone, Default)]
pub struct DropIndex {
    by_mob: BTreeMap<u32, Vec<MobDrop>>,
    /// Item vnum -> (mob vnum, position in the mob's list).
    by_item: BTreeMap<u32, Vec<(u32, usize)>>,
    /// Item fields no item answers to.
    pub unknown_items: BTreeSet<String>,
}

impl DropIndex {
    /// Reads the files like `DropTables::parse`. `resolve_item` turns an item field (vnum or internal name) into a
    /// vnum; `mobs` gives the `DROP_ITEM` column for the etc drops.
    pub fn parse(mob_drop_text: &str, etc_drop_text: &str, resolve_item: &dyn Fn(&str) -> Option<u32>, mobs: &MobCatalog) -> Self {
        let mut index = Self::default();
        let mut limit_seen = BTreeSet::new();
        let mut kill_seen = BTreeSet::new();
        for block in blocks(mob_drop_text) {
            let kind = block.value_of("type").and_then(|fields| fields.first()).map(|kind| kind.to_lowercase());
            let mob_vnum = block.value_of("mob").and_then(|fields| fields.first()).and_then(|field| field.parse::<u32>().ok());
            let (Some(kind), Some(mob_vnum)) = (kind, mob_vnum) else { continue };
            let number = |key: &str| block.value_of(key).and_then(|fields| fields.first()).and_then(|field| field.parse::<u32>().ok()).unwrap_or(0);
            let (kind, level, kills) = match kind.as_str() {
                "drop" => (DropGroupKind::Drop, None, None),
                // The first limit / kill group of a monster wins, as in the server.
                "limit" if limit_seen.insert(mob_vnum) => (DropGroupKind::Limit, Some(number("level_limit")), None),
                "kill" if number("kill_drop") > 0 && kill_seen.insert(mob_vnum) => (DropGroupKind::Kill, None, Some(number("kill_drop"))),
                _ => continue,
            };
            let mut rows = Vec::new();
            for fields in block.numbered_values() {
                let Some(item) = fields.first() else { continue };
                let Some(item_vnum) = resolve_item(item) else {
                    index.unknown_items.insert(item.clone());
                    continue;
                };
                let Some(count) = fields.get(1).and_then(|field| field.parse::<u32>().ok()).filter(|count| *count >= 1) else { continue };
                let server_chance = if kind == DropGroupKind::Kill { fields.get(2).and_then(|field| field.parse::<u32>().ok()) } else { fields.get(2).and_then(|field| field.parse::<f32>().ok()).map(|percent| (percent * CHANCE_SCALE) as u32) };
                let Some(server_chance) = server_chance else { continue };
                rows.push((item_vnum, count, server_chance));
            }
            let share_total: f64 = rows.iter().map(|(_, _, chance)| f64::from(*chance)).sum::<f64>().max(1.0);
            for (item_vnum, count, server_chance) in rows {
                let chance_percent = match kind {
                    DropGroupKind::Drop | DropGroupKind::Etc => percent_of(f64::from(server_chance), DROP_RANDOM_RANGE),
                    DropGroupKind::Limit => percent_of(f64::from(server_chance), LEVEL_GROUP_RANDOM_RANGE),
                    DropGroupKind::Kill => percent_of(f64::from(KILL_GROUP_CHANCE / kills.unwrap_or(1).max(1)), DROP_RANDOM_RANGE) * f64::from(server_chance) / share_total,
                };
                index.push(MobDrop { mob_vnum, item_vnum, count, kind, server_chance, chance_percent, minimum_killer_level: level, kills_per_drop: kills });
            }
        }

        let mut etc_chances = BTreeMap::new();
        for line in etc_drop_text.lines() {
            let Some((item, percent)) = line.trim_end().rsplit_once('\t') else { continue };
            let Ok(percent) = percent.trim().parse::<f32>() else { continue };
            if item.is_empty() || percent == 0.0 {
                continue;
            }
            match resolve_item(item) {
                Some(vnum) => {
                    etc_chances.insert(vnum, (percent * CHANCE_SCALE) as u32);
                }
                None => {
                    index.unknown_items.insert(item.to_string());
                }
            }
        }
        for mob in mobs.iter().filter(|mob| mob.drop_item_vnum != 0) {
            if let Some(server_chance) = etc_chances.get(&mob.drop_item_vnum) {
                index.push(MobDrop { mob_vnum: mob.vnum, item_vnum: mob.drop_item_vnum, count: 1, kind: DropGroupKind::Etc, server_chance: *server_chance, chance_percent: percent_of(f64::from(*server_chance), DROP_RANDOM_RANGE), minimum_killer_level: None, kills_per_drop: None });
            }
        }
        index
    }

    fn push(&mut self, drop: MobDrop) {
        let list = self.by_mob.entry(drop.mob_vnum).or_default();
        self.by_item.entry(drop.item_vnum).or_default().push((drop.mob_vnum, list.len()));
        list.push(drop);
    }

    /// The drop rows of a mob, in file order.
    pub fn of_mob(&self, mob_vnum: u32) -> &[MobDrop] {
        self.by_mob.get(&mob_vnum).map_or(&[], Vec::as_slice)
    }

    /// The rows that drop `item_vnum`, by mob vnum.
    pub fn of_item(&self, item_vnum: u32) -> Vec<&MobDrop> {
        self.by_item.get(&item_vnum).into_iter().flatten().map(|(mob_vnum, position)| &self.by_mob[mob_vnum][*position]).collect()
    }

    pub fn dropped_item_vnums(&self) -> impl Iterator<Item = u32> + '_ {
        self.by_item.keys().copied()
    }

    pub fn row_count(&self) -> usize {
        self.by_mob.values().map(Vec::len).sum()
    }

    pub fn mob_count(&self) -> usize {
        self.by_mob.len()
    }
}

#[cfg(test)]
mod tests {
    use hyunasf_game_service::drop_tables::DropTables;

    use super::*;
    use crate::game_data::catalog::test_support::mob;

    const MOB_DROPS: &str = "Group a\n{\n\tMob\t101\n\tType\tdrop\n\t1\t27001\t1\t40\n\t2\t27002\t2\t400\n\t3\tnothing\t1\t5\n}\nGroup b\n{\n\tMob\t101\n\tType\tlimit\n\tLevel_limit\t30\n\t1\t50300\t1\t25\n}\nGroup c\n{\n\tMob\t102\n\tType\tkill\n\tKill_drop\t1\n\t1\t19\t1\t1\n\t2\t29\t1\t3\n}\n";
    const ETC_DROPS: &str = "30001\t200.0\n";

    fn resolve(field: &str) -> Option<u32> {
        field.parse().ok()
    }

    #[test]
    fn percentages_follow_the_server_rules() {
        let mobs = MobCatalog::from_tables(&[mob(101, 30001), mob(102, 0)]);
        let index = DropIndex::parse(MOB_DROPS, ETC_DROPS, &resolve, &mobs);
        let drops = index.of_mob(101);
        assert_eq!(drops.len(), 4);
        assert_eq!((drops[0].item_vnum, drops[0].kind, drops[0].chance_percent), (27001, DropGroupKind::Drop, 10.0));
        assert_eq!((drops[1].count, drops[1].chance_percent), (2, 100.0));
        assert_eq!((drops[2].kind, drops[2].minimum_killer_level, drops[2].chance_percent), (DropGroupKind::Limit, Some(30), 25.0));
        assert_eq!((drops[3].kind, drops[3].item_vnum, drops[3].chance_percent), (DropGroupKind::Etc, 30001, 50.0));
        let kill = index.of_mob(102);
        assert_eq!((kill[0].chance_percent, kill[1].chance_percent, kill[0].kills_per_drop), (0.25, 0.75, Some(1)));
        assert!(index.unknown_items.contains("nothing"));
        assert_eq!(index.of_item(27001).len(), 1);
        assert_eq!((index.row_count(), index.mob_count()), (6, 2));
    }

    /// The percentages agree with what the server's own tables roll for a killer of the monster's level.
    #[test]
    fn the_server_rolls_the_same_chances() {
        let tables = [mob(101, 30001), mob(102, 0)];
        let mobs = MobCatalog::from_tables(&tables);
        let index = DropIndex::parse(MOB_DROPS, ETC_DROPS, &resolve, &mobs);
        let (server, _) = DropTables::parse(MOB_DROPS, ETC_DROPS, &resolve);
        let mut random = fastrand::Rng::with_seed(7);
        const KILLS: u32 = 200_000;
        for table in &tables {
            let killer_level = table.level.max(30);
            let mut monster = table.clone();
            monster.level = killer_level;
            let mut seen = std::collections::HashMap::<u32, u32>::new();
            for _ in 0..KILLS {
                for drop in server.roll_items(&monster, killer_level, &mut random) {
                    *seen.entry(drop.vnum).or_default() += 1;
                }
            }
            for drop in index.of_mob(table.vnum) {
                let measured = f64::from(seen.get(&drop.item_vnum).copied().unwrap_or(0)) / f64::from(KILLS) * 100.0;
                assert!((measured - drop.chance_percent).abs() < 0.5 + drop.chance_percent * 0.02, "{} {}: measured {measured}, shown {}", drop.mob_vnum, drop.item_vnum, drop.chance_percent);
            }
        }
    }
}
