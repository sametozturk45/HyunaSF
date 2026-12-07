//! Unit tests of `src/shared/assets/src/formats/map_points.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn every_line_is_a_place_and_what_is_no_place_is_left_out() {
    let data = b"0\t44400\t62300\t20340\r\n1 43000 60700 9001\r\n\r\n2\t100\t200\r\n3\tx\t5\t9\r\n4\t81900\t31500\t9009";
    assert_eq!(parse_map_points(data), [MapPoint { x: 44400.0, y: 62300.0, vnum: 20340 }, MapPoint { x: 43000.0, y: 60700.0, vnum: 9001 }, MapPoint { x: 81900.0, y: 31500.0, vnum: 9009 }]);
    assert_eq!(parse_map_points(b""), []);
}

#[test]
fn the_file_is_named_after_the_language_and_the_map() {
    assert_eq!(map_points_path("tr", "metin2_map_c1"), "locale/tr/map/metin2_map_c1_point.txt");
}

/// The real file of the third empire's first village: silent when the packs are not in the repository.
#[test]
fn the_real_file_of_a_village_lists_its_people() {
    let Some(packs) = crate::formats::test_packs::packs() else { return };
    let points = parse_map_points(&packs.read(&map_points_path("tr", "metin2_map_c1")).unwrap());
    println!("{} places, first {:?}", points.len(), points.first());
    assert!(points.len() > 20);
    assert!(points.iter().all(|point| point.x > 0.0 && point.y > 0.0 && point.vnum > 0));
}
