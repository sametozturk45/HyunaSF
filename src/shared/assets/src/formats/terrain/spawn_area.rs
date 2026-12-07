//! `<map>/regen.txt` (and the same layout in `npc.txt`, `boss.txt`, `stone.txt`): where monsters and NPCs appear.
//! The client reads only `regen.txt` and only its `m` / `g` lines, as "monster areas" (`CMapOutdoor::
//! LoadMonsterAreaInfo`, `GameLib/MapOutdoorLoad.cpp`); the server spawns from all of them (HyunaSF:
//! `src/game/src/spawn_rules.rs`, whose meanings this reader follows).
//!
//! ```text
//! //type  cx   cy   sx  sy   z  dir  time  percent  count  vnum
//! g       401  640  52  198  0  0    1m    100      65     1
//! ```
//!
//! * type: `m` one monster, `g` a group (`group.txt`), `r` a random group (`group_group.txt`), `e` an exception
//!   zone, `s` anywhere on the map; a trailing `a` makes them aggressive (`ma`, `ga`).
//! * `cx cy` centre and `sx sy` half size in metres from the map origin (100 world units each).
//! * dir: 0 random facing, 1..=8 fixed in steps of 45 degrees.
//! * time: `30s`, `1m`, `2h` or a run of them (`1h30m`). The client itself keeps only the leading number (`atol`).
//!
//! Lines are cut like the client's memory loader and split like its `SplitLine`; lines whose first token is not a
//! known type (comments, headers) are skipped, a known type with fewer than 11 values is reported.

use super::token_text::{client_text_lines, parse_integer, split_line};

/// What a spawn line places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SpawnKind {
    Monster,
    Group,
    RandomGroup,
    Exception,
    Anywhere,
}

/// One spawn line.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnArea {
    pub kind: SpawnKind,
    pub aggressive: bool,
    /// Metres from the map origin.
    pub center: (i64, i64),
    /// Half width / height in metres; 0 = exactly at the centre.
    pub half_size: (i64, i64),
    pub z_section: i64,
    /// 0 random, 1..=8 fixed (`(direction - 1) * 45` degrees).
    pub direction: i64,
    /// Respawn delay in seconds (`None` when the time text is not `<number>[smh]...`).
    pub respawn_seconds: Option<u32>,
    pub percent: i64,
    pub count: u32,
    /// Monster vnum for `m`, group id for `g` / `r`.
    pub vnum: u32,
}

impl SpawnArea {
    /// The client draws only these (`m` and `g` without the aggressive suffix, as `compare("m")` is exact).
    pub fn is_shown_by_client(&self) -> bool {
        !self.aggressive && matches!(self.kind, SpawnKind::Monster | SpawnKind::Group)
    }

    /// The area in map units (centimetres from the map origin): `(min_x, min_y, max_x, max_y)`.
    pub fn map_rectangle(&self) -> (i64, i64, i64, i64) {
        const UNITS_PER_METRE: i64 = 100;
        let (center_x, center_y) = self.center;
        let (half_width, half_height) = self.half_size;
        ((center_x - half_width) * UNITS_PER_METRE, (center_y - half_height) * UNITS_PER_METRE, (center_x + half_width) * UNITS_PER_METRE, (center_y + half_height) * UNITS_PER_METRE)
    }
}

/// A parsed spawn file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpawnFile {
    pub areas: Vec<SpawnArea>,
    /// Lines with a spawn type but too few values (`line number: text`), skipped like the client does.
    pub short_lines: Vec<String>,
}

const VALUE_COUNT: usize = 11;

fn kind_of(type_word: &str) -> Option<(SpawnKind, bool)> {
    let lowercase = type_word.to_ascii_lowercase();
    let (base, aggressive) = match lowercase.strip_suffix('a') {
        Some(base) if !base.is_empty() => (base, true),
        _ => (lowercase.as_str(), false),
    };
    let kind = match base {
        "m" => SpawnKind::Monster,
        "g" => SpawnKind::Group,
        "r" => SpawnKind::RandomGroup,
        "e" => SpawnKind::Exception,
        "s" => SpawnKind::Anywhere,
        _ => return None,
    };
    Some((kind, aggressive))
}

/// `5s`, `1m`, `2h` or a run of them; a bare number counts as seconds.
pub fn parse_respawn_seconds(text: &str) -> Option<u32> {
    let mut total: u32 = 0;
    let mut number = String::new();
    for character in text.chars() {
        if character.is_ascii_digit() {
            number.push(character);
            continue;
        }
        let amount: u32 = number.parse().ok()?;
        number.clear();
        let unit = match character.to_ascii_lowercase() {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        total = total.checked_add(amount.checked_mul(unit)?)?;
    }
    if !number.is_empty() {
        total = total.checked_add(number.parse().ok()?)?;
    }
    Some(total)
}

impl SpawnFile {
    pub fn parse(data: &[u8]) -> Self {
        let mut file = Self::default();
        for (line_index, line) in client_text_lines(data).iter().enumerate() {
            let Some(tokens) = split_line(line) else {
                continue;
            };
            let Some((kind, aggressive)) = kind_of(&tokens[0]) else {
                continue;
            };
            if tokens.len() < VALUE_COUNT {
                file.short_lines.push(format!("{}: {line}", line_index + 1));
                continue;
            }
            let number = |index: usize| parse_integer(&tokens[index]);
            file.areas.push(SpawnArea {
                kind,
                aggressive,
                center: (number(1), number(2)),
                half_size: (number(3), number(4)),
                z_section: number(5),
                direction: number(6),
                respawn_seconds: parse_respawn_seconds(&tokens[7]),
                percent: number(8),
                count: number(9) as u32,
                vnum: number(10) as u32,
            });
        }
        file
    }

    /// The areas the client shows (`regen.txt` monster areas).
    pub fn client_monster_areas(&self) -> impl Iterator<Item = &SpawnArea> {
        self.areas.iter().filter(|area| area.is_shown_by_client())
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/spawn_area.rs"]
mod tests;
