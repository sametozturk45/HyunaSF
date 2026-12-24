//! Something that flies to a target: an arrow, the bolt of a skill. This module moves it and says how it ends; which
//! object flies, and how it is drawn, is the business of [`flying_objects`](super::flying_objects). Knows no packets,
//! no files and no GPU.
//!
//! Port of `CFlyingInstance` (`GameLib/FlyingInstance.cpp`) and of the trail it draws (`CFlyTrace`,
//! `GameLib/FlyTrace.cpp`). A flying object only shows a shot: what it hurts is decided by the server when the shot
//! is reported. Not ported: `HitOnAnotherMonster` and hitting buildings (`HitOnBackground` sees the ground only).

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::Arc;

use glam::{EulerRot, Mat4, Quat, Vec3};
use hyunasf_assets::formats::effect::fly_data::{FlyData, FlyingAttachment, FlyingTail};

/// The way a flying object points before it is turned to its target.
const REST_DIRECTION: Vec3 = Vec3::NEG_Y;
/// `RollAngle` is counted from here.
const ROLL_START_DEGREES: f32 = -90.0;
/// A parallel flight (`MaintainParallelFlag`) aims this much higher.
const PARALLEL_AIM_RISE: f32 = 50.0;
/// Homing leaves a flight alone that points to its target this closely (squared distance of the two directions).
const HOMING_TOLERANCE: f32 = 0.001;
/// Farther turned than this per step a homing object simply points to its target.
const UNLIMITED_HOMING_DEGREES: f32 = 180.0;
/// A step is played in parts of at most this long, so that a slow frame does not carry the object past its target.
const MAXIMUM_STEP_SECONDS: f32 = 1.0 / 30.0;

/// `FlyType` of an attachment (`FLY_ATTACH_TYPE_*`): how it goes around the line of flight.
mod attachment_path {
    pub const MULTI_LINE: i32 = 2;
    pub const SINE: i32 = 3;
    pub const EXPONENTIAL: i32 = 4;
}

/// What a flying object is on its way to, at this moment (drawn space).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlightAim {
    /// The middle of somebody's body.
    Body(Vec3),
    /// A place; also what is left of a body that is gone.
    Place(Vec3),
}

impl FlightAim {
    pub fn position(self) -> Vec3 {
        match self {
            Self::Body(position) | Self::Place(position) => position,
        }
    }
}

/// What a step of the flight came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlightProgress {
    Flying,
    /// It hit, shows its burst, and flies on (`PierceCount`).
    Pierced,
    /// It hit and is gone; its burst shows.
    Burst,
    /// It flew as far as it can and is gone without a burst.
    Spent,
}

/// The trail behind an attachment: where it was, newest first.
#[derive(Debug, Clone, PartialEq)]
struct Trail {
    tail: FlyingTail,
    /// (seconds since the flight began, place)
    places: VecDeque<(f32, Vec3)>,
}

/// One stretch of a trail between two places the attachment was at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailStretch {
    pub newer: Vec3,
    pub older: Vec3,
    /// Half the width at either end; a trail that is not of rectangular shape runs out to a point.
    pub newer_size: f32,
    pub older_size: f32,
}

#[derive(Debug, Clone)]
pub struct FlyingObject {
    data: Arc<FlyData>,
    position: Vec3,
    rotation: Quat,
    velocity: Vec3,
    acceleration: Vec3,
    /// The turning of the attachments around the object itself (`AngularVelocity`).
    attachment_rotation: Quat,
    remaining_range: f32,
    age_seconds: f32,
    remaining_pierces: i32,
    has_hit_target: bool,
    /// One per attachment of the script; `None` for one without a trail.
    trails: Vec<Option<Trail>>,
}

