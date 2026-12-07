//! Unit tests of `src/client/render/src/tree.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_uniforms_match_the_shader_layout() {
    assert_eq!(size_of::<TreeDrawUniform>(), 3 * 16);
    assert_eq!(size_of::<TreeFrameUniform>(), WIND_MATRIX_COUNT * 64 + 6 * 16);
    assert_eq!(size_of::<TreeVertex>(), 48);
}

#[test]
fn still_air_moves_nothing() {
    assert_eq!(wind_matrices(0.0, 12.5), [Mat4::IDENTITY; WIND_MATRIX_COUNT]);
}

#[test]
fn wind_turns_a_tree_around_its_foot_by_at_most_the_strength_angle() {
    let top = Vec3::new(0.0, 0.0, 1000.0);
    for seconds in [0.0, 1.0, 7.3, 60.0] {
        for matrix in wind_matrices(0.4, seconds) {
            let moved = matrix.transform_point3(top);
            assert!((moved.length() - 1000.0).abs() < 0.01, "a turn keeps the distance to the foot");
            // Two turns of at most 0.4 x 12.5 = 5 degrees each.
            assert!(moved.angle_between(top) <= 10.01f32.to_radians());
            assert_eq!(matrix.transform_point3(Vec3::ZERO), Vec3::ZERO);
        }
    }
    // At the start the X swing is at rest and the Y swing at its largest: the top leans by the full angle.
    let leaning = wind_matrices(0.4, 0.0)[0].transform_point3(top);
    assert!((leaning.angle_between(top) - 5f32.to_radians()).abs() < 1e-4);
}

#[test]
fn leaf_cards_face_the_camera() {
    let pose = CameraPose { eye: Vec3::new(0.0, -10.0, 0.0), target: Vec3::ZERO, up: Vec3::Z };
    assert_eq!(camera_right_and_up(&pose), (Vec3::X, Vec3::Z));
    // Looking straight down has no right of its own.
    let down = CameraPose { eye: Vec3::new(0.0, 0.0, 10.0), target: Vec3::ZERO, up: Vec3::Z };
    assert_eq!(camera_right_and_up(&down).0, Vec3::X);
}
