//! Companions: animals that go with a player, a pet (original `CPetActor::_UpdateFollowAI`) or the mount the player got off
//! (original `CHARACTER::StateHorse`, the horse beside its owner).
//!
//! The two follow in different ways. A pet looks at its owner every half second, on its way too, and corrects its course. A mount
//! picks a place beside its owner (ahead of an owner who walks, and on another side every time), goes there, rests a moment and
//! only then looks again.
//!
//! The rules of how one follows are here; the animal itself is a [`crate::non_player::NonPlayer`] the
//! [`crate::population::Population`] owns and leads, and the connection of the owner keeps a [`SummonedCompanion`]. When
//! one comes and goes is decided in [`crate::pets`] and [`crate::mounts`].

use std::sync::Arc;

use hyunasf_protocol::generated::constants::MOB_RANK_BOSS;
use hyunasf_protocol::wire::FixedCString;

use crate::mob_ai;
use crate::motion_data::MobMotion;
use crate::service_context::ServiceContext;
use crate::world::Heading;

/// How often a companion looks where its owner is (original: half a second for the horse; for a pet a beat of 250 ms that
/// acts when 400 ms have passed).
pub const FOLLOW_INTERVAL_MS: u32 = 500;
/// A companion appears at most this far from its owner, to every side.
pub const APPEAR_SPREAD_UNITS: i32 = 100;
/// The moving speed clients are told for every pet (original `EncodeInsertPacket`); its walks take the time of the
/// speed in the mob table all the same.
const SHOWN_PET_MOVING_SPEED: u8 = 150;
/// Farther away than this (original `RESPAWN_DISTANCE` of the pets) a companion does not walk, it is simply there. The
/// horse of the original had no such rule; here it needs one, because its owner may be taken somewhere else on the spot.
const REAPPEAR_DISTANCE_UNITS: f32 = 4_500.0;
/// Clients put the name of the race, in their own language, in the place of this mark.
const RACE_NAME_MARK: &str = "@NPCNAME@";
/// From how far away a pet walks after its owner, from where on it runs, and how far from the owner it stops (original
/// `START_FOLLOW_DISTANCE`, `START_RUN_DISTANCE` and `APPROACH` of the pets).
const PET_START_FOLLOWING_UNITS: f32 = 300.0;
const PET_START_RUNNING_UNITS: f32 = 900.0;
const PET_APPROACH_UNITS: f32 = 200.0;
/// From how far away a mount goes after its owner, and beyond which distance it takes to running (original `StateHorse`:
/// `START_FOLLOW_DISTANCE`, `START_RUN_DISTANCE`).
pub const MOUNT_START_FOLLOWING_UNITS: f32 = 400.0;
pub const MOUNT_START_RUNNING_UNITS: f32 = 700.0;
/// How far from its owner a mount stops (original `MIN_APPROACH` to `MAX_APPROACH`).
const MOUNT_APPROACH_UNITS: std::ops::RangeInclusive<i32> = 150..=300;
/// How often the original looks whether a stroll is over (4 pulses, set by `Goto`); for the way to the owner it is
/// [`FOLLOW_INTERVAL_MS`].
pub const STROLL_BEAT_MS: u32 = 160;
/// Whole seconds an animal stands where it arrived before it looks at its owner again (original: the end of `StateMove`).
const REST_AFTER_ARRIVAL_SECONDS: std::ops::RangeInclusive<u32> = 1..=3;
/// An animal picks another side of its owner when the last time is longer ago than this; the shorter time counts when it is
/// farther away than its attack range and [`CHANGE_SIDE_FAR_UNITS`] (original `AI_CHANGE_ATTACK_POISITION_*`).
const CHANGE_SIDE_NEAR_MS: u32 = 10_000;
const CHANGE_SIDE_FAR_MS: u32 = 1_000;
const CHANGE_SIDE_FAR_UNITS: i32 = 100;
/// Closer than this to where it is going it stays more or less on the side it comes from (original `Follow`).
const KEEPS_SIDE_WITHIN_UNITS: f32 = 500.0;
/// How far a side is off the one it comes from: two throws of this many degrees added up.
const SIDE_TURN_DEGREES: std::ops::RangeInclusive<i32> = -90..=90;
/// An animal that gains less than this on its owner (units per second) does not reckon where they would meet, nor when the owner
/// would be farther than [`FARTHEST_MEETING_UNITS`] by then (original `Follow`).
const SLOWEST_GAIN: f32 = 0.1;
const FARTHEST_MEETING_UNITS: f32 = 100_000.0;
/// Pause between two strolls of a mount and how far one goes (original `StateHorse`).
const STROLL_PAUSE_MS: std::ops::RangeInclusive<u32> = 5_000..=12_000;
const STROLL_DISTANCE_UNITS: std::ops::RangeInclusive<i32> = 200..=400;
/// The pace of a mount the server has no motion data for (47 of the 137 animals): what most of the others have. The original
/// let them run at 300, slower than their owner on foot (450), who would lose them all the time.
const MOUNT_FALLBACK_MOTION: MobMotion = MobMotion { run_speed: 741.0, walk_speed: 292.0, attack_duration_ms: 0 };

