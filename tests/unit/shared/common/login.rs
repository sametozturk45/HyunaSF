//! Unit tests of `src/shared/common/src/login.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn logins_are_trimmed_lowered_and_cut() {
    assert_eq!(normalize_login("  MyLogin \t"), "mylogin");
    assert_eq!(normalize_login(&"a".repeat(40)).len(), 30);
}

#[test]
fn only_letters_and_digits_make_a_valid_login() {
    assert!(is_valid_login("ab12"));
    assert!(!is_valid_login("a"));
    assert!(!is_valid_login(""));
    assert!(!is_valid_login("my login"));
    assert!(!is_valid_login("naïve1"));
}
