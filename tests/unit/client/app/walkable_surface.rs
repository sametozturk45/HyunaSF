//! Unit tests of `src/client/app/src/walkable_surface.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::object::attribute_data::HeightMesh;

use super::*;

/// A deck 200 x 100 at height 50, as two triangles, and an upright wall along its far edge.
fn bridge() -> AttributeData {
    let deck = vec![[-100.0, -50.0, 50.0], [100.0, -50.0, 50.0], [100.0, 50.0, 50.0], [-100.0, -50.0, 50.0], [100.0, 50.0, 50.0], [-100.0, 50.0, 50.0]];
    let wall = vec![[-100.0, 50.0, 50.0], [100.0, 50.0, 50.0], [100.0, 50.0, 150.0]];
    AttributeData { collision_volumes: Vec::new(), height_meshes: vec![HeightMesh { name: "deck".to_owned(), vertices: deck }, HeightMesh { name: "wall".to_owned(), vertices: wall }] }
}

#[test]
fn a_point_over_the_deck_gets_the_decks_height_where_the_object_was_placed() {
    let surface = WalkableSurface::place(&bridge(), Mat4::from_translation(Vec3::new(1000.0, -2000.0, 300.0))).unwrap();
    assert_eq!(surface.height_at(Vec2::new(1000.0, -2000.0)), Some(350.0));
    assert_eq!(surface.height_at(Vec2::new(1090.0, -2040.0)), Some(350.0));
    assert_eq!(surface.height_at(Vec2::new(1110.0, -2000.0)), None, "beside the deck");
    assert_eq!(surface.height_at(Vec2::new(5000.0, -2000.0)), None, "far away");
}

#[test]
fn a_turned_and_sloped_surface_follows_its_placement() {
    // Turned a quarter around the up axis the deck is 100 x 200; a ramp rises along its length.
    let turned = WalkableSurface::place(&bridge(), Mat4::from_rotation_z(90.0_f32.to_radians())).unwrap();
    assert!(turned.height_at(Vec2::new(0.0, 90.0)).is_some_and(|height| (height - 50.0).abs() < 1e-3));
    assert_eq!(turned.height_at(Vec2::new(90.0, 0.0)), None);
    let ramp = AttributeData { collision_volumes: Vec::new(), height_meshes: vec![HeightMesh { name: "ramp".to_owned(), vertices: vec![[0.0, 0.0, 0.0], [100.0, 0.0, 100.0], [0.0, 100.0, 0.0]] }] };
    let ramp = WalkableSurface::place(&ramp, Mat4::IDENTITY).unwrap();
    assert!(ramp.height_at(Vec2::new(30.0, 20.0)).is_some_and(|height| (height - 30.0).abs() < 1e-3));
}

#[test]
fn the_highest_of_stacked_surfaces_counts_and_walls_carry_nobody() {
    let mut stacked = bridge();
    stacked.height_meshes.push(HeightMesh { name: "roof".to_owned(), vertices: vec![[-10.0, -10.0, 400.0], [10.0, -10.0, 400.0], [0.0, 10.0, 400.0]] });
    let surface = WalkableSurface::place(&stacked, Mat4::IDENTITY).unwrap();
    assert_eq!(surface.height_at(Vec2::new(0.0, 0.0)), Some(400.0));
    // On the deck's far edge the upright wall has no height of its own; the deck's edge still carries.
    assert_eq!(surface.height_at(Vec2::new(0.0, 50.0)), Some(50.0));
}

#[test]
fn an_object_without_height_meshes_has_no_surface() {
    assert_eq!(WalkableSurface::place(&AttributeData::default(), Mat4::IDENTITY), None);
    let incomplete = AttributeData { collision_volumes: Vec::new(), height_meshes: vec![HeightMesh { name: "half".to_owned(), vertices: vec![[0.0; 3], [1.0, 0.0, 0.0]] }] };
    assert_eq!(WalkableSurface::place(&incomplete, Mat4::IDENTITY), None);
}
