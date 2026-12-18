//! Where monsters and NPCs stand (original `regen.cpp` `read_line` and `CMobManager::LoadGroup*`).
//!
//! Every map folder has `regen.txt`, `npc.txt`, `boss.txt` and `stone.txt`, all in the same tab separated layout:
//!
//! ```text
//! type  cx  cy  rx  ry  z  direction  respawn_time  percent  count  vnum
//! ```
//!
//! * `type` is `m` (one monster), `g` (a group of `group.txt`), `r` (one random group of `group_group.txt`),
//!   `e` (an exception zone) or `s` (anywhere on the map); a trailing `a` makes the spawned monsters aggressive.
//! * `cx cy` is the centre and `rx ry` the half size of the spawn area, in metres relative to the map origin;
//!   a size of zero places the monster exactly on the centre.
//! * `direction` 0 means a random facing, 1..=8 a fixed one in steps of 45 degrees.
//! * `respawn_time` is `5s`, `1m` or `1h` (or a combination); `count` is how many are kept alive.
//!
//! The group files are shared by all maps: `group.txt` lists a leader and members, `group_group.txt` lists
//! groups to choose from.

use std::collections::HashMap;

use crate::text_blocks::blocks;

/// What a spawn line stands for (original `REGEN_TYPE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnKind {
    /// One monster or NPC of the given vnum.
    Monster,
    /// All members of a group of `group.txt`.
    Group,
    /// One group chosen from `group_group.txt`.
    GroupGroup,
    /// An area where nothing may spawn (original `REGEN_TYPE_EXCEPTION`).
    Exception,
    /// One monster at a random place of the map.
    Anywhere,
}

/// A rectangle in world units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnArea {
    pub min_x: i32,
    pub min_y: i32,
    pub max_x: i32,
    pub max_y: i32,
}

impl SpawnArea {
    /// A zero sized area names one exact place.
    pub fn is_point(&self) -> bool {
        self.min_x == self.max_x && self.min_y == self.max_y
    }

    pub fn center(&self) -> (i32, i32) {
        ((self.min_x + self.max_x) / 2, (self.min_y + self.max_y) / 2)
    }
}

/// One line of a spawn file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnRule {
    pub kind: SpawnKind,
    /// The spawned monsters attack on sight (original `is_aggressive`).
    pub aggressive: bool,
    pub area: SpawnArea,
    /// Facing in degrees for a fixed direction; `None` for a random one.
    pub facing_degrees: Option<u16>,
    /// Seconds until a killed monster of this rule comes back; 0 means it does not.
    pub respawn_seconds: u32,
    /// The percent column of the file. The original reads it and then ignores it: every rule always spawns.
    pub percent: u32,
    /// How many monsters (or groups) are kept alive.
    pub count: u32,
    /// Mob vnum, or group / group group vnum for the group kinds.
    pub vnum: u32,
}

/// Metres to world units.
const UNITS_PER_METER: i32 = 100;
/// Width of a direction step in degrees (original: `(direction - 1) * 45`).
const DIRECTION_STEP_DEGREES: u16 = 45;

/// Parses one spawn file. `map_base` is the world position of the map origin. Lines that cannot be read
/// (comments, short lines, unknown types) are skipped and reported in the second result so the caller can log them.
pub fn parse_spawn_file(text: &str, map_base: (i32, i32)) -> (Vec<SpawnRule>, Vec<String>) {
    let mut rules = Vec::new();
    let mut skipped = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        match parse_spawn_line(line, map_base) {
            Some(rule) => rules.push(rule),
            None => skipped.push(line.to_string()),
        }
    }
    (rules, skipped)
}

