//! Unit tests of `src/game/src/gm.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::wire::FixedCString;

fn admins() -> Vec<AdminInfo> {
    let entry = |account: &str, name: &str, authority: i32| AdminInfo { account: FixedCString::from_text(account), name: FixedCString::from_text(name), authority, ..AdminInfo::default() };
    vec![entry("hyuna", "Hyuna", 5), entry("helper", "Helper", 1)]
}

#[test]
fn a_listed_character_on_its_account_gets_its_level() {
    assert_eq!(GmLevel::of_character(&admins(), "Hyuna", "hyuna"), GmLevel::IMPLEMENTOR);
    assert_eq!(GmLevel::of_character(&admins(), "Helper", "helper"), GmLevel::LOW_WIZARD);
}

#[test]
fn unlisted_characters_and_other_accounts_stay_players() {
    assert_eq!(GmLevel::of_character(&admins(), "Nobody", "hyuna"), GmLevel::PLAYER);
    // Somebody else creating a character with a game master's name gets nothing.
    assert_eq!(GmLevel::of_character(&admins(), "Hyuna", "intruder"), GmLevel::PLAYER);
    assert!(!GmLevel::PLAYER.is_game_master());
    assert!(GmLevel::LOW_WIZARD.is_game_master());
}

#[test]
fn levels_are_ordered_and_out_of_range_values_are_clamped() {
    assert!(GmLevel::GOD > GmLevel::HIGH_WIZARD && GmLevel::IMPLEMENTOR > GmLevel::GOD);
    let wild = vec![AdminInfo { account: FixedCString::from_text("a"), name: FixedCString::from_text("A"), authority: 99, ..AdminInfo::default() }];
    assert_eq!(GmLevel::of_character(&wild, "A", "a"), GmLevel::IMPLEMENTOR);
    let negative = vec![AdminInfo { account: FixedCString::from_text("a"), name: FixedCString::from_text("A"), authority: -3, ..AdminInfo::default() }];
    assert_eq!(GmLevel::of_character(&negative, "A", "a"), GmLevel::PLAYER);
}
