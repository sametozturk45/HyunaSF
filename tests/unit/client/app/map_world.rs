//! Unit tests of `src/client/app/src/map_world.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_block_ring_follows_the_view_distance() {
    assert_eq!(block_radius_for_view_distance(20_000.0), 1);
    assert_eq!(block_radius_for_view_distance(25_601.0), 2);
    assert_eq!(block_radius_for_view_distance(1_000_000.0), MAXIMUM_AUTOMATIC_BLOCK_RADIUS);
    assert_eq!(block_radius_for_view_distance(0.0), 1);
}

#[test]
fn water_frames_are_numbered_from_one() {
    assert_eq!(water_texture_path(0), "d:/ymir work/special/water/01.dds");
    assert_eq!(water_texture_path(29), "d:/ymir work/special/water/30.dds");
}
