//! Which frame of an effect's meshes shows at a moment, and how. Pure: `effect_loading` draws what this finds.
//! Port of `CEffectMeshInstance::OnUpdate` / `OnRender` (`EffectLib/EffectMeshInstance.cpp`) and `CFrameController`;
//! everything follows from the seconds since the effect began, so nothing has to be kept from frame to frame.

use glam::{Mat3, Quat, Vec3};
use hyunasf_assets::formats::effect::effect_data::{EffectMesh, MeshElementStyle};
use hyunasf_render::CameraAxes;

use super::particle_effect::element_position;

/// `BillboardType` of a mesh (`MESH_BILLBOARD_TYPE_*`): how it turns within its effect. Any other number leaves it as
/// the file has it.
mod mesh_billboard {
    pub const CAMERA: u8 = 1;
    pub const AROUND_VERTICAL: u8 = 2;
    pub const MOVEMENT: u8 = 3;
}

/// How far a mesh that turns to the camera is tipped forward. The old client hands the function that wants radians 90,
/// so it is about 117 degrees and not the right angle that was meant.
const CAMERA_TIP_RADIANS: f32 = 90.0;
/// The way a mesh that follows its movement points in its file.
const MESH_FRONT: Vec3 = Vec3::NEG_Y;
/// How far back the place is looked up a mesh came from, and the squared distance below which it stands still.
const MOVEMENT_STEP_SECONDS: f32 = 1.0 / 60.0;
const LEAST_MOVEMENT_SQUARED: f32 = 0.001;

/// The one frame of a mesh element that shows now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShownMeshFrame {
    pub frame_index: usize,
    /// Seconds since the element (not the effect) began.
    pub local_seconds: f32,
    /// Where the element is in the effect's space.
    pub position: Vec3,
}

/// Which of `frame_count` frames shows after `seconds`, each lasting `frame_delay`; `None` once an animation that
/// does not repeat (`loop_count` plays, 0 = without end) is over.
fn frame_at(seconds: f32, frame_delay: f32, frame_count: usize, repeats: bool, loop_count: i32) -> Option<usize> {
    if frame_count == 0 {
        return None;
    }
    if frame_delay <= 0.0 {
        return Some(0);
    }
    let frame = (seconds / frame_delay) as usize;
    let plays = match (repeats, usize::try_from(loop_count)) {
        (false, _) => 1,
        (true, Ok(count)) if count > 0 => count,
        (true, _) => return Some(frame % frame_count),
    };
    (frame < plays * frame_count).then_some(frame % frame_count)
}

/// Seconds after which [`frame_at`] shows nothing any more; endless for an animation that repeats without end.
fn animation_seconds(frame_delay: f32, frame_count: usize, repeats: bool, loop_count: i32) -> f32 {
    match (frame_count, repeats, u32::try_from(loop_count)) {
        (0, ..) => 0.0,
        _ if frame_delay <= 0.0 => f32::INFINITY,
        (_, false, _) => frame_delay * frame_count as f32,
        (_, true, Ok(count)) if count > 0 => frame_delay * frame_count as f32 * count as f32,
        (_, true, _) => f32::INFINITY,
    }
}

/// Seconds after the effect began at which `mesh` (whose file has `frame_count` frames, and `picture_counts` pictures
/// per sub mesh) is over: with its own animation or with the last of its pictures (`CEffectMeshInstance::isActive`).
pub fn mesh_end_seconds(mesh: &EffectMesh, frame_count: usize, picture_counts: impl Iterator<Item = usize>) -> f32 {
    let mesh_seconds = animation_seconds(mesh.animation_frame_delay, frame_count, mesh.animation_loop, mesh.animation_loop_count);
    let picture_seconds = mesh.elements.iter().zip(picture_counts).map(|(style, picture_count)| animation_seconds(style.texture_animation_frame_delay, picture_count, style.texture_animation_loop, 0)).fold(0.0, f32::max);
    mesh.timing.start_time.max(0.0) + mesh_seconds.min(picture_seconds)
}

/// How a sub mesh with the billboard type `billboard_type` turns within its effect while `camera` looks at it.
pub fn mesh_turn(billboard_type: u8, mesh: &EffectMesh, shown: &ShownMeshFrame, camera: &CameraAxes) -> Mat3 {
    let right = -camera.cross;
    match billboard_type {
        mesh_billboard::CAMERA => Mat3::from_cols(right, camera.up, -camera.view) * Mat3::from_rotation_x(CAMERA_TIP_RADIANS),
        // Only the level parts of the camera's directions are taken, so the mesh stays upright; it is as deep as the
        // camera looks down.
        mesh_billboard::AROUND_VERTICAL => Mat3::from_cols(right.with_z(0.0), camera.up.with_z(0.0), Vec3::Z),
        mesh_billboard::MOVEMENT => {
            let movement = shown.position - element_position(&mesh.timing.path, shown.local_seconds - MOVEMENT_STEP_SECONDS);
            if movement.length_squared() > LEAST_MOVEMENT_SQUARED { Mat3::from_quat(Quat::from_rotation_arc(MESH_FRONT, movement.normalize())) } else { Mat3::IDENTITY }
        }
        _ => Mat3::IDENTITY,
    }
}

/// The frame of `mesh` (whose file has `frame_count`) that shows `effect_seconds` into the effect; `None` before the
/// element begins and after its animation is over.
pub fn shown_mesh_frame(mesh: &EffectMesh, frame_count: usize, effect_seconds: f32) -> Option<ShownMeshFrame> {
    let local_seconds = effect_seconds - mesh.timing.start_time;
    if local_seconds < 0.0 {
        return None;
    }
    let frame_index = frame_at(local_seconds, mesh.animation_frame_delay, frame_count, mesh.animation_loop, mesh.animation_loop_count)?;
    Some(ShownMeshFrame { frame_index, local_seconds, position: element_position(&mesh.timing.path, local_seconds) })
}

/// Which of the `picture_count` pictures of a sub mesh shows with the mesh frame `shown`.
pub fn shown_picture(style: &MeshElementStyle, picture_count: usize, shown: &ShownMeshFrame) -> Option<usize> {
    if shown.frame_index < style.texture_animation_start_frame as usize {
        return None;
    }
    frame_at(shown.local_seconds, style.texture_animation_frame_delay, picture_count, style.texture_animation_loop, 0)
}

/// Color and opacity of a sub mesh whose current frame has the opacity `visibility`.
pub fn mesh_color(style: &MeshElementStyle, visibility: f32, shown: &ShownMeshFrame) -> [f32; 4] {
    let [red, green, blue, _] = style.color_factor;
    [red, green, blue, style.alpha.sample(shown.local_seconds).unwrap_or(1.0) * visibility]
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/effect_mesh_animation.rs"]
mod tests;
