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
    assert!(list.tick(0).ended.is_empty());
    assert_eq!(list.tick(0).ended.len(), 1);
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

/// A toggle skill that takes `sp_cost` SP a second.
fn aura(kind: u32, sp_cost: i32) -> Affect {
    Affect { sp_cost, ..Affect::plain(kind, 0, 0, 60) }
}

#[test]
fn effects_take_their_spell_points_every_second_until_they_cannot_be_paid() {
    let mut list = AffectList::default();
    list.push(aura(63, 25));
    list.push(aura(79, 10));
    list.push(speed_potion(60));
    assert_eq!(list.tick(35), AffectTick { ended: vec![], spent_spell_points: 35 });
    // The first one is paid, nothing is left for the second one.
    let tick = list.tick(34);
    assert_eq!((tick.spent_spell_points, tick.ended.iter().map(|affect| affect.kind).collect::<Vec<_>>()), (25, vec![79]));
    // The dear one ends without taking anything, the potion costs nothing.
    let tick = list.tick(24);
    assert_eq!((tick.spent_spell_points, tick.ended.iter().map(|affect| affect.kind).collect::<Vec<_>>()), (0, vec![63]));
    assert_eq!(list.all().len(), 1);
}

#[test]
fn the_database_learns_in_order_what_started_and_ended() {
    let ended = |kind, apply_on| AffectChange::Ended { kind, apply_on };
    let mut list = AffectList::default();
    let (weak, strong) = (Affect::plain(4, 1, 10, 60), Affect::plain(4, 1, 20, 60));
    list.push(weak.clone());
    list.replace(strong.clone());
    assert_eq!(list.take_changes(), [AffectChange::Started(weak.element()), ended(4, 1), AffectChange::Started(strong.element())]);
    assert!(list.take_changes().is_empty(), "everything is told once");
    // What comes from the database is no news for it, its end is.
    list.restore(speed_potion(1));
    assert!(list.take_changes().is_empty());
    list.tick(0);
    assert_eq!(list.take_changes(), [ended(AFFECT_UNIQUE_ABILITY, POINT_ATT_SPEED as u8)]);
    list.clear();
    assert_eq!(list.take_changes(), [ended(4, 1)]);
}

#[test]
fn premium_services_and_effects_of_the_moment_are_never_stored() {
    let mut list = AffectList::default();
    for kind in [500, 509, 215, 222, 533, 510] {
        list.push(Affect::plain(kind, 0, 0, 60));
    }
    assert_eq!(list.stored_elements().iter().map(|element| element.kind).collect::<Vec<_>>(), [510]);
    assert_eq!(list.take_changes().len(), 1);
}

#[test]
fn death_ends_the_buffs_but_not_the_potions() {
    let mut list = AffectList::default();
    for kind in [4, AFFECT_QUEST, AFFECT_UNIQUE_ABILITY, 534, 541, AFFECT_BLOCK_CHAT] {
        list.restore(Affect::plain(kind, 0, 0, 60));
    }
    assert_eq!(list.end_by_death().iter().map(|affect| affect.kind).collect::<Vec<_>>(), [4, AFFECT_QUEST]);
    assert_eq!(list.all().len(), 4);
    assert_eq!(list.take_changes().len(), 2);
}

#[test]
fn a_stored_effect_is_read_back_as_it_was() {
    let buff = Affect { flag: 21, sp_cost: 25, ..Affect::plain(63, 95, 40, 77) };
    let elixir = Affect { item_id: 900, ..Affect::plain(534, 0, 4, 1000) };
    assert_eq!(elixir.element().flag, 900, "the client finds the item of the elixir here");
    for affect in [buff, elixir] {
        assert_eq!(Affect::from_element(&affect.element()), affect);
    }
}