/// Whether the way from `start` to `end` comes closer to `point` than `distance`.
fn passes_within(start: Vec3, end: Vec3, point: Vec3, distance: f32) -> bool {
    let way = end - start;
    let share = if way.length_squared() > 0.0 { ((point - start).dot(way) / way.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    (start + way * share).distance_squared(point) < distance * distance
}

/// The rotation of `D3DXQuaternionRotationYawPitchRoll`: around Z, then X, then Y.
fn yaw_pitch_roll(yaw_degrees: f32, pitch_degrees: f32, roll_degrees: f32) -> Quat {
    Quat::from_euler(EulerRot::YXZ, yaw_degrees.to_radians(), pitch_degrees.to_radians(), roll_degrees.to_radians())
}

/// Where an attachment is beside the line of flight, `age_seconds` into it (`UpdateAttachInstance`).
fn attachment_offset(attachment: &FlyingAttachment, age_seconds: f32) -> Vec3 {
    let distance = match attachment.fly_type {
        attachment_path::MULTI_LINE => attachment.distance,
        attachment_path::SINE if attachment.period != 0.0 => attachment.amplitude * (age_seconds * TAU / attachment.period).sin(),
        attachment_path::EXPONENTIAL if attachment.period != 0.0 => {
            let progress = age_seconds / attachment.period;
            attachment.amplitude * (-progress).exp() * progress
        }
        _ => return Vec3::ZERO,
    };
    let (sine, cosine) = attachment.roll.to_radians().sin_cos();
    Vec3::new(-sine, 0.0, -cosine) * distance
}

impl FlyingObject {
    /// Sends the object `data` describes from `start` toward `aim`. `spread` (two numbers from -1 to 1) turns a
    /// spreading object (`SpreadingFlag`) away from the straight way.
    pub fn launch(data: Arc<FlyData>, start: Vec3, aim: FlightAim, spread: [f32; 2]) -> Self {
        let mut rotation = yaw_pitch_roll(data.roll_angle + ROLL_START_DEGREES, 0.0, data.cone_angle);
        if data.spreading {
            let sideways = Quat::from_rotation_z(spread[0] * TAU / 6.0);
            let around = Quat::from_axis_angle(REST_DIRECTION, spread[1] * TAU / 2.0);
            rotation = rotation * around * sideways;
        }
        let rise = if data.maintain_parallel { Vec3::Z * PARALLEL_AIM_RISE } else { Vec3::ZERO };
        let direction = (aim.position() + rise - start).try_normalize().unwrap_or(REST_DIRECTION);
        rotation = Quat::from_rotation_arc(REST_DIRECTION, direction) * rotation;
        let trails = data.attachments.iter().map(|attachment| attachment.tail.map(|tail| Trail { tail, places: VecDeque::new() })).collect();
        let mut object = Self {
            position: start,
            rotation,
            velocity: rotation * (REST_DIRECTION * data.initial_velocity),
            acceleration: rotation * Vec3::from(data.acceleration),
            attachment_rotation: Quat::IDENTITY,
            remaining_range: data.range,
            age_seconds: 0.0,
            remaining_pierces: data.pierce_count,
            has_hit_target: false,
            trails,
            data,
        };
        object.lengthen_trails();
        object
    }

    pub fn position(&self) -> Vec3 {
        self.position
    }

    /// Flies `elapsed_seconds` further toward `aim`. `ground_height` tells how high the ground is under a place.
    pub fn advance(&mut self, elapsed_seconds: f32, aim: FlightAim, ground_height: impl Fn(Vec3) -> Option<f32>) -> FlightProgress {
        let mut progress = FlightProgress::Flying;
        let mut remaining_seconds = elapsed_seconds.max(0.0);
        while remaining_seconds > 0.0 {
            let step_seconds = remaining_seconds.min(MAXIMUM_STEP_SECONDS);
            remaining_seconds -= step_seconds;
            match self.step(step_seconds, aim, &ground_height) {
                FlightProgress::Flying => {}
                FlightProgress::Pierced => progress = FlightProgress::Pierced,
                ended => return ended,
            }
        }
        progress
    }

    /// One frame of `CFlyingInstance::Update`.
    fn step(&mut self, step_seconds: f32, aim: FlightAim, ground_height: &impl Fn(Vec3) -> Option<f32>) -> FlightProgress {
        self.age_seconds += step_seconds;
        if let FlightAim::Body(target) = aim
            && self.data.homing
            && self.age_seconds > self.data.homing_start_time
        {
            self.turn_to(target);
        }
        let start = self.position;
        self.velocity += (self.acceleration + Vec3::Z * self.data.gravity) * step_seconds;
        let movement = self.velocity * step_seconds;
        self.remaining_range -= movement.length();
        self.position += movement;
        let turn = Vec3::from(self.data.angular_velocity) * step_seconds;
        self.attachment_rotation = yaw_pitch_roll(turn.y, turn.x, turn.z) * self.attachment_rotation;
        self.lengthen_trails();
        if self.remaining_range < 0.0 {
            return FlightProgress::Spent;
        }
        let reaches_target = passes_within(start, self.position, aim.position(), self.data.bomb_range);
        match aim {
            FlightAim::Place(_) if reaches_target => return FlightProgress::Burst,
            FlightAim::Body(_) if reaches_target && !self.has_hit_target => {
                self.has_hit_target = true;
                if self.remaining_pierces <= 0 {
                    return FlightProgress::Burst;
                }
                self.remaining_pierces -= 1;
                return FlightProgress::Pierced;
            }
            _ => {}
        }
        if self.data.hit_on_background && ground_height(self.position).is_some_and(|height| height > self.position.z) {
            return FlightProgress::Burst;
        }
        FlightProgress::Flying
    }

    /// Turns the flight toward `target`, at most `HomingMaxAngle` to either side (`AdjustDirectionForHoming`).
    fn turn_to(&mut self, target: Vec3) {
        let (Some(wanted), Some(current)) = ((target - self.position).try_normalize(), self.velocity.try_normalize()) else { return };
        if current.distance_squared(wanted) < HOMING_TOLERANCE {
            return;
        }
        let mut turn = Quat::from_rotation_arc(current, wanted);
        if self.data.homing_maximum_angle < UNLIMITED_HOMING_DEGREES {
            // The client compares the angle with half of the turn, so it allows twice as much.
            let (axis, angle) = turn.to_axis_angle();
            turn = Quat::from_axis_angle(axis, angle.min(2.0 * self.data.homing_maximum_angle.to_radians()));
        }
        self.velocity = turn * self.velocity;
        self.acceleration = turn * self.acceleration;
        self.rotation = turn * self.rotation;
    }

    /// Where the attachment `attachment_index` of the script is (its own space to drawn space).
    pub fn attachment_matrix(&self, attachment_index: usize) -> Mat4 {
        let Some(attachment) = self.data.attachments.get(attachment_index) else { return Mat4::from_translation(self.position) };
        let is_beside_the_line = matches!(attachment.fly_type, attachment_path::MULTI_LINE | attachment_path::SINE | attachment_path::EXPONENTIAL);
        // One on the line itself does not take part in the turning, as in the old client.
        let rotation = if is_beside_the_line { self.rotation * self.attachment_rotation } else { self.rotation };
        Mat4::from_rotation_translation(rotation, self.position + rotation * attachment_offset(attachment, self.age_seconds))
    }

    fn lengthen_trails(&mut self) {
        for index in 0..self.trails.len() {
            let place = self.attachment_matrix(index).w_axis.truncate();
            let age_seconds = self.age_seconds;
            if let Some(trail) = &mut self.trails[index] {
                trail.places.push_front((age_seconds, place));
                while trail.places.back().is_some_and(|(seconds, _)| seconds + trail.tail.length < age_seconds) {
                    trail.places.pop_back();
                }
            }
        }
    }

    /// The trails as they are now: the look of each and its stretches, newest first.
    pub fn trails(&self) -> impl Iterator<Item = (FlyingTail, Vec<TrailStretch>)> {
        self.trails.iter().flatten().map(|trail| {
            let size_at = |seconds: f32| if trail.tail.rectangle_shape { trail.tail.size } else { trail.tail.size * (1.0 - (self.age_seconds - seconds) / trail.tail.length).max(0.0) };
            let stretches = trail.places.iter().zip(trail.places.iter().skip(1)).map(|(&(newer_seconds, newer), &(older_seconds, older))| TrailStretch { newer, older, newer_size: size_at(newer_seconds), older_size: size_at(older_seconds) }).collect();
            (trail.tail, stretches)
        })
    }
}

/// The triangles of a stretch as the camera at `eye` looking along `view` sees it, three corners each: a flat band
/// with a point at either end (`CFlyTrace::Render`). Empty for a stretch without length or seen exactly along it.
pub fn trail_triangles(stretch: &TrailStretch, eye: Vec3, view: Vec3) -> Vec<Vec3> {
    let sideways = (stretch.older - stretch.newer).cross(eye - stretch.newer);
    let Some(up) = view.cross(sideways).try_normalize() else { return Vec::new() };
    let right = view.cross(up);
    let (newer, older) = (stretch.newer, stretch.older);
    let (newer_size, older_size) = (stretch.newer_size, stretch.older_size);
    let strip = [newer + up * newer_size, newer - right * newer_size, newer + right * newer_size, older - right * older_size, older + right * older_size, older - up * older_size];
    strip.windows(3).flatten().copied().collect()
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/flying_object.rs"]
mod tests;
