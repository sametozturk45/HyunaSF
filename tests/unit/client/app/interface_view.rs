//! Unit tests of `src/client/app/src/interface_view.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn rows_of_tiles_start_at_the_named_end() {
    // 50 pixels of 20 pixel tiles are three rows: the last one reaches over the far edge and is cut off there.
    assert_eq!(tile_row_tops(100.0, 150.0, 20.0, TileOrigin::TopLeft), [100.0, 120.0, 140.0]);
    assert_eq!(tile_row_tops(100.0, 150.0, 20.0, TileOrigin::BottomLeft), [130.0, 110.0, 90.0]);
    // A span lower than a tile shows the tile's end at the origin: its bottom rows when laid upwards.
    assert_eq!((tile_row_tops(40.0, 48.0, 19.0, TileOrigin::TopLeft), tile_row_tops(40.0, 48.0, 19.0, TileOrigin::BottomLeft)), (vec![40.0], vec![29.0]));
}

#[test]
fn nothing_is_laid_without_a_span_or_a_tile_height() {
    for origin in [TileOrigin::TopLeft, TileOrigin::BottomLeft] {
        assert!(tile_row_tops(10.0, 10.0, 20.0, origin).is_empty());
        assert!(tile_row_tops(10.0, 5.0, 20.0, origin).is_empty());
        assert!(tile_row_tops(10.0, 50.0, 0.0, origin).is_empty());
    }
}
