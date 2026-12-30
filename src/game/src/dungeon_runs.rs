//! What happens in the dungeons that are open right now (original `CDungeon`: `DungeonMaxTimeEvent`, `IncKillCount`,
//! `DungeonExitAllEvent`).
//!
//! A run is one visit in a private copy of the map ([`crate::map_instances`]). It ends when the boss falls or the time
//! is up; a little later everybody is sent out. The registry knows neither clock nor world: [`DungeonRuns::monster_fell`]
//! and [`DungeonRuns::tick`] say what is to be done, `world_population` does it.

use std::collections::BTreeMap;

use crate::non_player::time_reached;

/// How long the visitors stay after the boss fell.
const EXIT_DELAY_MS: u32 = 15_000;
/// The same in a test run, where nothing is to be picked up.
const TEST_EXIT_DELAY_MS: u32 = 5_000;
/// How long they stay when the time is up. The line of the original promises five seconds, it gave ten.
const TIME_UP_EXIT_DELAY_MS: u32 = 10_000;
/// Who is still inside after that (it came back that moment, or could not leave) is sent out again this often.
const EXIT_REPEAT_MS: u32 = 5_000;

const CLEARED_NOTICE: &str = "Dungeon clear. Exit in 15 seconds.";
const TEST_CLEARED_NOTICE: &str = "Test dungeon not has drop! You will send out in 5 sec.";
const TIME_UP_NOTICE: &str = "Dungeon max time is done. You will sended to outside in 5sec.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Fighting { ends_at_ms: u32 },
    Leaving { exit_at_ms: u32 },
}

/// One visit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DungeonRun {
    pub boss_vnum: u32,
    /// Costs nothing, brings nothing and leaves no record.
    pub is_test: bool,
    started_ms: u32,
    stage: Stage,
}

/// What is to be done in an instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DungeonStep {
    /// Everybody inside reads this.
    Announce { instance: i32, notice: &'static str },
    /// The boss fell after so many seconds: everybody inside gets it into the records.
    RecordCompletion { instance: i32, boss_vnum: u32, seconds: i32 },
    RemoveMonsters { instance: i32 },
    SendEverybodyOut { instance: i32 },
}

/// The runs of this core by the number of their instance.
#[derive(Debug, Default)]
pub struct DungeonRuns {
    runs: BTreeMap<i32, DungeonRun>,
}

impl DungeonRuns {
    pub fn begin(&mut self, instance: i32, boss_vnum: u32, is_test: bool, time_limit_seconds: u32, now_ms: u32) {
        let stage = Stage::Fighting { ends_at_ms: now_ms.wrapping_add(time_limit_seconds.saturating_mul(1000)) };
        self.runs.insert(instance, DungeonRun { boss_vnum, is_test, started_ms: now_ms, stage });
    }

    pub fn run_in(&self, map_index: i32) -> Option<DungeonRun> {
        self.runs.get(&map_index).copied()
    }

    /// The instance no longer exists.
    pub fn forget(&mut self, instance: i32) {
        self.runs.remove(&instance);
    }

    /// A monster fell on this map. When it was the boss of a run that is not over, the run is.
    pub fn monster_fell(&mut self, map_index: i32, vnum: u32, now_ms: u32) -> Vec<DungeonStep> {
        let Some(run) = self.runs.get_mut(&map_index).filter(|run| run.boss_vnum == vnum && matches!(run.stage, Stage::Fighting { .. })) else { return Vec::new() };
        let delay = if run.is_test { TEST_EXIT_DELAY_MS } else { EXIT_DELAY_MS };
        run.stage = Stage::Leaving { exit_at_ms: now_ms.wrapping_add(delay) };
        if run.is_test {
            return vec![DungeonStep::Announce { instance: map_index, notice: TEST_CLEARED_NOTICE }];
        }
        let seconds = (now_ms.wrapping_sub(run.started_ms) / 1000) as i32;
        vec![DungeonStep::RecordCompletion { instance: map_index, boss_vnum: vnum, seconds }, DungeonStep::Announce { instance: map_index, notice: CLEARED_NOTICE }]
    }

    /// One beat: the runs whose time is up, and those that are to be left now.
    pub fn tick(&mut self, now_ms: u32) -> Vec<DungeonStep> {
        let mut steps = Vec::new();
        for (&instance, run) in &mut self.runs {
            match run.stage {
                Stage::Fighting { ends_at_ms } if time_reached(now_ms, ends_at_ms) => {
                    run.stage = Stage::Leaving { exit_at_ms: now_ms.wrapping_add(TIME_UP_EXIT_DELAY_MS) };
                    steps.extend([DungeonStep::Announce { instance, notice: TIME_UP_NOTICE }, DungeonStep::RemoveMonsters { instance }]);
                }
                Stage::Leaving { exit_at_ms } if time_reached(now_ms, exit_at_ms) => {
                    run.stage = Stage::Leaving { exit_at_ms: now_ms.wrapping_add(EXIT_REPEAT_MS) };
                    steps.push(DungeonStep::SendEverybodyOut { instance });
                }
                _ => {}
            }
        }
        steps
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/dungeon_runs.rs"]
mod tests;
