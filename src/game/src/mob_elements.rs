//! The elements of the monsters: which of the six elements a monster fights with, how strong it is in each and how it
//! takes the skills of an element (F4.28 in `docs/game/phase4-game-service.md`).
//!
//! Not in the original Nidavelir2, which knew only a race flag per monster (`RACE_FLAG_ATT_*`, no strength). The rule
//! and the numbers are those of Owsap's server v6.2.6 (`__ELEMENT_SYSTEM__`: `TMobTable::cElements`, `cResistDark` and
//! the like; the user's decision of 2026-12-27). There they are columns of `mob_proto.txt`; here they are a file of
//! their own, so the monster table and the packet that carries it stay as they are. What the numbers do to a hit is
//! in [`crate::combat::with_attack_bonuses`].

use std::collections::HashMap;

use thiserror::Error;

use crate::combat::{ELEMENT_COUNT, ElementPercents};

/// The file of the table, in the locale folder (`GROUP_DIR`).
pub const MOB_ELEMENTS_FILE_NAME: &str = "mob_elements.txt";
/// Columns of a line: the monster, its power per element, its resistance per element.
const COLUMNS: usize = 1 + 2 * ELEMENT_COUNT;
/// Lines starting with this are comments.
const COMMENT_MARK: char = '#';

/// The elements of one monster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MobElements {
    /// How strong it is in each element; 0 for the elements it does not have.
    pub powers: ElementPercents,
    /// Percent taken off the skills of an element; negative for a weakness. These stand in for the three element
    /// resistances of the monster table.
    pub resists: ElementPercents,
}

/// Why the table cannot be used. Any of these stops the service with this message.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum MobElementsError {
    #[error("{MOB_ELEMENTS_FILE_NAME}: line {line}: {found} columns, expected {COLUMNS} (monster, six powers, six resistances)")]
    ColumnCount { line: usize, found: usize },
    #[error("{MOB_ELEMENTS_FILE_NAME}: line {line}: column {column}: `{text}` is not a number in range")]
    InvalidNumber { line: usize, column: usize, text: String },
    #[error("{MOB_ELEMENTS_FILE_NAME}: line {line}: monster {vnum} is listed twice")]
    Repeated { line: usize, vnum: u32 },
    #[error("{MOB_ELEMENTS_FILE_NAME}: the file has no monsters")]
    Empty,
}

/// `mob_elements.txt`: the monsters that have elements, by number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MobElementTable {
    by_vnum: HashMap<u32, MobElements>,
}

impl MobElementTable {
    /// Reads the table. Lines are tab separated; empty lines and lines starting with `#` are skipped.
    pub fn parse(text: &str) -> Result<Self, MobElementsError> {
        let mut by_vnum = HashMap::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let content = raw.trim();
            if content.is_empty() || content.starts_with(COMMENT_MARK) {
                continue;
            }
            let fields: Vec<&str> = content.split('\t').map(str::trim).collect();
            if fields.len() != COLUMNS {
                return Err(MobElementsError::ColumnCount { line, found: fields.len() });
            }
            let invalid = |column: usize| MobElementsError::InvalidNumber { line, column: column + 1, text: fields[column].to_string() };
            let vnum: u32 = fields[0].parse().map_err(|_| invalid(0))?;
            let percents = |first_column: usize, lowest: i32| -> Result<ElementPercents, MobElementsError> {
                let mut percents = ElementPercents::default();
                for (element, percent) in percents.0.iter_mut().enumerate() {
                    let column = first_column + element;
                    *percent = fields[column].parse().ok().filter(|value| (lowest..=100).contains(value)).ok_or_else(|| invalid(column))?;
                }
                Ok(percents)
            };
            let elements = MobElements { powers: percents(1, 0)?, resists: percents(1 + ELEMENT_COUNT, -100)? };
            if by_vnum.insert(vnum, elements).is_some() {
                return Err(MobElementsError::Repeated { line, vnum });
            }
        }
        if by_vnum.is_empty() { Err(MobElementsError::Empty) } else { Ok(Self { by_vnum }) }
    }

    /// The elements of a monster; `None` when it has none.
    pub fn of(&self, vnum: u32) -> Option<MobElements> {
        self.by_vnum.get(&vnum).copied()
    }

    pub fn monster_count(&self) -> usize {
        self.by_vnum.len()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/mob_elements.rs"]
mod tests;
