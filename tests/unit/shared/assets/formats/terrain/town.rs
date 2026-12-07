//! Unit tests of `src/shared/assets/src/formats/terrain/town.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn positions_are_read() {
    assert_eq!(TownPositions::parse(b"36 177").main_position(), Some((3600, 17_700)));
    assert_eq!(TownPositions::parse(b"1 2\r\n3 4\r\n\r\n5\r\n").positions, [(1, 2), (3, 4)]);
    assert_eq!(TownPositions::parse(b"").main_position(), None);
}
