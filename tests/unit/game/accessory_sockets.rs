//! Unit tests of `src/game/src/accessory_sockets.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{ARMOR_BODY, ITEM_WEAPON, USE_CLEAN_SOCKET};

use super::*;

fn accessory(vnum: u32, sub_type: u32) -> ItemTable {
    ItemTable { vnum, kind: ITEM_ARMOR as u8, sub_type: sub_type as u8, ..ItemTable::default() }
}

fn bracelet(vnum: u32) -> ItemTable {
    accessory(vnum, ARMOR_WRIST)
}

fn belt() -> ItemTable {
    ItemTable { vnum: 18000, kind: ITEM_BELT as u8, ..ItemTable::default() }
}

fn scroll(vnum: u32, sub_type: u32) -> ItemTable {
    ItemTable { vnum, kind: ITEM_USE as u8, sub_type: sub_type as u8, ..ItemTable::default() }
}

fn diamond() -> ItemTable {
    scroll(50621, USE_ADD_ACCESSORY_SOCKET)
}

fn jewel(vnum: u32) -> ItemTable {
    scroll(vnum, USE_PUT_INTO_ACCESSORY_SOCKET)
}

/// Sockets with `jewels` in and `open` sockets open.
fn sockets(jewels: i32, open: i32) -> [i32; 6] {
    [jewels, open, 0, 0, 0, 0]
}

#[test]
fn bracelets_necklaces_earrings_and_belts_have_jewel_sockets_but_body_armors_and_weapons_do_not() {
    assert!(is_accessory_for_socket(&bracelet(14000)));
    assert!(is_accessory_for_socket(&accessory(16000, ARMOR_NECK)));
    assert!(is_accessory_for_socket(&accessory(17000, ARMOR_EAR)));
    assert!(is_accessory_for_socket(&belt()));
    assert!(!is_accessory_for_socket(&accessory(11200, ARMOR_BODY)));
    assert!(!is_accessory_for_socket(&ItemTable { kind: ITEM_WEAPON as u8, ..ItemTable::default() }));
}

#[test]
fn an_older_accessory_takes_the_ore_of_its_vnum_block() {
    assert!(can_put_into(&jewel(50623), &bracelet(14000)));
    assert!(can_put_into(&jewel(50623), &bracelet(14019)));
    assert!(can_put_into(&jewel(50624), &bracelet(14020)));
    assert!(!can_put_into(&jewel(50623), &bracelet(14020)));
    assert!(can_put_into(&jewel(50623), &accessory(16000, ARMOR_NECK)));
    // Past the twelve kinds of the first part the count starts over 170 vnums later.
    assert!(can_put_into(&jewel(50626), &bracelet(14240)));
}

#[test]
fn two_necklace_blocks_take_another_ore_than_their_place_says() {
    assert!(can_put_into(&jewel(50625), &accessory(16210, ARMOR_NECK)));
    assert!(!can_put_into(&jewel(50633), &accessory(16210, ARMOR_NECK)));
    assert!(can_put_into(&jewel(50626), &accessory(16239, ARMOR_NECK)));
}

#[test]
fn a_newer_accessory_takes_only_its_own_jewel() {
    assert!(can_put_into(&jewel(50634), &bracelet(14420)));
    assert!(can_put_into(&jewel(50634), &accessory(17229, ARMOR_EAR)));
    assert!(!can_put_into(&jewel(50623 + 21), &bracelet(14420)));
    assert!(can_put_into(&jewel(50639), &accessory(16570, ARMOR_NECK)));
}

#[test]
fn a_belt_takes_only_the_belt_jewel_and_a_ring_takes_nothing() {
    assert!(can_put_into(&scroll(18900, USE_PUT_INTO_BELT_SOCKET), &belt()));
    assert!(!can_put_into(&jewel(50623), &belt()));
    assert!(!can_put_into(&scroll(18900, USE_PUT_INTO_BELT_SOCKET), &ItemTable { kind: ITEM_RING as u8, ..ItemTable::default() }));
}

#[test]
fn a_diamond_opens_sockets_up_to_three() {
    let random = &mut fastrand::Rng::with_seed(1);
    let first = use_scroll(AccessoryScroll::AddSocket, &diamond(), &bracelet(14000), sockets(0, 0), random);
    assert_eq!(first, AccessoryOutcome { lines: vec![SOCKET_ADDED_LINE], sockets: sockets(0, 1), used_up: true });
    let full = use_scroll(AccessoryScroll::AddSocket, &diamond(), &bracelet(14000), sockets(1, 3), random);
    assert_eq!(full, AccessoryOutcome { lines: vec![NO_MORE_SOCKETS_LINE], sockets: sockets(1, 3), used_up: false });
    let not_an_accessory = use_scroll(AccessoryScroll::AddSocket, &diamond(), &accessory(11200, ARMOR_BODY), sockets(0, 0), random);
    assert_eq!((not_an_accessory.lines, not_an_accessory.used_up), (vec![NO_SOCKETS_HERE_LINE], false));
}

