//! The health of a player character, shared between the connection that owns the character and the world tick
//! that lets monsters hit it (original `m_points.hp` plus the dead state).
//!
//! Monsters live in the world tick and players live in their connections; the vitals are the one thing both
//! change, so they sit behind a small lock of their own. Nothing here is held across an `.await`.

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VitalsSnapshot {
    pub hit_points: i64,
    pub max_hit_points: i64,
    pub dead: bool,
}

/// How long a revived character cannot be hurt, and looks half invisible (the user's wish; the original used 5).
pub const REVIVE_PROTECTION: Duration = Duration::from_secs(3);

/// What a hit did to the vitals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VitalsHit {
    pub hit_points: i64,
    /// This very hit killed the character.
    pub killed: bool,
}

/// How much an item moved a maximum: from `before` to `after` (original `fRatio` of `ApplyPoint`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaximumRatio {
    pub before: i64,
    pub after: i64,
}

impl MaximumRatio {
    /// `value` in the same proportion. The *change* is rounded towards zero as in the original, so somebody alive
    /// never ends at zero. Counted in whole numbers: a full bar stays exactly full (the original used `float`).
    pub fn of(self, value: i64) -> i64 {
        if self.before <= 0 {
            return value;
        }
        value + value * (self.after - self.before) / self.before
    }
}

#[derive(Debug)]
pub struct Vitals {
    state: Mutex<VitalsSnapshot>,
    /// After a revival nobody can hurt the character for a few seconds (original `AFF_REVIVE_INVISIBLE`).
    protected_until: Mutex<Option<Instant>>,
    /// When the character died, while it is dead.
    died_at: Mutex<Option<Instant>>,
    /// When a monster last struck the character.
    struck_at: Mutex<Option<Instant>>,
}

impl Vitals {
    pub fn new(hit_points: i64, max_hit_points: i64) -> Self {
        let hit_points = hit_points.clamp(0, max_hit_points);
        Self { state: Mutex::new(VitalsSnapshot { hit_points, max_hit_points, dead: false }), protected_until: Mutex::new(None), died_at: Mutex::new(None), struck_at: Mutex::new(None) }
    }

    pub fn snapshot(&self) -> VitalsSnapshot {
        *self.state.lock().expect("vitals poisoned")
    }

    pub fn is_dead(&self) -> bool {
        self.snapshot().dead
    }

    /// The most hit points the character can have changed (level up, new armor, ...).
    pub fn set_maximum(&self, max_hit_points: i64) {
        let mut state = self.state.lock().expect("vitals poisoned");
        state.max_hit_points = max_hit_points;
        state.hit_points = state.hit_points.min(max_hit_points);
    }

    /// The maximum changed through what an item gives: the current value moves with it, `ratio` is what the item made
    /// of the maximum. The dead stay at zero.
    pub fn set_maximum_in_proportion(&self, max_hit_points: i64, ratio: MaximumRatio) {
        let mut state = self.state.lock().expect("vitals poisoned");
        state.max_hit_points = max_hit_points;
        let hit_points = if state.dead { state.hit_points } else { ratio.of(state.hit_points) };
        state.hit_points = hit_points.min(max_hit_points);
    }

    /// How long ago the character died; `None` while it lives.
    pub fn time_since_death(&self) -> Option<Duration> {
        self.died_at.lock().expect("vitals poisoned").map(|died_at| died_at.elapsed())
    }

    /// Whether the character is within the protection that follows a revival.
    pub fn is_protected(&self) -> bool {
        self.protected_until.lock().expect("vitals poisoned").is_some_and(|until| Instant::now() < until)
    }

    /// The character gives up its protection (original `RemoveAffect(AFFECT_REVIVE_INVISIBLE)`). Whether there was one left.
    pub fn end_protection(&self) -> bool {
        self.protected_until.lock().expect("vitals poisoned").take().is_some_and(|until| Instant::now() < until)
    }

    /// Somebody struck the character, whether it hurt or not.
    pub fn note_blow(&self) {
        *self.struck_at.lock().expect("vitals poisoned") = Some(Instant::now());
    }

    /// How long ago somebody last struck the character.
    pub fn time_since_blow(&self) -> Option<Duration> {
        self.struck_at.lock().expect("vitals poisoned").map(|struck_at| struck_at.elapsed())
    }

    /// A hit. The character dies at zero hit points; a dead or protected character takes no damage (`None`).
    pub fn take_damage(&self, amount: i64) -> Option<VitalsHit> {
        if self.is_protected() {
            return None;
        }
        let mut state = self.state.lock().expect("vitals poisoned");
        if state.dead {
            return None;
        }
        state.hit_points = (state.hit_points - amount.max(0)).max(0);
        state.dead = state.hit_points == 0;
        if state.dead {
            *self.died_at.lock().expect("vitals poisoned") = Some(Instant::now());
        }
        Some(VitalsHit { hit_points: state.hit_points, killed: state.dead })
    }

    /// Natural recovery: adds hit points up to the maximum and returns how many were really added. The dead
    /// do not recover.
    pub fn recover(&self, amount: i64) -> i64 {
        let mut state = self.state.lock().expect("vitals poisoned");
        if state.dead {
            return 0;
        }
        let added = amount.clamp(0, state.max_hit_points - state.hit_points);
        state.hit_points += added;
        added
    }

    /// Back to life with the given hit points (original `RestartAtSamePos` / `RestartAtTown`), protected from
    /// harm for `protection`.
    pub fn revive(&self, hit_points: i64, protection: Duration) {
        *self.protected_until.lock().expect("vitals poisoned") = Some(Instant::now() + protection);
        let mut state = self.state.lock().expect("vitals poisoned");
        state.hit_points = hit_points.clamp(1, state.max_hit_points.max(1));
        state.dead = false;
        *self.died_at.lock().expect("vitals poisoned") = None;
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/vitals.rs"]
mod tests;