fn parse_spawn_line(line: &str, map_base: (i32, i32)) -> Option<SpawnRule> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.len() < 11 {
        return None;
    }
    let mut type_chars = fields[0].chars();
    let kind = match type_chars.next()? {
        'm' => SpawnKind::Monster,
        'g' => SpawnKind::Group,
        'r' => SpawnKind::GroupGroup,
        'e' => SpawnKind::Exception,
        's' => SpawnKind::Anywhere,
        _ => return None,
    };
    let aggressive = type_chars.next() == Some('a');

    let center_x: i32 = fields[1].parse().ok()?;
    let center_y: i32 = fields[2].parse().ok()?;
    let half_width: i32 = fields[3].parse().ok()?;
    let half_height: i32 = fields[4].parse().ok()?;
    // Field 5 is the z section, which the maps here do not use.
    let direction: u16 = fields[6].parse().ok()?;
    let respawn_seconds = parse_duration_seconds(fields[7])?;
    let percent: u32 = fields[8].parse().ok()?;
    let count: u32 = fields[9].parse().ok()?;
    let vnum: u32 = fields[10].parse().ok()?;

    let area = SpawnArea {
        min_x: map_base.0 + (center_x - half_width) * UNITS_PER_METER,
        min_y: map_base.1 + (center_y - half_height) * UNITS_PER_METER,
        max_x: map_base.0 + (center_x + half_width) * UNITS_PER_METER,
        max_y: map_base.1 + (center_y + half_height) * UNITS_PER_METER,
    };
    let facing_degrees = (direction != 0).then(|| (direction - 1) * DIRECTION_STEP_DEGREES);
    Some(SpawnRule { kind, aggressive, area, facing_degrees, respawn_seconds, percent, count, vnum })
}

/// `5s`, `1m`, `2h` or a run of them (`1h30m`); a bare number counts as seconds.
fn parse_duration_seconds(text: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut number = String::new();
    for character in text.chars() {
        if character.is_ascii_digit() {
            number.push(character);
            continue;
        }
        let amount: u32 = number.parse().ok()?;
        number.clear();
        total += amount
            * match character {
                'h' => 3600,
                'm' => 60,
                's' => 1,
                _ => return None,
            };
    }
    if !number.is_empty() {
        total += number.parse::<u32>().ok()?;
    }
    Some(total)
}

/// The group definitions shared by all maps.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MobGroups {
    /// Group vnum → member mob vnums, the leader first (`group.txt`).
    groups: HashMap<u32, Vec<u32>>,
    /// Group group vnum → vnums of the groups to choose from (`group_group.txt`).
    group_groups: HashMap<u32, Vec<u32>>,
}

impl MobGroups {
    /// Reads `group.txt`: blocks of `Group <name> { Leader <name> <vnum> / Vnum <id> / <n> <name> <vnum> }`.
    pub fn parse_groups(&mut self, text: &str) {
        for block in blocks(text) {
            let Some(group_vnum) = block.value_of("vnum").and_then(|fields| fields.first().and_then(|field| field.parse().ok())) else { continue };
            let Some(leader_vnum) = block.value_of("leader").and_then(|fields| fields.get(1).and_then(|field| field.parse::<u32>().ok())) else { continue };
            let mut members = vec![leader_vnum];
            members.extend(block.numbered_values().filter_map(|fields| fields.get(1).and_then(|field| field.parse::<u32>().ok())));
            // The original keeps the first definition of a repeated vnum (`CMobManager::LoadGroup` uses `emplace`).
            self.groups.entry(group_vnum).or_insert(members);
        }
    }

    /// Reads `group_group.txt`: blocks of `Group <name> { Vnum <id> / <n> <group vnum> <probability> }`.
    pub fn parse_group_groups(&mut self, text: &str) {
        for block in blocks(text) {
            let Some(group_group_vnum) = block.value_of("vnum").and_then(|fields| fields.first().and_then(|field| field.parse().ok())) else { continue };
            let choices = block.numbered_values().filter_map(|fields| fields.first().and_then(|field| field.parse::<u32>().ok())).collect();
            // Same rule as groups: a repeated vnum keeps its first definition (`CMobManager::LoadGroupGroup`).
            self.group_groups.entry(group_group_vnum).or_insert(choices);
        }
    }

    /// Mob vnums of a group, leader first.
    pub fn members_of(&self, group_vnum: u32) -> Option<&[u32]> {
        self.groups.get(&group_vnum).map(Vec::as_slice)
    }

    /// Group vnums a group group chooses from.
    pub fn choices_of(&self, group_group_vnum: u32) -> Option<&[u32]> {
        self.group_groups.get(&group_group_vnum).map(Vec::as_slice)
    }

    pub fn group_count(&self) -> usize {
        self.groups.len()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/spawn_rules.rs"]
mod tests;