#[test]
fn a_jewel_goes_into_an_open_socket_by_chance_and_is_used_up_either_way() {
    let outcomes: Vec<AccessoryOutcome> = (0..100).map(|seed| use_scroll(AccessoryScroll::PutJewel, &jewel(50623), &bracelet(14000), sockets(1, 2), &mut fastrand::Rng::with_seed(seed))).collect();
    assert!(outcomes.iter().all(|outcome| outcome.used_up));
    let set = outcomes.iter().find(|outcome| outcome.lines == [JEWEL_SET_LINE]).expect("four in five jewels go in");
    assert_eq!(set.sockets, [2, 2, DEGRADE_SECONDS[2], 0, 0, 0], "two jewels in, half a day until one wears off");
    let lost = outcomes.iter().find(|outcome| outcome.lines == [JEWEL_LOST_LINE]).expect("one in five is lost");
    assert_eq!(lost.sockets, sockets(1, 2));
}

#[test]
fn a_jewel_needs_an_open_socket_and_the_right_accessory() {
    let random = &mut fastrand::Rng::with_seed(1);
    let put = |sockets: [i32; 6], random: &mut fastrand::Rng| use_scroll(AccessoryScroll::PutJewel, &jewel(50623), &bracelet(14000), sockets, random).lines;
    assert_eq!(put(sockets(0, 0), random), vec![ADD_SOCKET_FIRST_LINE]);
    assert_eq!(put(sockets(1, 1), random), vec![NO_FREE_SOCKET_LINE, USE_A_DIAMOND_LINE]);
    assert_eq!(put(sockets(3, 3), random), vec![FULL_LINE]);
    let wrong_ore = use_scroll(AccessoryScroll::PutJewel, &jewel(50630), &bracelet(14000), sockets(0, 1), random);
    assert_eq!((wrong_ore.lines, wrong_ore.used_up), (vec![DO_NOT_FIT_LINE], false));
}

#[test]
fn every_jewel_makes_the_accessory_bonuses_stronger_by_at_least_one_point_per_jewel() {
    assert_eq!(boosted_bonus(50, 0), 50);
    assert_eq!(boosted_bonus(50, 1), 55);
    assert_eq!(boosted_bonus(50, 3), 70);
    assert_eq!(boosted_bonus(5, 1), 6, "10% of 5 is less than one jewel");
    assert_eq!(boosted_bonus(5, 3), 8);
    assert_eq!(boosted_bonus(-10, 2), -8, "the original's MAX also lifts a negative bonus");
}

#[test]
fn the_jewels_in_never_exceed_the_open_sockets() {
    let mut item_sockets = sockets(0, 2);
    set_grade(&mut item_sockets, 3);
    assert_eq!(item_sockets[..3], [2, 2, DEGRADE_SECONDS[2]]);
}

#[test]
fn only_diamonds_and_jewels_are_accessory_scrolls() {
    assert_eq!(accessory_scroll(&diamond()), Some(AccessoryScroll::AddSocket));
    assert_eq!(accessory_scroll(&jewel(50623)), Some(AccessoryScroll::PutJewel));
    assert_eq!(accessory_scroll(&scroll(18900, USE_PUT_INTO_BELT_SOCKET)), Some(AccessoryScroll::PutJewel));
    assert_eq!(accessory_scroll(&scroll(39027, USE_CLEAN_SOCKET)), None);
    assert!(works_on_worn_items(&jewel(50623)));
    assert!(!works_on_worn_items(&scroll(18900, USE_PUT_INTO_BELT_SOCKET)));
}

#[test]
fn a_worn_jewel_loses_a_minute_of_its_time_and_wears_off_when_it_is_up() {
    assert_eq!(wear_down([2, 3, 3600, 0, 0, 0], 60), ([2, 3, 3540, 0, 0, 0], false));
    // The next jewel starts at its full time, never a shortened one (user decision, 2026-12-20).
    assert_eq!(wear_down([2, 3, 61, 0, 0, 0], 60), ([1, 3, DEGRADE_SECONDS[1], 0, 0, 0], true));
    assert_eq!(wear_down([1, 3, 30, 0, 0, 0], 60), ([0, 3, 0, 0, 0, 0], true), "the last jewel leaves no time running");
}

#[test]
fn an_accessory_without_jewels_does_not_wear() {
    assert_eq!(wear_down([0, 3, 0, 0, 0, 0], 60), ([0, 3, 0, 0, 0, 0], false));
    assert_eq!(wear_down([0, 0, 0, 0, 0, 0], 60), ([0, 0, 0, 0, 0, 0], false));
}
