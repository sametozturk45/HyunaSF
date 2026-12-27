//! Unit tests of `src/client/app/src/game/monster_elements.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_monster_without_elements_shows_none() {
    assert_eq!(elements_strongest_first([0; ELEMENT_COUNT]), []);
}

#[test]
fn strengths_are_told_in_the_order_of_the_packet() {
    for (index, element) in MonsterElement::ALL.into_iter().enumerate() {
        let mut strengths = [0; ELEMENT_COUNT];
        strengths[index] = 1;
        assert_eq!(elements_strongest_first(strengths), [element]);
    }
    assert_eq!(MonsterElement::ALL.map(MonsterElement::class_name), ["electricity", "fire", "ice", "wind", "earth", "darkness"]);
}

#[test]
fn the_strongest_element_comes_first() {
    assert_eq!(elements_strongest_first([10, 0, 90, 40, 0, 0]), [MonsterElement::Ice, MonsterElement::Wind, MonsterElement::Electricity]);
}

#[test]
fn of_equally_strong_elements_the_later_one_comes_first_as_in_the_original() {
    assert_eq!(elements_strongest_first([1, 1, 0, 0, 0, 1]), [MonsterElement::Darkness, MonsterElement::Fire, MonsterElement::Electricity]);
}
