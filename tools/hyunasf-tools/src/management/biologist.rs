//! The biologist's missions (`biolog_missions`) and how far a character is with them. Pure; [`super::players`] reads
//! both and [`super::changes`] sets the progress.
//!
//! The rules are those of the original's `CBiologSystem` (`game/src/BiologSystemManager.cpp`): missions are numbered from 0
//! in a row, every accepted item counts one up, and the item that completes a mission moves the character to the next
//! one with nothing collected and no waiting time. A character whose mission number is behind the last one is done.

use anyhow::{Result, bail, ensure};
use hyunasf_protocol::generated::tables::BiologMissionsProto;
use serde::Serialize;

/// One mission of the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BiologistMission {
    /// The number in the table, from 0.
    pub number: u8,
    pub required_level: u8,
    pub item_vnum: u32,
    pub item_count: u16,
    /// The wait after every item handed in.
    pub cooldown_seconds: i32,
    /// How often an item is accepted, in percent.
    pub chance: u8,
}

impl BiologistMission {
    pub fn from_row(row: &BiologMissionsProto) -> Self {
        Self { number: row.mission, required_level: row.required_level, item_vnum: row.required_item, item_count: row.required_item_count, cooldown_seconds: row.cooldown, chance: row.chance }
    }
}

/// Where a character stands (`player.biolog_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BiologistProgress {
    /// The number of the current mission; every one before it is done.
    pub mission: u8,
    /// Items accepted for the current mission.
    pub collected: u16,
    /// When the next item may be handed in, in unix seconds; 0 when there is no wait.
    pub ready_at: i64,
}

/// What is to be set. `None` leaves a value as it is, except that another mission starts from nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BiologistChange {
    pub mission: Option<u8>,
    pub collected: Option<u16>,
    /// The next item may be handed in at once.
    pub end_wait: bool,
}

impl BiologistChange {
    /// The progress after the change.
    pub fn apply(&self, old: BiologistProgress, missions: &[BiologistMission]) -> Result<BiologistProgress> {
        let mission = self.mission.unwrap_or(old.mission);
        ensure!(usize::from(mission) <= missions.len(), "biyoloğun {} görevi var (hepsi bitmiş: {})", missions.len(), missions.len());
        let is_other_mission = mission != old.mission;
        let collected = self.collected.unwrap_or(if is_other_mission { 0 } else { old.collected });
        match missions.iter().find(|known| known.number == mission) {
            // The original counts only below the wanted number: a full count would never be completed.
            Some(known) if collected >= known.item_count => bail!("bu görevde en çok {} eşya teslim edilmiş olabilir; görevi bitirmek için sonraki göreve geç", known.item_count.saturating_sub(1)),
            None if collected != 0 => bail!("bütün görevler bitmişken teslim edilen eşya olamaz"),
            _ => {}
        }
        Ok(BiologistProgress { mission, collected, ready_at: if self.end_wait || is_other_mission { 0 } else { old.ready_at } })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn missions() -> Vec<BiologistMission> {
        [(0, 10), (1, 15)].into_iter().map(|(number, item_count)| BiologistMission { number, required_level: 30, item_vnum: 30006, item_count, cooldown_seconds: 600, chance: 70 }).collect()
    }

    const OLD: BiologistProgress = BiologistProgress { mission: 0, collected: 4, ready_at: 500 };

    #[test]
    fn another_mission_starts_from_nothing() {
        let change = BiologistChange { mission: Some(1), ..BiologistChange::default() };
        assert_eq!(change.apply(OLD, &missions()).unwrap(), BiologistProgress { mission: 1, collected: 0, ready_at: 0 });
        let change = BiologistChange { mission: Some(2), ..BiologistChange::default() };
        assert_eq!(change.apply(OLD, &missions()).unwrap().mission, 2, "one behind the last: everything is done");
    }

    #[test]
    fn values_that_are_not_named_stay() {
        let set = |change: BiologistChange| change.apply(OLD, &missions()).unwrap();
        assert_eq!(set(BiologistChange::default()), OLD);
        assert_eq!(set(BiologistChange { collected: Some(9), ..BiologistChange::default() }), BiologistProgress { collected: 9, ..OLD });
        assert_eq!(set(BiologistChange { end_wait: true, ..BiologistChange::default() }), BiologistProgress { ready_at: 0, ..OLD });
    }

    #[test]
    fn a_progress_the_game_could_not_continue_is_refused() {
        for change in [
            BiologistChange { mission: Some(3), ..BiologistChange::default() },
            BiologistChange { collected: Some(10), ..BiologistChange::default() },
            BiologistChange { mission: Some(2), collected: Some(1), end_wait: false },
        ] {
            assert!(change.apply(OLD, &missions()).is_err(), "{change:?}");
        }
    }
}
