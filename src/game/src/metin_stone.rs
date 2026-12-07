//! How a metin stone calls monsters while it is being broken (original `CHARACTER::__StateIdle_Stone`).
//!
//! The stone has nine stages, one per ten percent of health from 90 down to 10. When its health falls to a stage
//! (and no stage at least that deep has been reached), the stone calls groups around itself; the radii of the
//! groups differ per stage. A stage that was skipped (health jumped past it) is never made up for, exactly like
//! the original, which compared against the "max SP" it used as a stage counter.

/// One stage of a metin stone.
#[derive(Debug, PartialEq, Eq)]
pub struct StoneStage {
    /// The stage starts when the health is at or below this percentage.
    pub percent: u32,
    /// Depth of the stage (original: the value stored in `MaxSP`); deeper stages have bigger levels.
    pub level: u8,
    /// One group is called for every radius: the group appears at a random place within that many world units
    /// of the stone on each axis.
    pub radii: &'static [i32],
}

/// The stages in the order the original checks them: the deepest (10 percent) first.
pub const STONE_STAGES: [StoneStage; 9] = [
    StoneStage { percent: 10, level: 10, radii: &[500, 1_000, 1_500] },
    StoneStage { percent: 20, level: 9, radii: &[500, 1_000, 1_500] },
    StoneStage { percent: 30, level: 8, radii: &[500, 1_000, 1_000] },
    StoneStage { percent: 40, level: 7, radii: &[1_000, 1_000, 1_000] },
    StoneStage { percent: 50, level: 6, radii: &[1_000, 1_000] },
    StoneStage { percent: 60, level: 5, radii: &[1_000, 500] },
    StoneStage { percent: 70, level: 4, radii: &[500, 1_000] },
    StoneStage { percent: 80, level: 3, radii: &[1_000, 1_000] },
    StoneStage { percent: 90, level: 2, radii: &[500] },
];

/// The stage that starts now, given the health percentage and the deepest stage level reached so far.
pub fn next_stage(health_percent: u32, reached_level: u8) -> Option<&'static StoneStage> {
    STONE_STAGES.iter().find(|stage| health_percent <= stage.percent && reached_level < stage.level)
}

#[cfg(test)]
#[path = "../../../tests/unit/game/metin_stone.rs"]
mod tests;
