//! Unit tests of `src/client/app/src/game/ground_item_pose.rs`; compiled into that module as its `tests` child.

use super::*;

/// A sword like box: long along x, thin along y, off centre.
const SWORD_BOUNDS: (Vec3, Vec3) = (Vec3::new(0.0, -2.0, -10.0), Vec3::new(100.0, 2.0, 10.0));

#[test]
fn seeded_fractions_are_stable_and_spread() {
    assert_eq!(seeded_fraction(42, 1), seeded_fraction(42, 1));
    assert_ne!(seeded_fraction(42, 0), seeded_fraction(42, 1));
    let fractions: Vec<f32> = (0..200).map(|seed| seeded_fraction(seed, 0)).collect();
    assert!(fractions.iter().all(|fraction| (0.0..1.0).contains(fraction)));
    let below_half = fractions.iter().filter(|fraction| **fraction < 0.5).count();
    assert!((60..140).contains(&below_half), "{below_half} of 200 below one half");
}

#[test]
fn a_resting_item_lies_flat_with_its_middle_over_the_ground_point() {
    let ground_point = Vec3::new(500.0, -300.0, 40.0);
    for seed in 0..20 {
        let matrix = GroundItemPose::new(SWORD_BOUNDS, Vec3::Z, seed).model_matrix(ground_point, DROP_SECONDS);
        // The middle of the box sits just above the ground point.
        let middle = matrix.transform_point3(Vec3::new(50.0, 0.0, 0.0));
        assert!((middle - (ground_point + Vec3::Z * REST_HEIGHT_ABOVE_GROUND)).length() < 1e-2, "seed {seed}: {middle}");
        // The thin side (model y) points straight up or down; the blade stays level.
        let thin_side = matrix.transform_vector3(Vec3::Y);
        assert!((thin_side.z.abs() - 1.0).abs() < 1e-4, "seed {seed}: {thin_side}");
        assert!(matrix.transform_vector3(Vec3::X).z.abs() < 1e-4);
    }
}

#[test]
fn an_item_falls_from_above_and_stays_put_afterwards() {
    let pose = GroundItemPose::new(SWORD_BOUNDS, Vec3::Z, 7);
    let middle_height = |age_seconds: f32| pose.model_matrix(Vec3::ZERO, age_seconds).transform_point3(Vec3::new(50.0, 0.0, 0.0)).z;
    assert!((middle_height(0.0) - (REST_HEIGHT_ABOVE_GROUND + DROP_START_HEIGHT)).abs() < 1e-3);
    // It rises a little before it comes down.
    assert!(middle_height(DROP_SECONDS / 3.0) > middle_height(0.0));
    assert!(middle_height(DROP_SECONDS * 0.9) < middle_height(0.0));
    assert_eq!(pose.model_matrix(Vec3::ZERO, DROP_SECONDS), pose.model_matrix(Vec3::ZERO, 60.0));
    // Mid fall it is turned differently than at rest.
    assert_ne!(pose.model_matrix(Vec3::ZERO, 0.1).transform_vector3(Vec3::Y), pose.model_matrix(Vec3::ZERO, DROP_SECONDS).transform_vector3(Vec3::Y));
}

#[test]
fn a_resting_item_leans_with_the_slope() {
    let slope_normal = Vec3::new(0.0, 0.6, 0.8);
    let matrix = GroundItemPose::new(SWORD_BOUNDS, slope_normal, 3).model_matrix(Vec3::ZERO, DROP_SECONDS);
    let thin_side = matrix.transform_vector3(Vec3::Y);
    assert!((thin_side.dot(slope_normal).abs() - 1.0).abs() < 1e-4, "{thin_side}");
}
