//! Unit tests of `src/client/app/src/game/chest.rs`; compiled into that module as its `tests` child.

use super::*;

const CHEST: u32 = 50_187;

fn item(page: u8, cell: u8) -> ChestItem {
    ChestItem { page, cell, vnum: 27_001, count: 1 }
}

fn look_with(items: Vec<ChestItem>) -> ChestLook {
    let mut look = ChestLook::new(6, CHEST, 10);
    assert!(look.take_contents(&ChestContents { chest_vnum: CHEST, items }));
    look
}

#[test]
fn the_number_is_the_sliders_share_of_the_stack_and_at_least_one() {
    let mut look = ChestLook::new(6, CHEST, 10);
    let mut amount_at = |stack, share| {
        look.stack = stack;
        look.set_share(share);
        look.amount()
    };
    assert_eq!([0.0, 0.05, 0.25, 0.99, 1.0, 7.0].map(|share| amount_at(10, share)), [1, 1, 2, 9, 10, 10]);
    assert_eq!(amount_at(1, 1.0), 1);
    assert_eq!(amount_at(2_000, 1.0), 850, "the server opens no more at once");
}

#[test]
fn the_number_follows_the_stack() {
    let mut look = ChestLook::new(6, CHEST, 10);
    look.set_share(1.0);
    look.stack = 3;
    assert_eq!(look.amount(), 3);
}

#[test]
fn pages_are_turned_as_far_as_there_are_any() {
    let mut look = look_with(vec![item(0, 3), item(1, 0)]);
    assert_eq!((look.page_count(), look.page()), (2, 0));
    let mut turned = |is_forward| {
        look.turn_page(is_forward);
        look.page()
    };
    assert_eq!([false, true, true, false].map(&mut turned), [0, 1, 1, 0]);
    assert_eq!((cell_over_all_pages(&item(1, 4)), first_cell_of_page(2)), (79, 150));
}

#[test]
fn only_an_answer_about_this_chest_counts_and_an_empty_one_says_so() {
    let mut look = ChestLook::new(6, CHEST, 10);
    assert!(!look.is_known_to_be_empty(), "not answered yet");
    assert!(!look.take_contents(&ChestContents { chest_vnum: 50_188, items: vec![] }));
    assert_eq!((look.is_known_to_be_empty(), look.page_count()), (false, 1));
    assert!(look_with(vec![]).is_known_to_be_empty());
    assert!(!look_with(vec![item(0, 0)]).is_known_to_be_empty());
}
