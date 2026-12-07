//! Where the frame's shadow maps look from. The old client draws everything that casts a shadow twice from the
//! sun's side, into two square depth images centred on what the camera looks at: a wide one and a small, sharp one
//! around the player (`CMapOutdoor::BeginRenderCharacterShadowToTexture3` and `...4`). Surfaces then compare their
//! own depth, seen from the sun, with the images (`shaders/frame.wgsl`). Pure: positions in, matrices out.

use glam::{Mat4, Vec3};

use crate::camera::WORLD_UP;

/// Side of the ground square the wide shadow map covers, in world units (the original's `35000.0f`).
pub const WIDE_SHADOW_SIDE_LENGTH: f32 = 35_000.0;
/// Side of the ground square the local shadow map covers (the original's `6000.0f`).
pub const LOCAL_SHADOW_SIDE_LENGTH: f32 = 6_000.0;
/// Width and height of both shadow maps in texels (`SetShadowTextureSize(2048)`).
pub const SHADOW_MAP_SIDE: u32 = 2048;
/// The shadow maps look from this many times the sun vector away from their target.
const LIGHT_EYE_DISTANCE_FACTOR: f32 = 200_000.0;
const LIGHT_NEAR_PLANE: f32 = 1.0;
const LIGHT_FAR_PLANE: f32 = 300_000.0;
/// The view of a shadow map moves in steps of its side length divided by this, so shadows do not crawl while the
/// camera moves (`CMapOutdoor::SnapShadowSpaceMatrix`).
const SNAP_STEPS_PER_SIDE: f32 = 128.0;

/// The two shadow maps of a frame: world space to each map's clip space (x, y in -1..1, depth 0..1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowView {
    pub wide_view_projection: Mat4,
    pub local_view_projection: Mat4,
}

impl ShadowView {
    /// Shadow maps centred on `target` (what the camera looks at) for light that travels along `light_travel`
    /// (the sun vector as the shaders use it: not of unit length). `None` when the light has no direction or
    /// shines straight down or up, where the maps have no "up".
    pub fn around(target: Vec3, light_travel: Vec3) -> Option<Self> {
        let is_usable = light_travel.length_squared() > f32::EPSILON && light_travel.normalize().cross(WORLD_UP).length_squared() > f32::EPSILON;
        is_usable.then(|| Self { wide_view_projection: view_projection(target, light_travel, WIDE_SHADOW_SIDE_LENGTH), local_view_projection: view_projection(target, light_travel, LOCAL_SHADOW_SIDE_LENGTH) })
    }
}

/// World space to the clip space of a square shadow map with sides of `side_length` world units.
fn view_projection(target: Vec3, light_travel: Vec3, side_length: f32) -> Mat4 {
    let mut view = glam::camera::rh::view::look_at_mat4(target - light_travel * LIGHT_EYE_DISTANCE_FACTOR, target, WORLD_UP);
    let step = side_length / SNAP_STEPS_PER_SIDE;
    view.w_axis = ((view.w_axis.truncate() / step).floor() * step).extend(1.0);
    let half_side = side_length * 0.5;
    glam::camera::rh::proj::directx::orthographic(-half_side, half_side, -half_side, half_side, LIGHT_NEAR_PLANE, LIGHT_FAR_PLANE) * view
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/shadow.rs"]
mod tests;
