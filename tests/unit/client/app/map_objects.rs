//! Unit tests of `src/client/app/src/map_objects.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::terrain::area_data::ObjectRotation;

use super::*;

fn object(position: [f32; 3], rotation: ObjectRotation, height_bias: f32) -> AreaObject {
    AreaObject { index: 0, position, property_crc: 1, rotation, height_bias, portal_ids: Vec::new() }
}

fn assert_close(actual: Vec3, expected: Vec3) {
    assert!((actual - expected).length() < 1e-3, "{actual} is not {expected}");
}

#[test]
fn an_unrotated_object_is_only_moved_and_lifted_by_its_height_bias() {
    let matrix = placement_matrix(&object([100.0, -200.0, 30.0], ObjectRotation::default(), 5.0));
    assert_close(matrix.transform_point3(Vec3::new(1.0, 2.0, 3.0)), Vec3::new(101.0, -198.0, 38.0));
}

#[test]
fn roll_turns_around_the_up_axis() {
    // Buildings are turned on the ground with the roll value: 90 degrees takes model +X to world +Y.
    let matrix = placement_matrix(&object([0.0; 3], ObjectRotation { yaw: 0.0, pitch: 0.0, roll: 90.0 }, 0.0));
    assert_close(matrix.transform_vector3(Vec3::X), Vec3::Y);
    assert_close(matrix.transform_vector3(Vec3::Z), Vec3::Z);
}

#[test]
fn roll_is_applied_before_pitch_and_yaw() {
    let matrix = placement_matrix(&object([0.0; 3], ObjectRotation { yaw: 90.0, pitch: 0.0, roll: 90.0 }, 0.0));
    // Roll: +X -> +Y; yaw around Y leaves +Y alone.
    assert_close(matrix.transform_vector3(Vec3::X), Vec3::Y);
    // Roll leaves +Z alone; yaw around Y takes +Z to +X.
    assert_close(matrix.transform_vector3(Vec3::Z), Vec3::X);
}

#[test]
fn the_simplest_model_is_the_last_one_before_a_gap() {
    let packs = ["zone/house_lod_01.gr2", "zone/house_lod_02.gr2", "zone/tower_lod_01.gr2", "zone/tower_lod_03.gr2"];
    let simplest = |model_path: &str| simplest_model_path(model_path, |path| packs.contains(&path));
    assert_eq!(simplest("zone/house.gr2").as_deref(), Some("zone/house_lod_02.gr2"));
    assert_eq!(simplest("zone/tower.gr2").as_deref(), Some("zone/tower_lod_01.gr2"));
    assert_eq!(simplest("zone/rock.gr2"), None);
}
