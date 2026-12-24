//! Unit tests of `src/client/app/src/grass_field.rs`; compiled into that module as its `tests` child.

use super::*;

const CELL: GrassCell = GrassCell { x: 3, y: 5 };

#[test]
fn a_cell_grows_the_same_tufts_every_time_and_other_cells_others() {
    let flat = |_: MapPosition| Some(1_000.0);
    let field = GrassCellField::grow(CELL, flat);
    assert_eq!(field, GrassCellField::grow(CELL, flat));
    assert_ne!(field, GrassCellField::grow(GrassCell { x: 5, y: 3 }, flat));
}

#[test]
fn a_meadow_is_as_thick_as_the_old_clients_and_its_tufts_stand_in_the_ground() {
    let field = GrassCellField::grow(CELL, |_| Some(1_000.0));
    // About three tufts per square metre.
    let square_metres = (GRASS_CELL_SIDE_LENGTH / 100.0).powi(2);
    assert!((field.positions.len() as f32 / square_metres - 2.98).abs() < 0.01, "{}", field.positions.len());
    for position in &field.positions {
        assert_eq!(CELL.distance_to(MapPosition::from_world(*position)), 0.0);
        assert!((1_000.0 - TUFT_DEPTH * 1.5..=1_000.0 - TUFT_DEPTH).contains(&position.z), "{position}");
    }
    let deeper = field.positions.iter().filter(|position| position.z < 1_000.0 - TUFT_DEPTH).count();
    assert!((20..80).contains(&deeper), "{deeper} of {}", field.positions.len());
}

#[test]
fn tufts_stand_only_where_grass_grows() {
    let border = CELL.center().x;
    let field = GrassCellField::grow(CELL, |place| (place.x < border).then_some(place.y));
    assert!(!field.positions.is_empty());
    assert!(field.positions.iter().all(|position| position.x < border));
    assert!(GrassCellField::grow(CELL, |_| None).positions.is_empty());
}

#[test]
fn the_pictures_share_the_tufts_as_grass_type_one_does() {
    assert_eq!([40.0, -40.0, 45.0, -15.0, 30.0, 50.0, 41.0].map(|x| picture_at(Vec3::new(x, 0.0, 0.0))), [FEW_GRAINS, FEW_GRAINS, BROAD_GRASS, BROAD_GRASS, BROAD_GRASS, THIN_GRASS, MOST_GRAINS]);
    let field = GrassCellField::grow(CELL, |_| Some(1_000.0));
    // The ranges follow one another over all the tufts, and every tuft lies in the range of its picture.
    let mut end = 0;
    for (picture, range) in field.ranges.iter().enumerate() {
        assert_eq!(range.start, end);
        end = range.end;
        assert!(field.positions[range.start as usize..range.end as usize].iter().all(|position| picture_at(*position) == picture));
    }
    assert_eq!(end as usize, field.positions.len());
    assert!(field.ranges[MOST_GRAINS].len() * 10 > field.positions.len() * 8);
}

#[test]
fn the_cells_around_a_place_are_the_near_ones_of_the_map_nearest_first() {
    let position = CELL.center();
    assert_eq!(cells_around(position, 0.0, (4, 5)), [CELL]);
    let cells = cells_around(position, GRASS_CELL_SIDE_LENGTH * 0.6, (4, 5));
    // The four neighbours; those over the corners are farther.
    assert_eq!((cells.len(), cells[0]), (5, CELL));
    // The corner of the map has cells on two sides only, a place outside none nearby.
    assert_eq!(cells_around(MapPosition::new(10.0, 10.0), 20.0, (4, 5)), [GrassCell { x: 0, y: 0 }]);
    let far_corner = MapPosition::new(4.0 * BLOCK_SIDE_LENGTH, 5.0 * BLOCK_SIDE_LENGTH);
    assert_eq!(cells_around(far_corner, 20.0, (4, 5)), [GrassCell { x: 31, y: 39 }]);
    assert!(cells_around(MapPosition::new(-5_000.0, 0.0), 20.0, (4, 5)).is_empty());
}

#[test]
fn only_five_maps_have_grass() {
    assert!(has_grass("metin2_map_c1") && !has_grass("metin2_map_c3"));
}
