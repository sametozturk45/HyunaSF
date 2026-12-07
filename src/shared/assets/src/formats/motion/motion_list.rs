//! `motlist.txt`: the motions of a mob / NPC race, one per line (`MODE TYPE file.msa percentage`). Port of
//! `CRaceManager::__LoadRaceMotionList` (`GameLib/RaceManager.cpp`).
//!
//! ```text
//! GENERAL   WAIT            00.msa   100
//! GENERAL   WALK            02.msa   0
//! GENERAL   NORMAL_ATTACK1  03.msa   50
//! ```
//!
//! Client behaviour kept on purpose (it decides which motions exist and how often a variant is picked):
//! * The mode column is ignored: everything goes to the general mode.
//! * The type is looked up in a fixed table; when missing, the type with its last one, then last two characters cut
//!   is tried (`WAIT3` -> `WAIT`, `NORMAL_ATTACK1` -> `NORMAL_ATTACK`). Unknown types are skipped (case matters:
//!   `wait` is unknown).
//! * The line is read with `sscanf("%s %s %s %d")` into variables that live across lines: a line with fewer values
//!   (an empty line included) keeps the previous line's values for the rest, so the previous motion is registered
//!   once more. Nearly every file ends with a line break, and the loader's last line is then empty, so the last
//!   motion is usually registered twice. Duplicates raise that variant's chance in the random pick.
//! * Without a `SPAWN` line the last `FRONT_DAMAGE*` file becomes the spawn motion.

use super::motion_names::{MotionMode, MotionName, motion_name};
use crate::formats::token_text::client_text_lines;

/// One motion file registered for a race: in mode `mode`, motion `name` may play `file`; when a name has several
/// files the client picks by `percentage` (`CRaceData::RegisterMotionData`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotionRegistration {
    pub mode: MotionMode,
    pub name: MotionName,
    /// The `.msa` path (folder + file name as written).
    pub motion_file: String,
    pub percentage: u8,
}

/// The type words of `motlist.txt` and the motion they register (`s_kMap_stType_dwIndex`).
const TYPE_TABLE: [(&str, MotionName); 49] = {
    use motion_name::*;
    [
        ("SPAWN", SPAWN),
        ("WAIT", WAIT),
        ("WAIT1", WAIT),
        ("WAIT2", WAIT),
        ("WALK", WALK),
        ("WALK1", WALK),
        ("WALK2", WALK),
        ("RUN", RUN),
        ("RUN1", RUN),
        ("RUN2", RUN),
        ("STOP", STOP),
        ("DEAD", DEAD),
        ("COMBO_ATTACK", COMBO_ATTACK_1),
        ("COMBO_ATTACK1", COMBO_ATTACK_2),
        ("COMBO_ATTACK2", COMBO_ATTACK_3),
        ("NORMAL_ATTACK", NORMAL_ATTACK),
        ("NORMAL_ATTACK1", NORMAL_ATTACK),
        ("NORMAL_ATTACK2", NORMAL_ATTACK),
        ("FRONT_DAMAGE", DAMAGE),
        ("FRONT_DAMAGE1", DAMAGE),
        ("FRONT_DAMAGE2", DAMAGE),
        ("FRONT_DAMAGE3", DAMAGE),
        ("FRONT_DEAD", DEAD),
        ("FRONT_DEAD1", DEAD),
        ("FRONT_DEAD2", DEAD),
        ("FRONT_KNOCKDOWN", DAMAGE_FLYING),
        ("FRONT_KNOCKDOWN1", DAMAGE_FLYING),
        ("FRONT_STANDUP", STAND_UP),
        ("FRONT_STANDUP1", STAND_UP),
        ("BACK_DAMAGE", DAMAGE_BACK),
        ("BACK_DAMAGE1", DAMAGE_BACK),
        ("BACK_DEAD", DEAD_BACK),
        ("BACK_DEAD1", DEAD_BACK),
        ("BACK_DEAD2", DEAD_BACK),
        ("BACK_KNOCKDOWN", DAMAGE_FLYING_BACK),
        ("BACK_KNOCKDOWN1", DAMAGE_FLYING_BACK),
        ("BACK_STANDUP", STAND_UP_BACK),
        ("BACK_STANDUP1", STAND_UP_BACK),
        ("SPECIAL", SPECIAL_1),
        ("SPECIAL1", SPECIAL_1 + 1),
        ("SPECIAL2", SPECIAL_1 + 2),
        ("SPECIAL3", SPECIAL_1 + 3),
        ("SPECIAL4", SPECIAL_1 + 4),
        ("SPECIAL5", SPECIAL_1 + 5),
        ("SKILL1", SKILL + 121),
        ("SKILL2", SKILL + 122),
        ("SKILL3", SKILL + 123),
        ("SKILL4", SKILL + 124),
        ("SKILL5", SKILL + 125),
    ]
};

