//! Unit tests of `src/game/src/affects.rs`; compiled into that module as its `tests` child.

use super::*;

fn speed_potion(seconds: i32) -> Affect {
    Affect::plain(AFFECT_UNIQUE_ABILITY, POINT_ATT_SPEED as u8, 10, seconds)
}

#[test]
fn the_same_effect_cannot_be_added_twice() {
    let mut list = AffectList::default();
    assert!(list.add(speed_potion(600)));
    assert!(!list.add(speed_potion(600)));
    assert_eq!(list.bonus_of(POINT_ATT_SPEED as u8), 10);
    assert_eq!(list.bonus_of(POINT_MOV_SPEED as u8), 0);
}

#[test]
fn effects_end_after_their_seconds() {
    let mut list = AffectList::default();
    list.add(speed_potion(2));
    assert!(list.tick().is_empty());
    assert_eq!(list.tick().len(), 1);
    assert!(list.is_empty());
}

#[test]
fn only_speed_applies_are_points_so_far() {
    assert_eq!(point_of_apply(APPLY_ATT_SPEED), Some(POINT_ATT_SPEED));
    assert_eq!(point_of_apply(1), None);
}

#[test]
fn a_skill_keeps_one_effect_per_point_and_replaces_them_when_cast_again() {
    let mut list = AffectList::default();
    list.push(Affect { flag: 5, ..Affect::plain(7, POINT_ATT_SPEED as u8, 10, 60) });
    list.push(Affect::plain(7, POINT_MOV_SPEED as u8, 20, 60));
    assert!(list.has_kind(7));
    let replaced = list.replace(Affect::plain(7, POINT_ATT_SPEED as u8, 15, 60));
    assert_eq!(replaced.len(), 2);
    assert_eq!(list.all().len(), 1);
    assert_eq!(list.remove_kind(7).len(), 1);
    assert!(list.is_empty());
}

#[test]
fn look_effects_become_bits_from_zero() {
    let mut list = AffectList::default();
    list.push(Affect { flag: 1, ..Affect::plain(7, 0, 0, 10) });
    list.push(Affect { flag: 34, ..Affect::plain(8, 0, 0, 10) });
    list.push(Affect::plain(9, 0, 0, 10));
    assert_eq!(list.flag_bits(), [1, 1 << 1]);
}
