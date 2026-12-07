//! Unit tests of `src/shared/assets/src/formats/terrain/spawn_area.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn spawn_lines_are_read() {
    let file = SpawnFile::parse(b"//type\tcx\tcy\r\n//----\r\ng\t401\t640\t52\t198\t0\t0\t1m\t100\t65\t1\r\nma\t10\t20\t0\t0\t0\t3\t30s\t100\t1\t101\r\nr 1 2 3 4 0 0 1h30m 100 1 7\r\nm 1 2 3\r\nx 1 2 3 4 5 6 7 8 9 10\r\n");
    assert_eq!(file.areas.len(), 3);
    let group = &file.areas[0];
    assert_eq!((group.kind, group.aggressive), (SpawnKind::Group, false));
    assert_eq!(group.respawn_seconds, Some(60));
    assert_eq!(group.map_rectangle(), (34_900, 44_200, 45_300, 83_800));
    assert!(group.is_shown_by_client());
    assert!(file.areas[1].aggressive && !file.areas[1].is_shown_by_client());
    assert_eq!(file.areas[2].respawn_seconds, Some(5400));
    assert_eq!(file.short_lines.len(), 1);
    assert_eq!(file.client_monster_areas().count(), 1);
    assert_eq!(parse_respawn_seconds("2x"), None);
    assert_eq!(parse_respawn_seconds("45"), Some(45));
}
