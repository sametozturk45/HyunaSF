//! Unit tests of `src/db/src/repository/boot.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn material_pairs_follow_the_original_parser() {
    assert_eq!(parse_material_pairs(b"101,2/102,5"), vec![(101, 2), (102, 5)]);
    assert_eq!(parse_material_pairs(b"101"), vec![(101, 0)], "a missing count is zero");
    assert_eq!(parse_material_pairs(b"/x,3/7,1"), vec![(7, 1)], "segments must start with a digit");
    assert_eq!(parse_material_pairs(b""), vec![]);
}
