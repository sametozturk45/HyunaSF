//! Unit tests of `src/client/app/src/map_effects.rs`; compiled into that module as its `tests` child.

use hyunasf_render::{CameraPose, PerspectiveProjection};

use super::*;

/// A camera at the origin that looks along +Y.
fn camera() -> Camera {
    Camera { pose: CameraPose { eye: Vec3::ZERO, target: Vec3::Y * 100.0, up: Vec3::Z }, projection: PerspectiveProjection::game_default(1.0) }
}

fn plays(radius: f32, position: Vec3) -> bool {
    let camera = camera();
    is_playing(radius, Vec3::ZERO, &Mat4::from_translation(position), &camera, &ViewVolume::of(camera.view_projection_matrix()))
}

#[test]
fn an_effect_plays_only_in_view_and_not_from_too_far_away() {
    assert!(plays(300.0, Vec3::Y * 5_000.0));
    assert!(!plays(300.0, Vec3::Y * -5_000.0), "behind the camera");
    assert!(plays(300.0, Vec3::Y * (FARTHEST_EFFECT_DISTANCE + 200.0)), "its near edge is close enough");
    assert!(!plays(300.0, Vec3::Y * (FARTHEST_EFFECT_DISTANCE + 400.0)));
}

#[test]
fn an_effect_without_a_stated_size_is_taken_for_a_large_one() {
    assert!(!plays(1.0, Vec3::Y * -500.0));
    assert!(plays(0.0, Vec3::Y * -500.0));
}
