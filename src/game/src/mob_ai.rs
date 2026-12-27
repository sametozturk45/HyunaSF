//! The decisions of a fighting monster, as small pure functions (original `char_state.cpp`: `StateBattle`,
//! `__CHARACTER_GotoNearTarget`, `FindVictim`). The monster itself (`non_player.rs`) keeps the state; these
//! functions only answer questions about distances, targets and the next step.

use crate::motion_data::calculate_duration;
use crate::world::PlayerSnapshot;

/// A target farther than this from the monster is given up (original: 4000).
pub const LEASH_DISTANCE_UNITS: f32 = 4_000.0;
/// A monster strikes when the target is within its attack range times this (original `* 1.15`).
pub const ATTACK_RANGE_TOLERANCE: f32 = 1.15;
/// Attack range of monsters whose table has none.
pub const DEFAULT_ATTACK_RANGE_UNITS: i32 = 150;
/// The longest single run towards a target; the monster re-aims after every one.
pub const MAXIMUM_CHASE_STEP_UNITS: f32 = 1_500.0;
/// A running monster re-aims when its target moved this far from where the run was aimed at.
pub const REAIM_DISTANCE_UNITS: f32 = 200.0;
/// ... but not more often than this.
pub const REAIM_INTERVAL_MS: u32 = 500;
/// How often an idle aggressive monster looks around for somebody to attack.
pub const TARGET_SCAN_INTERVAL_MS: u32 = 1_000;
/// Time between two strikes at the standard attack speed of 100.
const BASE_ATTACK_INTERVAL_MS: u32 = 2_000;
/// The shortest time between two strikes, however fast the monster is.
const MINIMUM_ATTACK_INTERVAL_MS: u32 = 400;
/// Sight of aggressive monsters whose table has none.
pub const DEFAULT_AGGRESSIVE_SIGHT_UNITS: i32 = 1_500;

/// A walk somebody is on, a monster or a player; where it ends is the walker's own place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkPath {
    pub from: (i32, i32),
    pub started_ms: u32,
    pub duration_ms: u32,
}

impl WalkPath {
    pub fn is_underway(&self, now_ms: u32) -> bool {
        now_ms.wrapping_sub(self.started_ms) < self.duration_ms
    }

    /// Where the walker is on its way to `destination` (original `StateMove`).
    pub fn position(&self, destination: (i32, i32), now_ms: u32) -> (i32, i32) {
        if !self.is_underway(now_ms) {
            return destination;
        }
        let progress = now_ms.wrapping_sub(self.started_ms) as f32 / self.duration_ms as f32;
        (self.from.0 + ((destination.0 - self.from.0) as f32 * progress) as i32, self.from.1 + ((destination.1 - self.from.1) as f32 * progress) as i32)
    }
}

pub fn distance(from: (i32, i32), to: (i32, i32)) -> f32 {
    (((to.0 - from.0) as f32).powi(2) + ((to.1 - from.1) as f32).powi(2)).sqrt()
}

/// The nearest living player on the same map within `sight` units (original `FuncFindMobVictim`). Nobody notices a player
/// who just stood up, is camouflaged or is invisible.
pub fn nearest_target(map_index: i32, position: (i32, i32), sight: i32, players: &[PlayerSnapshot]) -> Option<&PlayerSnapshot> {
    players
        .iter()
        .filter(|player| player.map_index == map_index && !player.vitals.is_dead() && !player.vitals.is_protected() && !player.is_hidden)
        .map(|player| (distance(position, (player.x, player.y)), player))
        .filter(|(player_distance, _)| *player_distance <= sight as f32)
        .min_by(|(first, _), (second, _)| first.total_cmp(second))
        .map(|(_, player)| player)
}

/// Where a chasing monster runs to: along the line to the target, stopping `stop_distance` short of it and never
/// farther than `maximum_step` in one go.
pub fn approach_point(from: (i32, i32), to: (i32, i32), stop_distance: f32, maximum_step: f32) -> (i32, i32) {
    let full = distance(from, to);
    let travel = (full - stop_distance).clamp(0.0, maximum_step);
    if full <= f32::EPSILON || travel <= 0.0 {
        return from;
    }
    let ratio = travel / full;
    (from.0 + ((to.0 - from.0) as f32 * ratio) as i32, from.1 + ((to.1 - from.1) as f32 * ratio) as i32)
}

/// The facing from one place to another in the convention of the game (original `GetDegreeFromPosition`): 0 points
/// along +y, and the angle grows towards +x (east is 90).
pub fn facing_degrees(from: (i32, i32), to: (i32, i32)) -> u16 {
    ((to.0 - from.0) as f32).atan2((to.1 - from.1) as f32).to_degrees().rem_euclid(360.0) as u16
}

/// Pause between two strikes (original `StateBattle`): at least the time the attack motion takes, and at least
/// two seconds scaled by the attack speed.
pub fn attack_interval_ms(attack_speed: i16, attack_motion_ms: u32) -> u32 {
    let paced = calculate_duration(i32::from(attack_speed), BASE_ATTACK_INTERVAL_MS as i32).max(0) as u32;
    paced.max(attack_motion_ms).max(MINIMUM_ATTACK_INTERVAL_MS)
}

#[cfg(test)]
#[path = "../../../tests/unit/game/mob_ai.rs"]
mod tests;
