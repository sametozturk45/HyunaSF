//! Unit tests of `src/client/app/src/game/atlas.rs`; compiled into that module as its `tests` child.

use super::*;

const SAMPLE: &[u8] = b"metin2_map_a1\t409600\t896000\t4\t5\r\nbroken line\r\nMap_B2\t102400\t51200\t6\t6\r\n";

#[test]
fn maps_are_listed_and_broken_lines_skipped() {
    let atlas = MapAtlas::parse(SAMPLE);
    assert_eq!(atlas.entries().len(), 2);
    assert_eq!(atlas.entries()[1].name, "map_b2");
    assert_eq!((atlas.entries()[0].block_count_x, atlas.entries()[0].block_count_y), (4, 5));
}

#[test]
fn a_world_position_is_found_on_its_map() {
    let atlas = MapAtlas::parse(SAMPLE);
    let position = Vec2::new(469_300.0, 964_200.0);
    let entry = atlas.locate(position).unwrap();
    assert_eq!(entry.name, "metin2_map_a1");
    let map_position = entry.to_map_position(position);
    assert_eq!((map_position.x, map_position.y), (59_700.0, 68_200.0));
    assert_eq!(entry.to_world_position(map_position), position);
    // Just past the far edge (4 blocks of 25600) is off the map.
    assert!(!entry.contains(Vec2::new(409_600.0 + 102_400.0, 900_000.0)));
    assert!(atlas.locate(Vec2::new(-5.0, 0.0)).is_none());
}