/// What an animal is to the player it goes with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionKind {
    Pet,
    /// The mount its owner wears but does not sit on.
    Mount,
}

impl CompanionKind {
    /// The moving speed clients are told, when it is not the one of the mob table.
    pub fn shown_moving_speed(self) -> Option<u8> {
        (self == Self::Pet).then_some(SHOWN_PET_MOVING_SPEED)
    }

    /// How fast it moves, given what the motion data says about its race.
    pub fn motion(self, of_race: MobMotion) -> MobMotion {
        if self == Self::Mount && of_race == MobMotion::default() { MOUNT_FALLBACK_MOTION } else { of_race }
    }
}

/// The name above a companion (original `CPetActor::SetName`, `HorseSummon`): its owner's and its race's.
pub fn companion_name(owner_name: &str) -> FixedCString<25> {
    FixedCString::from_text(&format!("{owner_name} - {RACE_NAME_MARK}"))
}

/// What a pet does when it looks where its owner is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowStep {
    /// Close enough.
    Stay,
    Walk { to: (i32, i32) },
    Run { to: (i32, i32) },
    /// Too far away (or on another map) to walk: it is simply there.
    Reappear { at: (i32, i32) },
}

/// Whether a companion is so far from its owner that it does not walk there.
pub fn is_left_behind(companion: (i32, i32), owner: (i32, i32)) -> bool {
    mob_ai::distance(companion, owner) >= REAPPEAR_DISTANCE_UNITS
}

/// Original `_UpdateFollowAI`. The pet stops short of the owner. (The original lets it reappear behind the owner's back; here
/// it is the side the pet comes from.)
pub fn pet_follow_step(pet: (i32, i32), owner: (i32, i32), same_map: bool) -> FollowStep {
    let distance = mob_ai::distance(pet, owner);
    let beside_owner = mob_ai::approach_point(pet, owner, PET_APPROACH_UNITS, f32::MAX);
    if !same_map || is_left_behind(pet, owner) {
        FollowStep::Reappear { at: beside_owner }
    } else if distance >= PET_START_RUNNING_UNITS {
        FollowStep::Run { to: beside_owner }
    } else if distance >= PET_START_FOLLOWING_UNITS {
        FollowStep::Walk { to: beside_owner }
    } else {
        FollowStep::Stay
    }
}

/// How far from its owner a mount stops this time.
pub fn mount_approach_distance(random: &mut fastrand::Rng) -> f32 {
    random.i32(MOUNT_APPROACH_UNITS) as f32
}

/// How long a mount stands where it arrived.
pub fn rest_after_arrival_ms(random: &mut fastrand::Rng) -> u32 {
    random.u32(REST_AFTER_ARRIVAL_SECONDS) * 1_000
}

