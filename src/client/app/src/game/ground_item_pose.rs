//! How an item lies on the ground and how it gets there (`CPythonItem::CreateItem` and
//! `TGroundItemInstance::Update`): it appears a metre up, tumbles for a third of a second and comes to rest flat
//! (its thinnest side up or down), turned a random way and leaning with the slope. Pure: the model's box, the
//! slope and a seed go in, a model matrix comes out, so every client run shows the same item the same way.

use glam::{Mat4, Quat, Vec3};

/// How long an item falls before it rests (`dwEndTime = dwStartTime + 300`).
pub const DROP_SECONDS: f32 = 0.3;
/// How far above its resting place the fall starts, in centimetres.
const DROP_START_HEIGHT: f32 = 100.0;
/// The middle of a resting item is this far above the ground (centimetres), so flat items do not sink into it.
pub const REST_HEIGHT_ABOVE_GROUND: f32 = 10.0;
/// Tumbling speed: radians per second of fall that is still left (the original's 0.03 per millisecond).
const TUMBLE_RADIANS_PER_REMAINING_SECOND: f32 = 30.0;

/// A fraction in 0..1 that depends only on `seed` and `stream` (different streams of one seed are unrelated).
fn seeded_fraction(seed: u32, stream: u32) -> f32 {
    // The finishing steps of MurmurHash3: every input bit changes every output bit.
    let mut hash = seed ^ stream.wrapping_mul(0x9E37_79B9);
    hash = (hash ^ (hash >> 16)).wrapping_mul(0x85EB_CA6B);
    hash = (hash ^ (hash >> 13)).wrapping_mul(0xC2B2_AE35);
    hash ^= hash >> 16;
    // The top 24 bits fit a float exactly.
    (hash >> 8) as f32 / (1u32 << 24) as f32
}

/// Where one ground item rests and how it tumbles on the way down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundItemPose {
    /// Model space to the item's resting attitude.
    resting_orientation: Quat,
    /// The horizontal axis the item spins around while it falls.
    tumble_axis: Vec3,
    /// The middle of the model's box; the item is placed and turned around it.
    center: Vec3,
}

impl GroundItemPose {
    /// The pose of a model with the box `bounds` (minimum, maximum; model space) on ground whose surface looks
    /// along `ground_normal`. `seed` (the item's vid) picks which flat side is up and the way the item is turned.
    pub fn new(bounds: (Vec3, Vec3), ground_normal: Vec3, seed: u32) -> Self {
        let (minimum, maximum) = bounds;
        let extent = maximum - minimum;
        let thinnest_axis = (0..3).min_by(|first, second| extent[*first].total_cmp(&extent[*second])).unwrap_or(2);
        let mut upward_side = Vec3::ZERO;
        upward_side[thinnest_axis] = if seeded_fraction(seed, 0) < 0.5 { 1.0 } else { -1.0 };
        let lay_flat = Quat::from_rotation_arc(upward_side, Vec3::Z);
        let turn_radians = seeded_fraction(seed, 1) * std::f32::consts::TAU;
        let lean_with_slope = Quat::from_rotation_arc(Vec3::Z, ground_normal.try_normalize().unwrap_or(Vec3::Z));
        Self {
            resting_orientation: lean_with_slope * Quat::from_rotation_z(turn_radians) * lay_flat,
            tumble_axis: Vec3::new(turn_radians.sin(), turn_radians.cos(), 0.0),
            center: (minimum + maximum) * 0.5,
        }
    }

    /// Model space to drawn space, `age_seconds` after the item appeared over `ground_point` (drawn space, on the
    /// ground).
    pub fn model_matrix(&self, ground_point: Vec3, age_seconds: f32) -> Mat4 {
        let progress = (age_seconds / DROP_SECONDS).clamp(0.0, 1.0);
        // 0 when the fall starts, 1 when it ends, dipping below 0 in between: the item rises a little first.
        let settled = progress * (3.0 * progress - 2.0);
        let lift = DROP_START_HEIGHT * (1.0 - settled);
        let remaining_seconds = DROP_SECONDS * (1.0 - progress);
        let tumble = Quat::from_axis_angle(self.tumble_axis, remaining_seconds * TUMBLE_RADIANS_PER_REMAINING_SECOND * (settled - 1.0));
        let middle = ground_point + Vec3::Z * (REST_HEIGHT_ABOVE_GROUND + lift);
        Mat4::from_translation(middle) * Mat4::from_quat(tumble * self.resting_orientation) * Mat4::from_translation(-self.center)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/ground_item_pose.rs"]
mod tests;
