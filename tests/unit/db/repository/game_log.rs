//! Unit tests of `src/db/src/repository/game_log.rs`; compiled into that module as its `tests` child. The statements
//! themselves run in `tests/database/log_flow.rs`.

use super::*;

#[test]
fn none_is_null_and_long_texts_are_cut_by_characters() {
    assert_eq!(number(0), None);
    assert_eq!(number(4_280_000_001), Some(4_280_000_001));
    assert_eq!(text("", 24), None);
    assert_eq!(text("ığüşöç", 3).as_deref(), Some("ığü"));
}

#[test]
fn columns_of_ascii_text_get_nothing_else() {
    assert_eq!(ascii("srv1-ch1-core1", 32).as_deref(), Some("srv1-ch1-core1"));
    assert_eq!(ascii("çekirdek 1", 32).as_deref(), Some("ekirdek1"));
    assert_eq!(ascii("ş", 32), None);
    assert_eq!(ascii("abcdef", 4).as_deref(), Some("abcd"));
}

/// A lost connection must not cost the rows, so it must not look like a wrong row.
#[test]
fn an_unreachable_database_is_not_the_fault_of_the_row() {
    assert!(matches!(classify(sqlx::Error::PoolTimedOut), LogStoreError::Unavailable(_)));
}