/// Where a mount at `mount` with the speed `own_speed` meets its owner (original `CHARACTER::Follow`): ahead of an owner who
/// walks, but never farther away than the owner is now; an owner who stands or is too fast is where it is.
pub fn meeting_point(mount: (i32, i32), own_speed: f32, owner: (i32, i32), owner_heading: Option<Heading>) -> (i32, i32) {
    let distance = mob_ai::distance(mount, owner);
    let Some(Heading { direction, speed }) = owner_heading.filter(|_| distance > 0.0) else { return owner };
    // 1 when the owner walks straight away from the mount, -1 when it comes straight to it.
    let cosine = ((owner.0 - mount.0) as f32 * direction.0 + (owner.1 - mount.1) as f32 * direction.1) / distance;
    let gain = own_speed - speed * cosine;
    if gain < SLOWEST_GAIN {
        return owner;
    }
    let owner_goes_on = distance / gain * speed;
    if owner_goes_on > FARTHEST_MEETING_UNITS {
        return owner;
    }
    let meeting = (owner.0 + (direction.0 * owner_goes_on) as i32, owner.1 + (direction.1 * owner_goes_on) as i32);
    mob_ai::approach_point(mount, meeting, 0.0, distance)
}

/// Whether a mount that goes to its owner picks another side to stop at (original `IsChangeAttackPosition` and the rank check of
/// `CHARACTER::Follow`: bosses always come straight). `since_last_change_ms` is `None` when it never did.
pub fn changes_side(distance_to_owner: f32, attack_range: i32, rank: u8, since_last_change_ms: Option<u32>) -> bool {
    let pause_ms = if distance_to_owner > (CHANGE_SIDE_FAR_UNITS + attack_range) as f32 { CHANGE_SIDE_FAR_MS } else { CHANGE_SIDE_NEAR_MS };
    u32::from(rank) < MOB_RANK_BOSS && since_last_change_ms.is_none_or(|elapsed_ms| elapsed_ms > pause_ms)
}

/// Where a mount stops that goes to its owner at `aim`: `approach_distance` away, straight on its way or at a random side
/// (original, second half of `CHARACTER::Follow`). `None` when it is that close already. The original throws again, up to 15 times,
/// when nobody can walk at the side it picked; this server does not read that part of the maps.
pub fn place_beside(mount: (i32, i32), aim: (i32, i32), approach_distance: f32, changes_side: bool, random: &mut fastrand::Rng) -> Option<(i32, i32)> {
    let distance = mob_ai::distance(mount, aim);
    if distance <= approach_distance {
        return None;
    }
    if !changes_side {
        return Some(mob_ai::approach_point(mount, aim, approach_distance, f32::MAX));
    }
    let degrees = if distance < KEEPS_SIDE_WITHIN_UNITS {
        i32::from(mob_ai::facing_degrees(aim, mount)) + random.i32(SIDE_TURN_DEGREES) + random.i32(SIDE_TURN_DEGREES)
    } else {
        random.i32(0..360)
    };
    let angle = (degrees as f32).to_radians();
    Some((aim.0 + (angle.sin() * approach_distance) as i32, aim.1 + (angle.cos() * approach_distance) as i32))
}

/// Where a stroll from `position` leads and how long the animal rests until the next one (original `StateHorse`, second
/// half).
pub fn plan_stroll(position: (i32, i32), random: &mut fastrand::Rng) -> ((i32, i32), u32) {
    let (angle, distance) = (random.f32() * std::f32::consts::TAU, random.i32(STROLL_DISTANCE_UNITS) as f32);
    let destination = (position.0 + (angle.cos() * distance) as i32, position.1 + (angle.sin() * distance) as i32);
    (destination, random.u32(STROLL_PAUSE_MS))
}

/// How long a mount that just appeared stands before its first stroll. **On purpose not the original**, whose horse set out
/// after half a second: here it would turn away the moment its rider is off (the user's wish of 2026-12-24).
pub fn first_stroll_pause_ms(random: &mut fastrand::Rng) -> u32 {
    random.u32(STROLL_PAUSE_MS)
}

/// The companion of a connection. It leaves the world when this is dropped, however the connection ends.
pub struct SummonedCompanion {
    context: Arc<ServiceContext>,
    vid: u32,
}

impl SummonedCompanion {
    pub fn new(context: Arc<ServiceContext>, vid: u32) -> Self {
        Self { context, vid }
    }

    pub fn vid(&self) -> u32 {
        self.vid
    }
}

impl Drop for SummonedCompanion {
    fn drop(&mut self) {
        // A poisoned lock means the process is going down; a second panic here would only hide the first.
        if let Ok(mut population) = self.context.population.lock() {
            population.dismiss_companion(&self.context.world, self.vid);
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/companions.rs"]
mod tests;
