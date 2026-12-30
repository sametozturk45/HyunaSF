//! What monsters drop (original `item_manager.cpp`: `CreateDropItem`, `ReadMonsterDropItemGroup`,
//! `ReadEtcDropItemFile`, and `RewardGold` of `char_battle.cpp`).
//!
//! The data comes from two text files: `mob_drop_item.txt` (groups per monster: `drop` groups roll every item on its
//! own, `limit` groups only drop for killers of a minimum level, `kill` groups drop one of their items every so
//! many kills) and `etc_drop_item.txt` (the chance of the item a monster's table names as its drop item).
//! Everything here is pure: the random generator is passed in.

use std::collections::{BTreeSet, HashMap};

use hyunasf_protocol::generated::tables::MobTable;

use crate::experience;
use crate::text_blocks::blocks;

/// A roll succeeds when the item's chance (scaled by the level difference) is at least a random number up to this
/// (original `iRandRange`).
pub const DROP_RANDOM_RANGE: u32 = 4_000_000;
/// The same for `limit` groups (original: a fixed `1000000`).
pub const LEVEL_GROUP_RANDOM_RANGE: u32 = 1_000_000;
/// What a kill group divides by its number of kills to get the chance (against [`DROP_RANDOM_RANGE`]) that it drops at all.
const KILL_GROUP_CHANCE: u32 = 40_000;
/// Chances in the files are percents; the server works with ten thousandths of a percent.
const CHANCE_SCALE: f32 = 10_000.0;
/// Level difference factors for boss monsters (original `aiPercentByDeltaLevForBoss_euckr`), by
/// `monster level + 15 - killer level` limited to 0..=30.
const BOSS_PERCENT_BY_LEVEL_DELTA: [u32; 31] = [1, 3, 5, 7, 15, 30, 60, 90, 91, 92, 93, 94, 95, 97, 99, 100, 105, 110, 115, 120, 125, 130, 135, 140, 145, 150, 155, 160, 165, 170, 180];
/// Monster ranks (original `MOB_RANK_*`); bosses and kings are the ones from this rank on.
const MOB_RANK_BOSS: u8 = 4;
const MOB_KIND_STONE: u8 = 2;
/// The item vnum of gold lying on the ground (original `ITEM_ELK`).
pub const GOLD_ITEM_VNUM: u32 = 1;
/// Chance in percent that a monster of the rank drops gold at all (original `MobRankStats`).
const GOLD_PERCENT_BY_RANK: [u32; 6] = [20, 20, 25, 30, 50, 100];

/// One item of a drop group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropEntry {
    pub vnum: u32,
    pub count: u32,
    /// Chance in ten thousandths of a percent.
    pub chance: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LevelGroup {
    minimum_killer_level: u32,
    entries: Vec<DropEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct KillGroup {
    kills_per_drop: u32,
    entries: Vec<DropEntry>,
}

impl KillGroup {
    /// The chance, against [`DROP_RANDOM_RANGE`], that a kill brings one of the items.
    fn trigger_chance(&self) -> u32 {
        KILL_GROUP_CHANCE / self.kills_per_drop.max(1)
    }
}

/// How the entries of a drop group are rolled, for whoever wants to show the chances (the tools do).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropRule {
    /// Every entry on its own against [`DROP_RANDOM_RANGE`], its chance scaled by the level difference.
    EachEntry,
    /// Every entry on its own against [`LEVEL_GROUP_RANDOM_RANGE`], whatever the level difference, for killers of at least
    /// this level.
    MinimumKillerLevel(u32),
    /// The group drops when `trigger_chance`, scaled by the level difference, wins against [`DROP_RANDOM_RANGE`]; then one
    /// entry is picked, and the chances of the entries are their shares.
    OneEntry { kills_per_drop: u32, trigger_chance: u32 },
}

/// The entries of a monster that are rolled by the same rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropGroup<'a> {
    pub rule: DropRule,
    pub entries: &'a [DropEntry],
}

/// A pile of gold or an item that falls to the ground when a monster dies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drop {
    pub vnum: u32,
    pub count: u32,
}

/// The drop data of all monsters.
#[derive(Debug, Default)]
pub struct DropTables {
    group_drops: HashMap<u32, Vec<DropEntry>>,
    level_drops: HashMap<u32, LevelGroup>,
    kill_drops: HashMap<u32, KillGroup>,
    /// Item vnum → chance of the item named as a monster's drop item.
    etc_drops: HashMap<u32, u32>,
}

