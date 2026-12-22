//! Unit tests of `src/client/render/src/visibility.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::camera::{Camera, CameraPose, PerspectiveProjection, WORLD_UP};
use crate::shadow::ShadowView;

/// Far from the world's origin, as the maps of the game are.
const TARGET: Vec3 = Vec3::new(970_973.0, -263_600.0, 15_000.0);

/// A camera 1000 units south of [`TARGET`], looking north at it.
fn camera_volume() -> ViewVolume {
    let camera = Camera {
        pose: CameraPose { eye: TARGET - Vec3::Y * 1000.0, target: TARGET, up: WORLD_UP },
        projection: PerspectiveProjection { vertical_field_of_view_radians: 60f32.to_radians(), aspect_ratio: 1.0, near_plane: 10.0, far_plane: 10_000.0 },
    };
    ViewVolume::of(camera.view_projection_matrix())
}

fn cube(half_side: f32) -> BoundingBox {
    BoundingBox::around([Vec3::splat(-half_side), Vec3::splat(half_side)])
}

fn shows_cube_at(volume: &ViewVolume, half_side: f32, offset: Vec3) -> bool {
    volume.may_show(&cube(half_side), &Mat4::from_translation(TARGET + offset))
}

#[test]
fn what_is_in_front_of_the_camera_is_seen_and_what_is_behind_or_beside_it_is_not() {
    let volume = camera_volume();
    assert!(shows_cube_at(&volume, 50.0, Vec3::ZERO));
    for hidden in [Vec3::NEG_Y * 1200.0, Vec3::X * 1000.0, Vec3::NEG_X * 1000.0, Vec3::Z * 1000.0, Vec3::NEG_Z * 1000.0, Vec3::Y * 10_000.0] {
        assert!(!shows_cube_at(&volume, 50.0, hidden), "{hidden}");
    }
}

#[test]
fn something_that_only_reaches_into_the_view_is_seen() {
    let volume = camera_volume();
    // At the target the view reaches 577 units to either side.
    assert!(shows_cube_at(&volume, 200.0, Vec3::X * 700.0));
    assert!(!shows_cube_at(&volume, 50.0, Vec3::X * 700.0));
    // A box around the camera itself.
    assert!(shows_cube_at(&volume, 3000.0, Vec3::NEG_Y * 1500.0));
}

#[test]
fn the_box_turns_and_grows_with_its_model() {
    let volume = camera_volume();
    let plank = BoundingBox::around([Vec3::new(-400.0, -10.0, -10.0), Vec3::new(400.0, 10.0, 10.0)]);
    let beside_the_view = Mat4::from_translation(TARGET + Vec3::X * 900.0);
    assert!(volume.may_show(&plank, &beside_the_view));
    assert!(!volume.may_show(&plank, &(beside_the_view * Mat4::from_rotation_y(90f32.to_radians()))));
    assert!(!volume.may_show(&cube(50.0), &beside_the_view));
    assert!(volume.may_show(&cube(50.0), &(beside_the_view * Mat4::from_scale(Vec3::splat(8.0)))));
    assert!(volume.may_show(&cube(50.0).grown_by(350.0), &beside_the_view));
}

#[test]
fn a_shadow_map_sees_its_square_of_the_ground_and_what_stands_toward_the_sun() {
    let sun_travel = Vec3::new(0.4, 0.3, -0.8);
    let shadows = ShadowView::around(TARGET, sun_travel).unwrap();
    let (wide, local) = (ViewVolume::of(shadows.wide_view_projection), ViewVolume::of(shadows.local_view_projection));
    assert!(shows_cube_at(&wide, 100.0, Vec3::ZERO) && shows_cube_at(&local, 100.0, Vec3::ZERO));
    // Between the target and the sun: high above the ground, its shadow falls on the target.
    assert!(shows_cube_at(&local, 100.0, -sun_travel * 5000.0));
    assert!(shows_cube_at(&wide, 100.0, Vec3::X * 8000.0) && !shows_cube_at(&local, 100.0, Vec3::X * 8000.0));
    assert!(!shows_cube_at(&wide, 100.0, Vec3::X * 40_000.0));
}

#[test]
fn a_box_around_nothing_is_a_point() {
    assert_eq!(BoundingBox::around([]), BoundingBox { center: Vec3::ZERO, half_size: Vec3::ZERO });
}
