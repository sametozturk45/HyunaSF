//! Which actors a frame can show, themselves or their shadows. The others are neither posed nor drawn: a crowd
//! behind the camera should cost next to nothing. (The old client: `CGraphicObjectInstance::isShow` of its culling
//! manager, which skips deforming and rendering.) Pure: a camera and boxes in, yes or no out.

use glam::{Mat4, Vec3};
use hyunasf_render::{BoundingBox, Camera, ViewVolume};

/// Room around a body for what its box in the bind pose does not hold: a weapon in the hand, a leap, a fall.
const POSE_MARGIN: f32 = 200.0;
/// The same for large bodies, as a share of their longest side.
const POSE_MARGIN_SHARE: f32 = 0.5;
/// How far below an actor's feet its shadow is followed (centimetres): it may stand on a cliff over what is seen.
const SHADOW_DROP: f32 = 3_000.0;
/// The longest shadow that is followed, for a sun near the horizon.
const LONGEST_SHADOW: f32 = 10_000.0;

/// What one frame's camera sees of the actors.
pub struct ActorSight {
    volume: ViewVolume,
    /// From an actor to the far end of the shadow it may cast; zero without a sun.
    shadow_fall: Vec3,
}

impl ActorSight {
    /// `light_travel`: the way the sunlight goes, of any length; `None` when nothing casts a shadow.
    pub fn new(camera: &Camera, light_travel: Option<Vec3>) -> Self {
        let shadow_fall = light_travel.and_then(Vec3::try_normalize).map_or(Vec3::ZERO, |direction| direction * (SHADOW_DROP / (-direction.z).max(f32::EPSILON)).min(LONGEST_SHADOW));
        Self { volume: ViewVolume::of(camera.view_projection_matrix()), shadow_fall }
    }

    /// Whether an actor whose body has the box `bounds` (lowest and highest corner, model space) may be seen, or its
    /// shadow, where `model_matrix` puts it.
    pub fn reaches(&self, (minimum, maximum): (Vec3, Vec3), model_matrix: &Mat4) -> bool {
        let margin = POSE_MARGIN + (maximum - minimum).max_element() * POSE_MARGIN_SHARE;
        self.volume.may_show_moved(&BoundingBox::around([minimum, maximum]).grown_by(margin), model_matrix, self.shadow_fall)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/actor_sight.rs"]
mod tests;
