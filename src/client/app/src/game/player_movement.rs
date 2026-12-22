//! How the played character walks. As in the old client the character's position is decided here, on the client:
//! the keys or a clicked destination move it every frame, blocked ground stops it, and the server is told where
//! the character is so that everybody else can see it walk.

use glam::Vec2;

use super::world_state::{DEGREES_PER_ROTATION_UNIT, facing_of_direction};

/// How far one play of a player's run animation carries the character and how long it lasts (the `Accumulation`
/// and `MotionDuration` of `pc/*/general/run.msa`; the same for every job): 450 cm per second at speed 100.
pub const RUN_DISTANCE_PER_CYCLE: f32 = 300.0;
pub const RUN_CYCLE_SECONDS: f32 = 2.0 / 3.0;
/// The moving speed point at which the run plays at its own pace.
pub const NORMAL_MOVING_SPEED: f32 = 100.0;
/// Seconds between two position reports while walking.
pub const REPORT_INTERVAL_SECONDS: f64 = 0.2;
/// Closer than this to the clicked destination counts as arrived (centimetres).
const ARRIVAL_DISTANCE: f32 = 5.0;

/// Centimetres per second a player runs with the given moving speed point.
pub fn run_speed(moving_speed_point: f32) -> f32 {
    RUN_DISTANCE_PER_CYCLE / RUN_CYCLE_SECONDS * (moving_speed_point.max(1.0) / NORMAL_MOVING_SPEED)
}

/// Centimetres per second a rider covers with the given moving speed point on a mount whose run carries it
/// `mount_run_speed` centimetres per second: a rider is moved by its mount, not by its own legs
/// (`CActorInstance::AccumulationMovement`).
pub fn riding_speed(mount_run_speed: f32, moving_speed_point: f32) -> f32 {
    mount_run_speed * (moving_speed_point.max(1.0) / NORMAL_MOVING_SPEED)
}

/// What the player wants this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MovementIntent {
    /// Direction of the held movement keys in game world axes (need not be unit length); zero when none is held.
    pub direction: Vec2,
    /// A newly clicked place to walk to.
    pub new_destination: Option<Vec2>,
}

/// What the server has to be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementReport {
    /// The character is walking and is at this place now.
    Walking { x: i32, y: i32, rotation: u8 },
    /// The character stopped here.
    Stopped { x: i32, y: i32, rotation: u8 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerMovement {
    /// Game world position in centimetres.
    pub position: Vec2,
    pub facing_degrees: f32,
    destination: Option<Vec2>,
    is_moving: bool,
    last_report_at: f64,
}

impl PlayerMovement {
    pub fn new(position: Vec2, facing_degrees: f32) -> Self {
        Self { position, facing_degrees, destination: None, is_moving: false, last_report_at: f64::NEG_INFINITY }
    }

    pub fn is_moving(&self) -> bool {
        self.is_moving
    }

    pub fn destination(&self) -> Option<Vec2> {
        self.destination
    }

    /// Forgets the place the character was walking to; the next [`Self::advance`] stops it and reports that.
    pub fn clear_destination(&mut self) {
        self.destination = None;
    }

    /// Stops the character where it is without a report (an attack starts here, and the attack's own packet
    /// tells the server where the character stands).
    pub fn halt(&mut self) {
        self.destination = None;
        self.is_moving = false;
    }

    /// Stops the character where it is. Returns what to tell the server: that it stopped, when it was walking.
    pub fn stop(&mut self, now: f64) -> Option<MovementReport> {
        self.destination = None;
        std::mem::take(&mut self.is_moving).then(|| self.standing_report(now))
    }

    /// Puts the character somewhere else without a report (something other than the player's hand moves it: it
    /// is led to its partner for an emotion). It stands there.
    pub fn place(&mut self, position: Vec2, facing_degrees: f32) {
        self.halt();
        self.position = position;
        self.facing_degrees = facing_degrees;
    }

    /// What tells the server where the character stands now.
    pub fn standing_report(&mut self, now: f64) -> MovementReport {
        self.last_report_at = now;
        self.report(false)
    }

    /// Moves the character by `step` without a report, when it may stand there (a swing carries it forward; the
    /// packet of the next swing tells the server where it is). Returns whether it moved.
    pub fn carry(&mut self, step: Vec2, may_stand_at: impl Fn(Vec2) -> bool) -> bool {
        let is_allowed = step != Vec2::ZERO && may_stand_at(self.position + step);
        if is_allowed {
            self.position += step;
        }
        is_allowed
    }

    /// Where the character is, in the units of move packets: whole centimetres and the rotation byte.
    pub fn packet_position(&self) -> (i32, i32, u8) {
        (self.position.x.round() as i32, self.position.y.round() as i32, self.rotation_byte())
    }

    /// The facing as the rotation byte of move packets.
    fn rotation_byte(&self) -> u8 {
        (self.facing_degrees.rem_euclid(360.0) / DEGREES_PER_ROTATION_UNIT) as u8
    }

    fn report(&self, walking: bool) -> MovementReport {
        let (x, y, rotation) = self.packet_position();
        if walking { MovementReport::Walking { x, y, rotation } } else { MovementReport::Stopped { x, y, rotation } }
    }

    /// The step from the current position along `step` that the ground allows: the whole step, else sliding along
    /// one axis (so walking into a wall at an angle follows the wall), else none.
    fn allowed_step(&self, step: Vec2, is_walkable: &impl Fn(Vec2) -> bool) -> Option<Vec2> {
        [step, Vec2::new(step.x, 0.0), Vec2::new(0.0, step.y)].into_iter().find(|candidate| *candidate != Vec2::ZERO && is_walkable(self.position + *candidate))
    }

    /// Advances the character by `elapsed_seconds`. `speed` is in centimetres per second, `now` any steady clock in
    /// seconds, `is_walkable` says whether the character may stand at a game world position. Returns what to tell
    /// the server, if anything.
    pub fn advance(&mut self, elapsed_seconds: f32, intent: MovementIntent, speed: f32, now: f64, is_walkable: impl Fn(Vec2) -> bool) -> Option<MovementReport> {
        // Keys take the character over from a clicked destination; a new click replaces the old one.
        if intent.direction != Vec2::ZERO {
            self.destination = None;
        } else if intent.new_destination.is_some() {
            self.destination = intent.new_destination;
        }
        let reach = speed * elapsed_seconds;
        let step = if intent.direction != Vec2::ZERO { Some(intent.direction.normalize() * reach) } else { self.destination.map(|destination| (destination - self.position).clamp_length_max(reach)) };
        let arrived = self.destination.is_some_and(|destination| self.position.distance(destination) <= ARRIVAL_DISTANCE);
        let allowed = step.filter(|step| !arrived && step.length() > f32::EPSILON).and_then(|step| {
            self.facing_degrees = facing_of_direction(step);
            self.allowed_step(step, &is_walkable)
        });

        match allowed {
            Some(step) => {
                self.position += step;
                let started = !self.is_moving;
                self.is_moving = true;
                (started || now - self.last_report_at >= REPORT_INTERVAL_SECONDS).then(|| {
                    self.last_report_at = now;
                    self.report(true)
                })
            }
            None => self.stop(now),
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/player_movement.rs"]
mod tests;
