//! Unit tests of `src/game/src/apply_names.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{APPLY_CON, APPLY_INT, APPLY_STR};

use super::*;

#[test]
fn names_are_found_whatever_their_case() {
    assert_eq!(apply_type_by_name("INT"), Some(APPLY_INT as u8));
    assert_eq!(apply_type_by_name("str"), Some(APPLY_STR as u8));
    assert_eq!(apply_type_by_name("Con"), Some(APPLY_CON as u8));
    assert_eq!(apply_type_by_name("NO_SUCH_BONUS"), None);
}
