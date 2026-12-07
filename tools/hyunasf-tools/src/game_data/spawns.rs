//! Where every mob spawns. The spawn files are read with the Rust server's reader
//! (`hyunasf_game_service::spawn_rules::parse_spawn_file`, groups with `MobGroups`), and a rule is expanded the way
//! `hyunasf_game_service::spawn_planner::plan_rule_instance` does: a monster rule spawns its vnum, a group rule
//! every member of the group, a group group rule one of its groups (so each member is a *possible* spawn). Exception
//! and map wide rules are skipped, as the server skips them. The files of a map are the ones
//! `hyunasf_game_service::world_population` loads: `regen.txt`, `npc.txt`, `boss.txt`, `stone.txt`.

use std::collections::{BTreeMap, BTreeSet};

use hyunasf_game_service::spawn_rules::{MobGroups, SpawnKind, SpawnRule};
use serde::Serialize;

/// The spawn files of a map folder, in the server's order.
pub const SPAWN_FILES: [&str; 4] = ["regen.txt", "npc.txt", "boss.txt", "stone.txt"];

/// A mob on one map, all rules of the map's files added up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MobSpawn {
    /// The map's folder name (`metin2_map_a1`).
    pub map_name: String,
    /// The map's number in `map/index`, when listed there.
    pub map_index: Option<u32>,
    /// How many are placed for certain (monster and group rules, `count` times).
    pub certain_count: u32,
    /// How many more may be placed through group groups (one group of several is chosen at random).
    pub possible_count: u32,
    /// The shortest respawn time among the rules, in seconds (0: does not respawn / not given).
    pub respawn_seconds: u32,
    /// At least one rule spawns it as part of a group.
    pub in_group: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SpawnIndex {
    by_mob: BTreeMap<u32, Vec<MobSpawn>>,
    mobs_by_map: BTreeMap<String, BTreeSet<u32>>,
    map_indices: BTreeMap<String, u32>,
}

/// Reads `map/index`: `<number> <folder name>` per line.
pub fn parse_map_index(text: &str) -> BTreeMap<String, u32> {
    text.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        let index = fields.next()?.parse().ok()?;
        Some((fields.next()?.to_string(), index))
    }).collect()
}

impl SpawnIndex {
    pub fn new(map_indices: BTreeMap<String, u32>) -> Self {
        Self { map_indices, ..Self::default() }
    }

    /// Adds the rules of one map (all its spawn files together).
    pub fn add_map(&mut self, map_name: &str, rules: &[SpawnRule], groups: &MobGroups) {
        let mut per_mob: BTreeMap<u32, MobSpawn> = BTreeMap::new();
        let mut add = |vnum: u32, certain: u32, possible: u32, rule: &SpawnRule, in_group: bool| {
            let spawn = per_mob.entry(vnum).or_insert_with(|| MobSpawn { map_name: map_name.to_string(), map_index: self.map_indices.get(map_name).copied(), certain_count: 0, possible_count: 0, respawn_seconds: 0, in_group: false });
            spawn.certain_count += certain;
            spawn.possible_count += possible;
            spawn.in_group |= in_group;
            if rule.respawn_seconds > 0 && (spawn.respawn_seconds == 0 || rule.respawn_seconds < spawn.respawn_seconds) {
                spawn.respawn_seconds = rule.respawn_seconds;
            }
        };
        for rule in rules {
            match rule.kind {
                SpawnKind::Monster => add(rule.vnum, rule.count, 0, rule, false),
                SpawnKind::Group => {
                    for member in groups.members_of(rule.vnum).unwrap_or_default() {
                        add(*member, rule.count, 0, rule, true);
                    }
                }
                SpawnKind::GroupGroup => {
                    for group in groups.choices_of(rule.vnum).unwrap_or_default() {
                        for member in groups.members_of(*group).unwrap_or_default() {
                            add(*member, 0, rule.count, rule, true);
                        }
                    }
                }
                SpawnKind::Exception | SpawnKind::Anywhere => {}
            }
        }
        if per_mob.is_empty() {
            return;
        }
        self.mobs_by_map.insert(map_name.to_string(), per_mob.keys().copied().collect());
        for (vnum, spawn) in per_mob {
            self.by_mob.entry(vnum).or_default().push(spawn);
        }
    }

    /// The maps `mob_vnum` spawns on, by map name.
    pub fn of_mob(&self, mob_vnum: u32) -> &[MobSpawn] {
        self.by_mob.get(&mob_vnum).map_or(&[], Vec::as_slice)
    }

    /// Every map that spawns something, with the mobs on it.
    pub fn maps(&self) -> impl Iterator<Item = (&str, &BTreeSet<u32>)> {
        self.mobs_by_map.iter().map(|(name, mobs)| (name.as_str(), mobs))
    }

    pub fn mobs_on_map(&self, map_name: &str) -> Option<&BTreeSet<u32>> {
        self.mobs_by_map.get(map_name)
    }

    pub fn map_count(&self) -> usize {
        self.mobs_by_map.len()
    }

    pub fn spawning_mob_count(&self) -> usize {
        self.by_mob.len()
    }
}

#[cfg(test)]
mod tests {
    use hyunasf_game_service::spawn_rules::parse_spawn_file;

    use super::*;

    #[test]
    fn rules_are_expanded_like_the_server_plans_them() {
        let mut groups = MobGroups::default();
        groups.parse_groups("Group a\n{\n\tVnum\t5\n\tLeader\tdog\t101\n\t1\tdog\t102\n}\nGroup b\n{\n\tVnum\t6\n\tLeader\twolf\t103\n}\n");
        groups.parse_group_groups("Group c\n{\n\tVnum\t9\n\t1\t5\t1\n\t2\t6\t1\n}\n");
        let (rules, skipped) = parse_spawn_file("m\t100\t100\t10\t10\t0\t0\t30s\t100\t3\t101\ng\t100\t100\t10\t10\t0\t0\t5m\t100\t2\t5\nr\t100\t100\t10\t10\t0\t0\t60s\t100\t1\t9\n", (0, 0));
        assert!(skipped.is_empty());
        let mut index = SpawnIndex::new(parse_map_index("1\tmetin2_map_a1\n"));
        index.add_map("metin2_map_a1", &rules, &groups);
        let dog = &index.of_mob(101)[0];
        assert_eq!((dog.certain_count, dog.possible_count, dog.respawn_seconds, dog.in_group, dog.map_index), (5, 1, 30, true, Some(1)));
        assert_eq!(index.of_mob(103)[0].possible_count, 1);
        assert_eq!(index.of_mob(103)[0].certain_count, 0);
        assert_eq!(index.mobs_on_map("metin2_map_a1").map(BTreeSet::len), Some(3));
        assert!(index.of_mob(999).is_empty());
    }
}
