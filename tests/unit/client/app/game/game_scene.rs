//! Unit tests of `src/client/app/src/game/game_scene.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_ray_finds_the_box_in_front_of_it() {
    let (minimum, maximum) = (Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 2.0));
    assert_eq!(ray_box_distance(Vec3::new(0.0, -5.0, 1.0), Vec3::Y, minimum, maximum), Some(4.0));
    assert_eq!(ray_box_distance(Vec3::new(0.0, 0.0, 1.0), Vec3::Y, minimum, maximum), Some(0.0), "from inside");
    assert_eq!(ray_box_distance(Vec3::new(0.0, -5.0, 1.0), -Vec3::Y, minimum, maximum), None, "behind");
    assert_eq!(ray_box_distance(Vec3::new(3.0, -5.0, 1.0), Vec3::Y, minimum, maximum), None, "beside");
    let diagonal = Vec3::new(1.0, 1.0, 0.0).normalize();
    assert!(ray_box_distance(Vec3::new(-3.0, -3.0, 1.0), diagonal, minimum, maximum).is_some());
}

#[test]
fn a_riders_name_stays_above_its_head_on_a_tall_animal() {
    // An ordinary horse: as high as the old client has it.
    assert_eq!(rider_raise(128.0), 100.0);
    assert_eq!(rider_raise(339.0), 239.0);
}

#[test]
fn an_item_of_a_range_of_vnums_is_told_about_by_its_own() {
    let row = ItemEntry { vnum: 110_000, name: "Elmas".to_owned(), ..ItemEntry::default() };
    let stone = entry_of_item(&row, 110_030);
    assert_eq!((stone.vnum, stone.name.as_str()), (110_030, "Elmas"), "the strength of the stone is in its vnum");
    assert!(matches!(entry_of_item(&row, 110_000), Cow::Borrowed(_)));
}