impl DropTables {
    /// Reads `mob_drop_item.txt` and `etc_drop_item.txt`. `resolve_item` turns the item field of a line (a vnum or
    /// a name) into a vnum; lines with unknown items are skipped and returned in the second result.
    pub fn parse(mob_drop_text: &str, etc_drop_text: &str, resolve_item: &dyn Fn(&str) -> Option<u32>) -> (Self, Vec<String>) {
        let mut tables = Self::default();
        let mut skipped = Vec::new();
        for block in blocks(mob_drop_text) {
            let (Some(kind), Some(mob_vnum)) = (block.value_of("type").and_then(|fields| fields.first()).map(|kind| kind.to_lowercase()), block.value_of("mob").and_then(|fields| fields.first()).and_then(|field| field.parse::<u32>().ok())) else { continue };
            let entries: Vec<DropEntry> = block
                .numbered_values()
                .filter_map(|fields| {
                    let item = fields.first()?;
                    let Some(vnum) = resolve_item(item) else {
                        skipped.push(item.clone());
                        return None;
                    };
                    let count: u32 = fields.get(1)?.parse().ok().filter(|count| *count >= 1)?;
                    // Kill groups name a plain share (and a rare chance after it); the others a percent.
                    let chance = if kind == "kill" { fields.get(2)?.parse::<u32>().ok()? } else { (fields.get(2)?.parse::<f32>().ok()? * CHANCE_SCALE) as u32 };
                    Some(DropEntry { vnum, count, chance })
                })
                .collect();
            match kind.as_str() {
                "drop" => tables.group_drops.entry(mob_vnum).or_default().extend(entries),
                "limit" => {
                    let level = block.value_of("level_limit").and_then(|fields| fields.first()).and_then(|field| field.parse().ok()).unwrap_or(0);
                    // The first group of a monster wins (original `emplace`).
                    tables.level_drops.entry(mob_vnum).or_insert(LevelGroup { minimum_killer_level: level, entries });
                }
                "kill" => {
                    let kills = block.value_of("kill_drop").and_then(|fields| fields.first()).and_then(|field| field.parse().ok()).unwrap_or(0);
                    if kills > 0 {
                        tables.kill_drops.entry(mob_vnum).or_insert(KillGroup { kills_per_drop: kills, entries });
                    }
                }
                _ => {}
            }
        }
        // `etc_drop_item.txt`: `<item name or vnum>\t<percent>`
        for line in etc_drop_text.lines() {
            let Some((item, percent)) = line.trim_end().rsplit_once('\t') else { continue };
            let Ok(percent) = percent.trim().parse::<f32>() else { continue };
            if item.is_empty() || percent == 0.0 {
                continue;
            }
            match resolve_item(item) {
                Some(vnum) => {
                    tables.etc_drops.insert(vnum, (percent * CHANCE_SCALE) as u32);
                }
                None => skipped.push(item.to_string()),
            }
        }
        (tables, skipped)
    }

    pub fn is_empty(&self) -> bool {
        self.group_drops.is_empty() && self.level_drops.is_empty() && self.kill_drops.is_empty() && self.etc_drops.is_empty()
    }

    /// The monsters that have a drop group, in the order of their vnums.
    pub fn monsters_with_groups(&self) -> BTreeSet<u32> {
        self.group_drops.keys().chain(self.level_drops.keys()).chain(self.kill_drops.keys()).copied().collect()
    }

