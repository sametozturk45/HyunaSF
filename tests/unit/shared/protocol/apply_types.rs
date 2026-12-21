//! Unit tests of `src/shared/protocol/src/apply_types.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::generated::constants::{APPLY_MOUNT, MAX_APPLY_NUM};

#[test]
fn the_added_types_carry_the_numbers_of_owsap() {
    assert_eq!([APPLY_ATTBONUS_STONE, APPLY_SUNGMA_STR, APPLY_SUNGMA_HP, APPLY_SUNGMA_MOVE, APPLY_SUNGMA_IMMUNE, APPLY_HIT_PCT, APPLY_RANDOM], [214, 239, 240, 241, 242, 243, 244]);
}

#[test]
fn the_added_types_do_not_take_a_number_of_the_original_list_and_fit_a_byte() {
    for (value, name) in APPLY_TYPE_EXTENSIONS {
        assert!(value >= MAX_APPLY_NUM, "{name} ({value}) collides with the original list (up to APPLY_MOUNT, {APPLY_MOUNT})");
        assert!(value <= u32::from(u8::MAX), "{name} ({value}) does not fit the apply byte of the packets");
    }
}

#[test]
fn names_and_numbers_resolve_both_ways() {
    assert_eq!(extension_by_name("APPLY_RANDOM"), Some(244));
    assert_eq!(extension_by_name("APPLY_HIT_PCT"), Some(243));
    assert_eq!(extension_by_name("APPLY_MAX_HP"), None, "the original names are not in this list");
    assert_eq!(extension_name(214), Some("APPLY_ATTBONUS_STONE"));
    assert_eq!(extension_name(5), None);
    for (value, name) in APPLY_TYPE_EXTENSIONS {
        assert_eq!(extension_name(value), Some(name));
    }
}
