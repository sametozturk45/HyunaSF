//! Decides where the monsters and NPCs of a map stand (original `regen.cpp` `regen_spawn` and the group spawn of
//! `CHARACTER_MANAGER::SpawnGroup`).
//!
//! Pure and driven by a random number generator that is passed in, so tests fix the outcome with a seed.

use std::collections::HashMap;
use std::sync::Arc;

use hyunasf_protocol::generated::tables::MobTable;

use crate::spawn_rules::{MobGroups, SpawnArea, SpawnKind, SpawnRule};

/// Each member of a group stands this far (on each side, random in the range) from the member spawned before it
/// (original `SpawnGroup`: `number(300, 500)`).
const GROUP_CHAIN_SPREAD_UNITS: std::ops::RangeInclusive<i32> = 300..=500;

/// One monster or NPC standing in a map, decided by the planner and not yet in the world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSpawn {
    pub vnum: u32,
    pub x: i32,
    pub y: i32,
    pub facing_degrees: u16,
    /// The area the mob wanders in (the area of its rule).
    pub home: SpawnArea,
    pub aggressive: bool,
    /// Seconds until a killed one (or, for a group, the group) comes back; 0 means it does not.
    pub respawn_seconds: u32,
    /// Mobs planned from the same group share a slot (unique within one plan); the population turns slots into
    /// group identities, so the members of a group help each other.
    pub group_slot: Option<u32>,
    /// Position in the group: 0 is the master (original `pkChrMaster`: the group is replaced when it dies), the
    /// others follow the first of them that is alive.
    pub group_order: u32,
    /// The rule this mob came from, to plan a replacement.
    pub rule: Arc<SpawnRule>,
}

impl PlannedSpawn {
    /// The same spawn at a new random place of its area (a monster that comes back).
    pub fn relocated(&self, random: &mut fastrand::Rng) -> Self {
        let (x, y) = random_point_in(&self.home, random);
        Self { x, y, ..self.clone() }
    }
}

/// Decides where everything of one map stands. Rules that name an unknown mob or group are left out; the vnums
/// that were unknown are returned too so the caller can warn about them. The percent column is ignored, like in
/// the original.
pub fn plan_spawns(rules: &[SpawnRule], groups: &MobGroups, mobs: &HashMap<u32, MobTable>, random: &mut fastrand::Rng) -> (Vec<PlannedSpawn>, Vec<u32>) {
    let mut planned = Vec::new();
    let mut unknown = Vec::new();
    let mut next_slot = 0;
    for rule in rules {
        // Exception zones and map wide spawns need the terrain attributes, which are not read yet.
        if matches!(rule.kind, SpawnKind::Exception | SpawnKind::Anywhere) {
            continue;
        }
        let rule = Arc::new(rule.clone());
        for _ in 0..rule.count {
            next_slot += 1;
            planned.extend(plan_rule_instance(&rule, groups, mobs, random, next_slot, &mut unknown));
        }
    }
    unknown.sort_unstable();
    unknown.dedup();
    (planned, unknown)
}

/// One spawn of a rule: a single monster, or a whole group (for a group group the group is chosen at random).
/// `group_slot` is the slot to give a group. Unknown vnums are collected in `unknown`.
pub fn plan_rule_instance(rule: &Arc<SpawnRule>, groups: &MobGroups, mobs: &HashMap<u32, MobTable>, random: &mut fastrand::Rng, group_slot: u32, unknown: &mut Vec<u32>) -> Vec<PlannedSpawn> {
    let member_vnums: Vec<u32> = match rule.kind {
        SpawnKind::Monster => vec![rule.vnum],
        SpawnKind::Group => match groups.members_of(rule.vnum) {
            Some(members) => members.to_vec(),
            None => {
                unknown.push(rule.vnum);
                return Vec::new();
            }
        },
        SpawnKind::GroupGroup => {
            let chosen = groups.choices_of(rule.vnum).filter(|choices| !choices.is_empty()).map(|choices| choices[random.usize(0..choices.len())]);
            match chosen.and_then(|group_vnum| groups.members_of(group_vnum)) {
                Some(members) => members.to_vec(),
                None => {
                    unknown.push(rule.vnum);
                    return Vec::new();
                }
            }
        }
        SpawnKind::Exception | SpawnKind::Anywhere => return Vec::new(),
    };
    // A rule that names a group (or group group) spawns its members as one group of mobs that help each other.
    let slot = (rule.kind != SpawnKind::Monster).then_some(group_slot);
    let mut planned = Vec::new();
    place_group_members(&member_vnums, rule, slot, mobs, random, &mut planned, unknown);
    planned
}

/// Places the members of one group the way the original does: the leader on a random spot of the rule's area, and
/// every other member in a box of 300 to 500 units around the member before it. Members that are not in the mob
/// table are reported through `unknown`.
pub fn place_group_members(member_vnums: &[u32], rule: &Arc<SpawnRule>, group_slot: Option<u32>, mobs: &HashMap<u32, MobTable>, random: &mut fastrand::Rng, planned: &mut Vec<PlannedSpawn>, unknown: &mut Vec<u32>) {
    let mut area = rule.area;
    for (member_index, vnum) in member_vnums.iter().copied().enumerate() {
        if !mobs.contains_key(&vnum) {
            unknown.push(vnum);
            continue;
        }
        let (x, y) = random_point_in(&area, random);
        area = SpawnArea { min_x: x - random.i32(GROUP_CHAIN_SPREAD_UNITS), min_y: y - random.i32(GROUP_CHAIN_SPREAD_UNITS), max_x: x + random.i32(GROUP_CHAIN_SPREAD_UNITS), max_y: y + random.i32(GROUP_CHAIN_SPREAD_UNITS) };
        let facing_degrees = rule.facing_degrees.unwrap_or_else(|| random.u16(0..8) * 45);
        planned.push(PlannedSpawn { vnum, x, y, facing_degrees, home: rule.area, aggressive: rule.aggressive, respawn_seconds: rule.respawn_seconds, group_slot, group_order: member_index as u32, rule: Arc::clone(rule) });
    }
}

pub fn random_point_in(area: &SpawnArea, random: &mut fastrand::Rng) -> (i32, i32) {
    if area.is_point() {
        return area.center();
    }
    (random.i32(area.min_x..=area.max_x), random.i32(area.min_y..=area.max_y))
}

#[cfg(test)]
#[path = "../../../tests/unit/game/spawn_planner.rs"]
mod tests;
