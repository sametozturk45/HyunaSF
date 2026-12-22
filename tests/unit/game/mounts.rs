//! Unit tests of `src/game/src/mounts.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn only_mount_costumes_are_ridden() {
    let mount = ItemTable { kind: ITEM_COSTUME as u8, sub_type: COSTUME_MOUNT as u8, ..ItemTable::default() };
    assert!(is_mount_item(&mount));
    assert!(!is_mount_item(&ItemTable { sub_type: 0, ..mount.clone() }), "an outfit");
    assert!(!is_mount_item(&ItemTable { kind: 1, ..mount }), "a weapon whose sub type has the same number");
}

#[test]
fn skills_on_a_mount_need_a_military_horse() {
    assert_eq!([0, 1, 10, 11, 20, 21, 30].map(horse_grade), [0, 1, 1, 2, 2, 3, 3]);
    assert!(!can_use_skills_while_riding(0));
    assert!(!can_use_skills_while_riding(20));
    assert!(can_use_skills_while_riding(21));
}

#[test]
fn the_white_lion_and_the_royal_tigers_teach_more() {
    assert_eq!(experience_bonus_percent(20_114), 30);
    assert_eq!(experience_bonus_percent(20_125), 30);
    assert_eq!(experience_bonus_percent(20_119), 0, "the black horse");
    assert_eq!(experience_bonus_percent(0), 0, "on foot");
}

#[test]
fn the_war_maps_and_the_underworld_are_closed_to_riders() {
    assert!([218, 110, 103].into_iter().all(is_map_closed_to_mounts));
    assert!(!is_map_closed_to_mounts(1));
}

#[test]
fn the_wedding_clothes_are_four_items() {
    assert_eq!((11_900..=11_905).filter(|vnum| is_wedding_clothing(*vnum)).collect::<Vec<_>>(), [11_901, 11_902, 11_903, 11_904]);
}
