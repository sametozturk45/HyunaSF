//! Unit tests of `src/game/src/text_blocks.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_field_in_quotes_may_contain_spaces() {
    assert_eq!(fields_of("Leader\t\"Hungry  Wolf\"\t172"), ["Leader", "Hungry  Wolf", "172"]);
    assert_eq!(fields_of("  1 Wolf\t 101  "), ["1", "Wolf", "101"]);
    assert_eq!(fields_of("1 \"\" 101"), ["1", "", "101"]);
}

#[test]
fn a_line_with_an_open_quote_is_left_out() {
    assert!(fields_of("Leader \"Hungry Wolf 172").is_empty());
    let blocks = blocks("Group a\n{\n\tLeader \"Wolf 172\n\tVnum 5\n}\n");
    assert_eq!(blocks[0].value_of("leader"), None);
    assert_eq!(blocks[0].value_of("vnum"), Some(&vec!["5".to_string()]));
}
