//! Unit tests of `src/client/app/src/game/actor_sight.rs`; compiled into that module as its `tests` child.

use hyunasf_render::{CameraPose, PerspectiveProjection, WORLD_UP};

use super::*;

const PLAYER: Vec3 = Vec3::new(970_973.0, -263_600.0, 15_000.0);
const BODY: (Vec3, Vec3) = (Vec3::new(-40.0, -40.0, 0.0), Vec3::new(40.0, 40.0, 180.0));

/// The game's kind of view: from the south and above, down at the player.
fn camera() -> Camera {
    Camera {
        pose: CameraPose { eye: PLAYER + Vec3::new(0.0, -1000.0, 800.0), target: PLAYER, up: WORLD_UP },
        projection: PerspectiveProjection { vertical_field_of_view_radians: 30f32.to_radians(), aspect_ratio: 1.0, near_plane: 10.0, far_plane: 30_000.0 },
    }
}

fn sees_body_at(sight: &ActorSight, offset: Vec3) -> bool {
    sight.reaches(BODY, &Mat4::from_translation(PLAYER + offset))
}

#[test]
fn an_actor_before_the_camera_is_seen_and_one_behind_or_far_beside_it_is_not() {
    let sight = ActorSight::new(&camera(), None);
    assert!(sees_body_at(&sight, Vec3::ZERO) && sees_body_at(&sight, Vec3::Y * 1000.0));
    assert!(!sees_body_at(&sight, Vec3::NEG_Y * 3000.0));
    assert!(!sees_body_at(&sight, Vec3::X * 3000.0) && !sees_body_at(&sight, Vec3::NEG_X * 3000.0));
}

#[test]
fn an_actor_whose_box_is_just_outside_is_kept_for_its_weapon_and_its_leaps() {
    // The view reaches 343 units to the side at the player.
    assert!(sees_body_at(&ActorSight::new(&camera(), None), Vec3::X * 500.0));
}

#[test]
fn an_unseen_actor_counts_while_its_shadow_may_fall_into_the_view() {
    // The sun stands in the east: shadows fall westward.
    let sight = ActorSight::new(&camera(), Some(Vec3::new(-2.0, 0.0, -2.0)));
    assert!(sees_body_at(&sight, Vec3::X * 2000.0));
    assert!(!sees_body_at(&sight, Vec3::NEG_X * 2000.0));
    assert!(!sees_body_at(&sight, Vec3::X * 6000.0));
}

#[test]
fn a_sun_at_the_horizon_or_none_at_all_gives_a_usable_answer() {
    for light_travel in [Vec3::X, Vec3::ZERO, Vec3::Z] {
        let sight = ActorSight::new(&camera(), Some(light_travel));
        assert!(sees_body_at(&sight, Vec3::ZERO), "{light_travel}");
        assert!(!sees_body_at(&sight, Vec3::NEG_Y * 3000.0), "{light_travel}");
    }
}