/// The motion a `motlist.txt` type word registers, with the client's suffix cutting.
pub fn motion_name_of_type(type_word: &str) -> Option<MotionName> {
    let lookup = |word: &str| TYPE_TABLE.iter().find(|(name, _)| *name == word).map(|(_, motion)| *motion);
    if let Some(found) = lookup(type_word) {
        return Some(found);
    }
    // `c_cutLengthLimit < strlen + 1`: words of at least two characters may lose one or two trailing characters.
    if type_word.len() < 2 {
        return None;
    }
    (1..=2).filter_map(|cut| type_word.get(..type_word.len().checked_sub(cut)?)).find_map(lookup)
}

/// What `sscanf("%s %s %s %d")` leaves in its four variables, which outlive one line.
#[derive(Debug, Clone, Default)]
struct ScanState {
    mode: String,
    type_word: String,
    file: String,
    percentage: i32,
}

impl ScanState {
    /// Scans one line on top of the previous values; stops at the first field that is missing or not a number.
    fn scan(&mut self, line: &str) {
        let mut words = line.split(|character: char| character.is_ascii_whitespace() || character == '\u{b}').filter(|word| !word.is_empty());
        for slot in [&mut self.mode, &mut self.type_word, &mut self.file] {
            match words.next() {
                Some(word) => *slot = word.to_owned(),
                None => return,
            }
        }
        if let Some(number) = words.next().and_then(scan_decimal) {
            self.percentage = number;
        }
    }
}

/// `%d`: optional sign and at least one digit at the start of `word` (`"100abc"` -> 100); otherwise no value.
fn scan_decimal(word: &str) -> Option<i32> {
    let (negative, digits) = match word.as_bytes().first() {
        Some(b'-') => (true, &word[1..]),
        Some(b'+') => (false, &word[1..]),
        _ => (false, word),
    };
    let digit_count = digits.bytes().take_while(u8::is_ascii_digit).count();
    if digit_count == 0 {
        return None;
    }
    let magnitude = digits[..digit_count].bytes().fold(0i64, |value, digit| (value * 10 + i64::from(digit - b'0')).min(i64::from(u32::MAX)));
    Some((if negative { -magnitude } else { magnitude }) as i32)
}

/// One registration the list makes, before the race folder is put in front of the file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotionListEntry {
    pub name: MotionName,
    /// As written in the list, relative to the race folder.
    pub file: String,
    pub percentage: u8,
    /// The type word of the line (after the client's lookup succeeded).
    pub type_word: String,
}

/// A parsed `motlist.txt`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MotionList {
    /// In registration order, duplicates from short lines and the spawn fallback included.
    pub entries: Vec<MotionListEntry>,
    /// Type words the client does not know (lines skipped), in file order.
    pub unknown_type_words: Vec<String>,
}

impl MotionList {
    pub fn parse(data: &[u8]) -> Self {
        let mut state = ScanState::default();
        let mut list = Self::default();
        let mut has_spawn = false;
        let mut spawn_fallback: Option<String> = None;
        for line in client_text_lines(data) {
            state.scan(&line);
            let Some(name) = motion_name_of_type(&state.type_word) else {
                if !state.type_word.is_empty() {
                    list.unknown_type_words.push(state.type_word.clone());
                }
                continue;
            };
            list.entries.push(MotionListEntry { name, file: state.file.clone(), percentage: state.percentage as u8, type_word: state.type_word.clone() });
            match name {
                motion_name::SPAWN => has_spawn = true,
                motion_name::DAMAGE => spawn_fallback = Some(state.file.clone()),
                _ => {}
            }
        }
        if let (false, Some(file)) = (has_spawn, spawn_fallback) {
            list.entries.push(MotionListEntry { name: motion_name::SPAWN, file, percentage: state.percentage as u8, type_word: "SPAWN".to_owned() });
        }
        list
    }

    /// The registrations for a race whose folder is `race_directory` (ending with `/`): all in the general mode.
    /// The race's normal attack is `NORMAL_ATTACK` (`RegisterNormalAttack(MODE_GENERAL, NAME_NORMAL_ATTACK)`).
    pub fn registrations(&self, race_directory: &str) -> Vec<MotionRegistration> {
        self.entries.iter().map(|entry| MotionRegistration { mode: MotionMode::General, name: entry.name, motion_file: format!("{race_directory}{}", entry.file), percentage: entry.percentage }).collect()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/motion/motion_list.rs"]
mod tests;
