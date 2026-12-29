//! Unit tests of `src/client/app/src/game/mini_map.rs`; compiled into that module as its `tests` child.

use super::*;

/// A 128 unit window showing the place (30000, 40000) of a map at `scale`.
fn view(scale: f32) -> MiniMapView {
    MiniMapView { center: Vec2::new(30_000.0, 40_000.0), scale, window_size: [128.0, 128.0] }
}

#[test]
fn the_scale_doubles_and_halves_between_its_ends() {
    let enlarged: Vec<f32> = std::iter::successors(Some(MINIMUM_SCALE), |scale| Some(scale_after_enlarging(*scale))).take(5).collect();
    assert_eq!(enlarged, [0.5, 1.0, 2.0, 4.0, 4.0]);
    let reduced: Vec<f32> = std::iter::successors(Some(MAXIMUM_SCALE), |scale| Some(scale_after_reducing(*scale))).take(5).collect();
    assert_eq!(reduced, [4.0, 2.0, 1.0, 0.5, 0.5]);
    assert!((MINIMUM_SCALE..=MAXIMUM_SCALE).contains(&STARTING_SCALE));
}

#[test]
fn a_pixel_is_a_terrain_cell_at_scale_one() {
    // 2000 cm to the east and 1000 cm to the south: 10 pixels right, 5 down; twice that at scale 2.
    let place = Vec2::new(32_000.0, 41_000.0);
    assert_eq!((view(1.0).offset_of(place), view(2.0).offset_of(place)), (Vec2::new(10.0, 5.0), Vec2::new(20.0, 10.0)));
    assert_eq!(view(2.0).offset_of(Vec2::new(30_000.0, 40_000.0)), Vec2::ZERO);
}

#[test]
fn the_picture_of_a_block_lies_where_the_block_is() {
    // Block (1, 1) begins at (25600, 25600): 4400 cm west and 14400 cm north of the middle. At scale 1 that is
    // 22 and 72 pixels from the middle (64, 64), and the block is 128 pixels wide.
    assert_eq!(view(1.0).block_rectangle(BlockCoordinates { x: 1, y: 1 }), PixelRectangle { left: 42.0, top: -8.0, right: 170.0, bottom: 120.0 });
    assert_eq!(view(2.0).block_rectangle(BlockCoordinates { x: 1, y: 1 }), PixelRectangle { left: 20.0, top: -80.0, right: 276.0, bottom: 176.0 });
}

#[test]
fn only_blocks_that_reach_into_the_window_are_drawn() {
    let blocks = |scale: f32| view(scale).visible_blocks((4, 4)).into_iter().map(|block| (block.x, block.y)).collect::<Vec<_>>();
    // At scale 1 the window shows 12800 cm each way from (30000, 40000): x 17200..42800 (blocks 0 and 1),
    // y 27200..52800 (blocks 1 and 2).
    assert_eq!(blocks(1.0), [(0, 1), (1, 1), (0, 2), (1, 2)]);
    // At scale 0.5 it shows twice as far: x 4400..55600 and y 14400..65600, three blocks each way.
    assert_eq!(blocks(0.5), [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1), (0, 2), (1, 2), (2, 2)]);
    // Enlarged, only the block the character stands in is left.
    assert_eq!(blocks(4.0), [(1, 1)]);
    assert!(view(1.0).visible_blocks((0, 0)).is_empty());
}

#[test]
fn marks_are_centred_on_their_place_and_end_with_the_marked_distance() {
    // 64 metres are 32 pixels at scale 1 and the whole window radius from scale 2 on.
    assert_eq!((view(0.5).marked_radius(), view(1.0).marked_radius(), view(2.0).marked_radius(), view(4.0).marked_radius()), (16.0, 32.0, 64.0, 64.0));
    // 2000 cm east at scale 2: 20 pixels right of the middle; a 7 x 7 mark is centred there.
    assert_eq!(view(2.0).mark_rectangle(Vec2::new(32_000.0, 40_000.0), [7.0, 7.0]), Some(PixelRectangle { left: 80.5, top: 60.5, right: 87.5, bottom: 67.5 }));
    // 6400 cm away is the edge itself and no longer marked; a little nearer is.
    assert_eq!(view(1.0).mark_rectangle(Vec2::new(36_400.0, 40_000.0), [7.0, 7.0]), None);
    assert!(view(1.0).mark_rectangle(Vec2::new(36_300.0, 40_000.0), [7.0, 7.0]).is_some());
    // Diagonally the distance counts, not each axis by itself.
    assert_eq!(view(1.0).mark_rectangle(Vec2::new(35_000.0, 45_000.0), [7.0, 7.0]), None);
}

#[test]
fn crowds_are_marked_only_when_enlarged() {
    for kind in [MarkKind::Monster, MarkKind::OtherPlayer] {
        assert!(!kind.is_shown_at(1.0) && kind.is_shown_at(2.0) && kind.is_shown_at(4.0), "{kind:?}");
    }
    for kind in [MarkKind::Stone, MarkKind::NonPlayer, MarkKind::Warp, MarkKind::PartyMember] {
        assert!(kind.is_shown_at(0.5), "{kind:?}");
    }
    assert_eq!(MarkKind::of_actor(ActorKind::Monster), Some(MarkKind::Monster));
    assert_eq!(MarkKind::of_actor(ActorKind::Player), Some(MarkKind::OtherPlayer));
    assert_eq!(MarkKind::of_actor(ActorKind::Other(9)), None);
    assert_eq!(MarkKind::Monster.color(), [235.0 / 255.0, 22.0 / 255.0, 9.0 / 255.0, 1.0]);
}

#[test]
fn the_players_mark_points_where_the_character_faces() {
    let degrees = |facing: f32| player_mark_rotation_radians(facing).to_degrees().round();
    // Facing south (0) the mark points down, facing east (90) to the right, facing north (180) up.
    assert_eq!((degrees(0.0), degrees(90.0), degrees(180.0), degrees(270.0)), (180.0, 90.0, 0.0, 270.0));
}

#[test]
fn the_position_is_written_in_metres() {
    assert_eq!(position_text("CH-1", Vec2::new(53_649.0, 24_050.0)), "CH-1 (536, 240)");
    assert_eq!(position_text("", Vec2::new(53_649.0, 24_050.0)), "(536, 240)");
}

#[test]
fn a_member_of_the_party_is_marked_at_the_edge_when_it_is_far_away() {
    // The window shows 64 units around its middle; the mark of a far member stays 10 inside of that.
    let middle_of = |position: Vec2| {
        let rectangle = view(2.0).party_mark_rectangle(position, [8.0, 8.0]);
        ((rectangle.left + rectangle.right) / 2.0, (rectangle.top + rectangle.bottom) / 2.0)
    };
    assert_eq!(middle_of(Vec2::new(32_000.0, 40_000.0)), (84.0, 64.0));
    assert_eq!(middle_of(Vec2::new(130_000.0, 40_000.0)), (118.0, 64.0));
    assert_eq!(middle_of(Vec2::new(30_000.0, 0.0)), (64.0, 10.0));
    for now in 0..20 {
        assert!(party_mark_color(f64::from(now) * 0.1).iter().all(|channel| (0.0..=1.0).contains(channel)));
    }
}
