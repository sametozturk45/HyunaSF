//! Unit tests of `src/client/render/src/grass.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::camera::{Camera, CameraPose, PerspectiveProjection, WORLD_UP};
use crate::draw_list::DirectionalLight;

fn view_after(elapsed_seconds: f32) -> FrameView {
    let camera = Camera { pose: CameraPose { eye: Vec3::NEG_Y, target: Vec3::ZERO, up: WORLD_UP }, projection: PerspectiveProjection::game_default(1.0) };
    FrameView { elapsed_seconds, grass: GrassView { wind_strength: 45.0, ..GrassView::default() }, ..FrameView::new(camera, DirectionalLight::default(), [0.0; 4]) }
}

#[test]
fn the_uniform_matches_the_shader_and_carries_the_wind() {
    assert_eq!(size_of::<GrassUniform>(), 64);
    let [strength, angle, sight_distance, _] = GrassUniform::from_view(&view_after(1.0)).parameters;
    assert_eq!((strength, sight_distance), (45.0, GRASS_SIGHT_DISTANCE));
    assert!((angle - 1.2).abs() < 1e-5);
}

#[test]
fn the_sway_stays_within_one_turn_however_long_the_game_runs() {
    let [_, angle, ..] = GrassUniform::from_view(&view_after(100_000.0)).parameters;
    assert!((0.0..std::f32::consts::TAU).contains(&angle), "{angle}");
}