    /// The drop groups of a monster in the order [`Self::roll_items`] rolls them. The drop item of the monster's own table is
    /// not among them: see [`Self::table_item_chance`].
    pub fn groups_of(&self, mob_vnum: u32) -> Vec<DropGroup<'_>> {
        let each = self.group_drops.get(&mob_vnum).map(|entries| DropGroup { rule: DropRule::EachEntry, entries });
        let one = self.kill_drops.get(&mob_vnum).map(|group| DropGroup { rule: DropRule::OneEntry { kills_per_drop: group.kills_per_drop, trigger_chance: group.trigger_chance() }, entries: &group.entries });
        let level = self.level_drops.get(&mob_vnum).map(|group| DropGroup { rule: DropRule::MinimumKillerLevel(group.minimum_killer_level), entries: &group.entries });
        [each, one, level].into_iter().flatten().filter(|group| !group.entries.is_empty()).collect()
    }

    /// The chance of an item that a monster's table names as its drop item (`etc_drop_item.txt`), rolled like
    /// [`DropRule::EachEntry`]; `None` when the file does not list the item, which then never drops this way.
    pub fn table_item_chance(&self, item_vnum: u32) -> Option<u32> {
        self.etc_drops.get(&item_vnum).copied().filter(|_| item_vnum != 0)
    }

    /// The items a killed monster leaves (original `CreateDropItem`), for a killer of `killer_level`.
    pub fn roll_items(&self, monster: &MobTable, killer_level: u8, random: &mut fastrand::Rng) -> Vec<Drop> {
        let mut drops = Vec::new();
        let mut delta_percent = level_delta_percent(monster, killer_level);
        // Rarely a lucky kill (original: one in 50000 adds 1000, one in 10000 adds 500).
        if random.u32(1..=50_000) == 1 {
            delta_percent += 1_000;
        } else if random.u32(1..=10_000) == 1 {
            delta_percent += 500;
        }
        let succeeds = |chance: u32, random: &mut fastrand::Rng| u64::from(chance) * u64::from(delta_percent) / 100 >= u64::from(random.u32(1..=DROP_RANDOM_RANGE));

        for entry in self.group_drops.get(&monster.vnum).into_iter().flatten() {
            if succeeds(entry.chance, random) {
                drops.push(Drop { vnum: entry.vnum, count: entry.count });
            }
        }
        // A kill group drops one of its items every `kills_per_drop` kills on average.
        let kill_group = self.kill_drops.get(&monster.vnum).filter(|group| !group.entries.is_empty());
        let kill_roll = kill_group.filter(|group| succeeds(group.trigger_chance(), random));
        if let Some(group) = kill_roll {
            let total: u32 = group.entries.iter().map(|entry| entry.chance).sum::<u32>().max(1);
            let mut pick = random.u32(0..total);
            let chosen = group.entries.iter().find(|entry| {
                let hit = pick < entry.chance;
                pick = pick.saturating_sub(entry.chance);
                hit
            });
            if let Some(entry) = chosen {
                drops.push(Drop { vnum: entry.vnum, count: entry.count });
            }
        }
        // A level group only drops for killers of a high enough level, and does not use the level delta.
        if let Some(group) = self.level_drops.get(&monster.vnum).filter(|group| group.minimum_killer_level <= u32::from(killer_level)) {
            for entry in &group.entries {
                if entry.chance >= random.u32(1..=LEVEL_GROUP_RANDOM_RANGE) {
                    drops.push(Drop { vnum: entry.vnum, count: entry.count });
                }
            }
        }
        // The drop item of the monster's own table, if the etc file knows its chance.
        if self.table_item_chance(monster.drop_item_vnum).is_some_and(|chance| succeeds(chance, random)) {
            drops.push(Drop { vnum: monster.drop_item_vnum, count: 1 });
        }
        drops
    }
}

fn is_boss(monster: &MobTable) -> bool {
    monster.rank >= MOB_RANK_BOSS && monster.kind != MOB_KIND_STONE
}

/// Original `GetDropPct`: the level difference scales every drop chance (bosses have their own, harsher table).
fn level_delta_percent(monster: &MobTable, killer_level: u8) -> u32 {
    if is_boss(monster) {
        let index = (i32::from(monster.level) + 15 - i32::from(killer_level)).clamp(0, BOSS_PERCENT_BY_LEVEL_DELTA.len() as i32 - 1);
        BOSS_PERCENT_BY_LEVEL_DELTA[index as usize]
    } else {
        experience::level_delta_percent(monster.level, killer_level)
    }
}

/// The piles of gold a killed monster leaves (original `RewardGold`); each entry is the amount of one pile.
pub fn roll_gold(monster: &MobTable, killer_level: u8, random: &mut fastrand::Rng) -> Vec<u32> {
    let rank = usize::from(monster.rank).min(GOLD_PERCENT_BY_RANK.len() - 1);
    let chance = GOLD_PERCENT_BY_RANK[rank] * level_delta_percent(monster, killer_level) / 100;
    if random.u32(1..=100) > chance {
        return Vec::new();
    }
    // Rarely a lot more gold (original: one in 50000 gives ten times, one in 10000 five times).
    let multiplier = if random.u32(1..=50_000) == 1 { 10 } else if random.u32(1..=10_000) == 1 { 5 } else { 1 };
    let amount = |random: &mut fastrand::Rng| {
        let (low, high) = (monster.gold_min.min(monster.gold_max), monster.gold_max);
        random.u32(low..=high)
    };
    let mut piles = Vec::new();
    if is_boss(monster) && monster.gold_max != 0 {
        // A boss spills its gold in 25 to 35 piles.
        let split = random.u32(25..=35);
        for _ in 0..split {
            let pile = amount(random) / split * multiplier;
            if pile != 0 {
                piles.push(pile);
            }
        }
    } else if random.u32(1..=100) == 1 {
        // Now and then ten piles.
        for _ in 0..10 {
            let pile = amount(random) * multiplier;
            if pile != 0 {
                piles.push(pile);
            }
        }
    } else {
        let gold = amount(random) * multiplier;
        let split = if gold >= 3 {
            random.u32(1..=3)
        } else if monster.rank >= MOB_RANK_BOSS {
            let split = random.u32(3..=10);
            if gold / split == 0 { 1 } else { split }
        } else {
            1
        };
        if gold != 0 {
            piles.extend(std::iter::repeat_n(gold / split, split as usize));
        }
    }
    piles
}

#[cfg(test)]
#[path = "../../../tests/unit/game/drop_tables.rs"]
mod tests;
