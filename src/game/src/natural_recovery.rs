//! The hit points and spell points a player character gets back on its own (original `recovery_event` for a player and the
//! plain branch of `CHARACTER::DistributeSP`).
//!
//! Every [`RECOVERY_INTERVAL`] the character gains a share of its maximum that depends on what it was doing in the last
//! three seconds: the least of both while it fights, the most while it stands still. Shamans and the Sura of the second skill
//! group, who live by their magic, get more spell points. The connection owns the clock, the character the points; here are the rules.

use std::time::Duration;

use tokio::time::Instant;

use crate::job::CharacterJob;

/// How often a character recovers on its own (original `PASSES_PER_SEC(3)`).
pub const RECOVERY_INTERVAL: Duration = Duration::from_secs(3);
/// An attack or a step younger than this still counts (original `< 3000` milliseconds).
const RECENT: Duration = Duration::from_secs(3);
/// The skill group of the Sura that recovers like a shaman.
const MAGIC_SURA_SKILL_GROUP: u8 = 2;

/// What the character was doing lately; an attack outweighs a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Attacking,
    Moving,
    Resting,
}

/// When the character last attacked and last moved (original `m_dwLastAttackTime`, `m_dwLastMoveTime`).
#[derive(Debug, Default)]
pub struct ActivityClock {
    last_attack: Option<Instant>,
    /// The end of the last walk: it lies ahead while the character is still on its way.
    last_move: Option<Instant>,
}

impl ActivityClock {
    /// Original `OnMove(true)`: a swing, a hit, a curse.
    pub fn attacked(&mut self, now: Instant) {
        self.last_attack = Some(now);
        self.last_move = Some(now);
    }

    /// Original `OnMove()`: the character moved, or set out on a walk that takes `duration`.
    pub fn moved(&mut self, now: Instant, duration: Duration) {
        self.last_move = Some(now + duration);
    }

    /// The character stands: a walk it was still on ends here.
    pub fn stopped(&mut self, now: Instant) {
        self.last_move = self.last_move.map(|last_move| last_move.min(now));
    }

    /// What counts at `now`. `since_blow` is how long ago somebody struck the character: that counts as a move (original
    /// `pkVictim->OnMove()` in `CHARACTER::Attack`).
    pub fn activity(&self, now: Instant, since_blow: Option<Duration>) -> Activity {
        let is_recent = |moment: Option<Instant>| moment.is_some_and(|moment| now.saturating_duration_since(moment) < RECENT);
        if is_recent(self.last_attack) {
            Activity::Attacking
        } else if is_recent(self.last_move) || since_blow.is_some_and(|elapsed| elapsed < RECENT) {
            Activity::Moving
        } else {
            Activity::Resting
        }
    }
}

/// Who recovers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recoverer {
    pub job: CharacterJob,
    pub skill_group: u8,
    pub max_spell_points: i64,
    pub has_full_hit_points: bool,
    /// Original `POINT_SP_REGEN`: percent more.
    pub regeneration_percent: i64,
}

/// What every recovery of hit points gives before the share of the maximum.
const HIT_POINT_BASE: i64 = 15;
/// The percent of the maximum hit points (original `aiRecoveryPercents`: its first entry, and all the others).
const HIT_POINT_PERCENT_IN_MOTION: i64 = 1;
const HIT_POINT_PERCENT_AT_REST: i64 = 5;

/// The hit points of one recovery (original `recovery_event`). An attack counts as a move. `regeneration_percent` is the
/// original `POINT_HP_REGEN`. The caller stops at the maximum.
pub fn hit_points(max_hit_points: i64, regeneration_percent: i64, activity: Activity) -> i64 {
    let percent = if activity == Activity::Resting { HIT_POINT_PERCENT_AT_REST } else { HIT_POINT_PERCENT_IN_MOTION };
    let amount = HIT_POINT_BASE + max_hit_points * percent / 100;
    amount + amount * regeneration_percent / 100
}

/// The spell points of one recovery (original `DistributeSP`, whole numbers throughout). The caller stops at the maximum.
pub fn spell_points(recoverer: &Recoverer, activity: Activity) -> i64 {
    let maximum = recoverer.max_spell_points;
    let lives_by_magic = recoverer.job == CharacterJob::Shaman || (recoverer.job == CharacterJob::Sura && recoverer.skill_group == MAGIC_SURA_SKILL_GROUP);
    let amount = match (lives_by_magic, activity) {
        (true, Activity::Attacking) => 2 + maximum / 100,
        (true, Activity::Moving) => 3 + maximum * 2 / 100,
        (true, Activity::Resting) => 10 + maximum * 3 / 100,
        (false, Activity::Attacking) => 2 + maximum / 200,
        (false, Activity::Moving) => 2 + maximum / 100,
        // The wounded get no more than on a walk.
        (false, Activity::Resting) if !recoverer.has_full_hit_points => 2 + maximum / 100,
        (false, Activity::Resting) => 9 + maximum / 100,
    };
    amount + amount * recoverer.regeneration_percent / 100
}

#[cfg(test)]
#[path = "../../../tests/unit/game/natural_recovery.rs"]
mod tests;
