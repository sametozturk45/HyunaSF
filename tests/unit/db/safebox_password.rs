//! Unit tests of `src/db/src/safebox_password.rs`; compiled into that module as its `tests` child.

use super::*;

/// Few iterations: the tests are about the format, not about the time.
fn quick_hash(password: &[u8]) -> Vec<u8> {
    hash_with(password, b"0123456789abcdef", 2).into_bytes()
}

#[test]
fn a_hash_opens_for_its_own_password_only() {
    let stored = quick_hash(b"abc123");
    assert!(matches(&stored, b"abc123"));
    assert!(!matches(&stored, b"ABC123"), "upper and lower case differ");
    assert!(!matches(&stored, b"abc12"));
    assert!(!matches(&stored, &stored), "the stored text is no password");
}

#[test]
fn a_new_hash_hides_the_password_differs_every_time_and_fits_the_column() {
    let (first, second) = (hash(b"abc123").unwrap(), hash(b"abc123").unwrap());
    assert_ne!(first, second);
    assert!(first.starts_with("pbkdf2-sha256$100000$") && !first.contains("abc123"));
    assert!(first.len() <= 128, "`safebox.password` has 128 characters");
    assert!(matches(first.as_bytes(), b"abc123"));
}

#[test]
fn an_unset_password_is_the_default_one() {
    assert!(matches(b"", b"000000"));
    assert!(!matches(b"", b""));
    assert!(!matches(b"", b"123456"));
    assert!(!matches(&quick_hash(b"abc123"), b"000000"));
}

#[test]
fn a_readable_password_from_before_still_opens() {
    assert!(matches(b"abc123", b"abc123"));
    assert!(!matches(b"abc123", b"ABC123"));
}

#[test]
fn a_damaged_hash_opens_for_nobody() {
    for damaged in ["pbkdf2-sha256$", "pbkdf2-sha256$2$zz$00", "pbkdf2-sha256$2$00$0", "pbkdf2-sha256$2$00$", "pbkdf2-sha256$x$00$00"] {
        assert!(!matches(damaged.as_bytes(), b""), "{damaged}");
        assert!(!matches(damaged.as_bytes(), b"000000"), "{damaged}");
    }
}
