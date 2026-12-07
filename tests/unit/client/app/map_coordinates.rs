//! Unit tests of `src/client/app/src/map_coordinates.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn map_y_is_drawn_toward_negative_world_y() {
    let world = MapPosition::new(1000.0, 2000.0).to_world(300.0);
    assert_eq!(world, Vec3::new(1000.0, -2000.0, 300.0));
    assert_eq!(MapPosition::from_world(world), MapPosition::new(1000.0, 2000.0));
    assert_eq!(world_direction_from_map([0.1, 0.2, 0.9]), [0.1, -0.2, 0.9]);
}

#[test]
fn blocks_are_located_with_the_far_edge_in_the_last_block() {
    let (block, local) = MapPosition::new(30_000.0, 100.0).locate_block((4, 5)).unwrap();
    assert_eq!((block, local), (BlockCoordinates { x: 1, y: 0 }, MapPosition::new(4400.0, 100.0)));
    let (block, local) = MapPosition::new(4.0 * BLOCK_SIDE_LENGTH, 5.0 * BLOCK_SIDE_LENGTH).locate_block((4, 5)).unwrap();
    assert_eq!((block, local), (BlockCoordinates { x: 3, y: 4 }, MapPosition::new(BLOCK_SIDE_LENGTH, BLOCK_SIDE_LENGTH)));
    assert_eq!(MapPosition::new(-1.0, 0.0).locate_block((4, 5)), None);
    assert_eq!(MapPosition::new(0.0, 5.0 * BLOCK_SIDE_LENGTH + 1.0).locate_block((4, 5)), None);
    assert_eq!(BlockCoordinates { x: 2, y: 3 }.world_origin(), Vec3::new(51_200.0, -76_800.0, 0.0));
}

#[test]
fn the_ring_is_clipped_to_the_map_and_sorted_nearest_first() {
    let ring = blocks_around(BlockCoordinates { x: 0, y: 1 }, 1, (2, 5));
    assert_eq!(ring[0], BlockCoordinates { x: 0, y: 1 });
    assert_eq!(ring.len(), 6);
    assert!(ring.iter().all(|block| block.x < 2 && block.y < 3));
    assert_eq!(blocks_around(BlockCoordinates { x: 0, y: 0 }, 0, (1, 1)), [BlockCoordinates { x: 0, y: 0 }]);
    assert_eq!(blocks_around(BlockCoordinates { x: 3, y: 3 }, 2, (16, 16)).len(), 25);
}
