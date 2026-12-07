//! Unit tests of `src/shared/proto/src/flags.rs`; compiled into that module as its `tests` child.

use super::*;

const NAMES: &[&str] = &["A", "B", "C"];

#[test]
fn flags_are_summed_per_bit() {
    assert_eq!(parse_flag_list(NAMES, "A | C", '|').value, 0b101);
    assert_eq!(parse_flag_list(NAMES, "  B ", '|').value, 0b010);
    assert_eq!(parse_flag_list(NAMES, "NONE", '|'), FlagParse::default(), "NONE means no flags and is not reported");
    assert_eq!(parse_flag_list(NAMES, "", '|').value, 0);
}

#[test]
fn mob_flags_use_commas() {
    assert_eq!(parse_flag_list(NAMES, "A,B", ',').value, 0b011);
    assert_eq!(parse_flag_list(NAMES, "A|B", ',').value, 0, "wrong separator matches nothing");
}

#[test]
fn a_repeated_token_is_added_twice_like_the_original() {
    assert_eq!(parse_flag_list(NAMES, "A | A", '|').value, 2);
}

#[test]
fn numbers_are_taken_literally_and_typos_are_reported() {
    assert_eq!(parse_flag_list(NAMES, "5", '|').value, 5);
    assert_eq!(parse_flag_list(NAMES, "-1", '|').value, -1);
    let report = parse_flag_list(NAMES, "A | TYPO", '|');
    assert_eq!((report.value, report.unknown_tokens), (1, vec!["TYPO".to_string()]));
}

#[test]
fn index_lookup_is_exact_and_reports_unknown_as_minus_one() {
    assert_eq!(lookup_index(NAMES, "C"), 2);
    assert_eq!(lookup_index(NAMES, " C "), -1, "callers trim where the original trimmed");
    assert_eq!(lookup_index(NAMES, "Z"), -1);
}
