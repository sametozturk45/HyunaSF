//! Unit tests of `src/client/render/src/shadow.rs`; compiled into that module as its `tests` child.

use super::*;

const LIGHT_TRAVEL: Vec3 = Vec3::new(-0.93, -0.02, -0.54);

#[test]
fn the_target_is_near_the_middle_of_both_maps() {
    let target = Vec3::new(123_456.0, -65_432.0, 9_876.0);
    let shadows = ShadowView::around(target, LIGHT_TRAVEL).unwrap();
    for (matrix, side_length) in [(shadows.wide_view_projection, WIDE_SHADOW_SIDE_LENGTH), (shadows.local_view_projection, LOCAL_SHADOW_SIDE_LENGTH)] {
        let clip = matrix.project_point3(target);
        // Snapping moves the view by at most one step, which is 2 / 128 of clip space.
        assert!(clip.x.abs() <= 2.0 / SNAP_STEPS_PER_SIDE + 1e-3 && clip.y.abs() <= 2.0 / SNAP_STEPS_PER_SIDE + 1e-3, "{clip} for side {side_length}");
        assert!(clip.z > 0.0 && clip.z < 1.0);
    }
}

#[test]
fn what_is_nearer_to_the_sun_has_the_smaller_depth_and_the_edge_is_half_a_side_away() {
    let shadows = ShadowView::around(Vec3::ZERO, LIGHT_TRAVEL).unwrap();
    let depth_of = |point: Vec3| shadows.local_view_projection.project_point3(point).z;
    assert!(depth_of(-LIGHT_TRAVEL * 500.0) < depth_of(Vec3::ZERO) && depth_of(Vec3::ZERO) < depth_of(LIGHT_TRAVEL * 500.0));
    // Sideways of the light (along the map's x axis) half a side reaches the map's edge.
    let sideways = LIGHT_TRAVEL.cross(WORLD_UP).normalize();
    let clip = shadows.local_view_projection.project_point3(sideways * LOCAL_SHADOW_SIDE_LENGTH * 0.5);
    assert!((clip.x.abs() - 1.0).abs() < 2.0 / SNAP_STEPS_PER_SIDE + 1e-3, "{clip}");
}

#[test]
fn light_without_a_usable_direction_casts_no_shadow_maps() {
    assert!(ShadowView::around(Vec3::ZERO, Vec3::ZERO).is_none());
    assert!(ShadowView::around(Vec3::ZERO, Vec3::NEG_Z).is_none());
}
