//! Unit tests of `src/client/app/src/command_line.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn sizes_and_number_lists_are_parsed() {
    assert_eq!(parse_size("640x480").unwrap(), (640, 480));
    assert!(parse_size("0x10").is_err() && parse_size("640").is_err() && parse_size("9000x10").is_err());
    assert_eq!(parse_number_list("1, -2.5,3"), Some(vec![1.0, -2.5, 3.0]));
    assert_eq!(parse_number_list("1,a"), None);
    assert_eq!(parse_number_list("1,inf"), None);
}
