//! Unit tests of `src/client/app/src/game/area_map.rs`; compiled into that module as its `tests` child.

use super::*;

/// A map of 4 x 5 blocks (102400 x 128000 cm) on a picture of 160 x 200 pixels: 640 cm a pixel.
fn view() -> AreaMapView {
    AreaMapView { map_size: Vec2::new(102_400.0, 128_000.0), picture_size: [160.0, 200.0] }
}

fn mark(kind: MarkKind, name: &str, x: f32, y: f32) -> AreaMark {
    AreaMark { kind, name: name.to_owned(), position: Vec2::new(x, y) }
}

#[test]
fn a_place_lies_at_the_same_share_of_the_picture_as_of_the_map() {
    assert_eq!(view().picture_point(Vec2::new(51_200.0, 32_000.0)), Vec2::new(80.0, 50.0));
    assert_eq!(view().map_position(Vec2::new(80.0, 50.0)), Vec2::new(51_200.0, 32_000.0));
    // A mark of 6 x 4 pixels is centred on its place.
    assert_eq!(view().mark_rectangle(Vec2::new(51_200.0, 32_000.0), [6.0, 4.0]), PixelRectangle { left: 77.0, top: 48.0, right: 83.0, bottom: 52.0 });
}

#[test]
fn people_and_gates_are_marked_and_monsters_are_not() {
    let point = |vnum: u32| MapPoint { x: 100.0, y: 200.0, vnum };
    assert_eq!(area_mark(point(9001), Some("Silah Satıcısı"), Some(1)), Some(mark(MarkKind::NonPlayer, "Silah Satıcısı", 100.0, 200.0)));
    // A gate keeps the first word of its name.
    assert_eq!(area_mark(point(10002), Some("Yongan Geçidi"), Some(3)).map(|mark| (mark.kind, mark.name)), Some((MarkKind::Warp, "Yongan".to_owned())));
    // Monsters and ordinary stones are not marked; a few stones count as people.
    assert_eq!((area_mark(point(101), Some("Yabani Köpek"), Some(0)), area_mark(point(8001), Some("Metin"), Some(2))), (None, None));
    assert_eq!(area_mark(point(20702), Some("Kule"), Some(2)).map(|mark| mark.kind), Some(MarkKind::NonPlayer));
    // Somebody the table does not list is left out; a listed one without a name is marked without one.
    assert_eq!(area_mark(point(9001), Some("Silah Satıcısı"), None), None);
    assert_eq!(area_mark(point(9001), None, Some(1)).map(|mark| mark.name), Some(String::new()));
}

#[test]
fn the_pointer_names_the_character_before_people_and_people_before_gates() {
    let marks = [mark(MarkKind::Warp, "Geçit", 51_200.0, 32_000.0), mark(MarkKind::NonPlayer, "Demirci", 51_200.0, 32_000.0), mark(MarkKind::NonPlayer, "Balıkçı", 10_000.0, 10_000.0)];
    let named = |pointer: [f32; 2], player: Option<(&'static str, Vec2)>| view().pointed_place(pointer, player, &marks, &[]).map(|place| (place.name.to_owned(), place.kind));
    assert_eq!(named([80.0, 50.0], None), Some(("Demirci".to_owned(), Some(MarkKind::NonPlayer))));
    assert_eq!(named([80.0, 50.0], Some(("Cabbar", Vec2::new(51_000.0, 32_100.0)))), Some(("Cabbar".to_owned(), None)));
    assert_eq!(named([80.0, 50.0], Some(("Cabbar", Vec2::new(90_000.0, 90_000.0)))), Some(("Demirci".to_owned(), Some(MarkKind::NonPlayer))));
    assert_eq!(named([120.0, 150.0], None), None);
}

#[test]
fn a_mark_is_reached_from_farther_on_its_right_and_lower_side() {
    let marks = [mark(MarkKind::NonPlayer, "Demirci", 51_200.0, 32_000.0)];
    let is_named = |pointer: [f32; 2]| view().pointed_place(pointer, None, &marks, &[]).is_some();
    // The reach is 5 pixels: half of it while the pointer is to the left of or above the place, all of it on the
    // other side.
    assert!(is_named([78.0, 50.0]) && !is_named([77.0, 50.0]));
    assert!(is_named([84.0, 50.0]) && !is_named([85.0, 50.0]));
    assert!(is_named([80.0, 48.0]) && !is_named([80.0, 47.0]));
    assert!(is_named([80.0, 54.0]) && !is_named([80.0, 55.0]));
}

#[test]
fn the_line_at_the_pointer_says_the_place_in_metres() {
    let place = PointedPlace { name: "Demirci", position: Vec2::new(44_450.0, 62_399.0), kind: Some(MarkKind::NonPlayer) };
    assert_eq!(place.text(), "Demirci(444, 623)");
}

#[test]
fn the_mark_of_the_character_blinks_twice_a_second() {
    let shown: Vec<bool> = [0, 499, 500, 999, 1000, 1500].into_iter().map(is_player_mark_shown).collect();
    assert_eq!(shown, [false, false, true, true, false, true]);
}

#[test]
fn the_picture_is_looked_for_in_the_map_folder_first() {
    assert_eq!(area_picture_paths("metin2_map_c1"), ["metin2_map_c1/atlas.sub".to_owned(), "d:/ymir work/ui/atlas/metin2_map_c1/atlas.sub".to_owned()]);
}

#[test]
fn a_member_of_the_party_is_named_unless_somebody_of_the_map_stands_there() {
    let marks = [AreaMark { kind: MarkKind::NonPlayer, name: "Demirci".to_owned(), position: Vec2::new(10_000.0, 10_000.0) }];
    let members = [("Cabbar", Vec2::new(10_000.0, 10_000.0)), ("Ayşe", Vec2::new(20_000.0, 10_000.0))];
    let named = |position: Vec2| {
        let point = view().picture_point(position);
        view().pointed_place([point.x, point.y], None, &marks, &members).map(|place| (place.name.to_owned(), place.kind))
    };
    assert_eq!(named(members[0].1), Some(("Demirci".to_owned(), Some(MarkKind::NonPlayer))));
    assert_eq!(named(members[1].1), Some(("Ayşe".to_owned(), Some(MarkKind::PartyMember))));
}
