//! Unit tests of `src/db/src/handlers/account.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn empire_start_points_cover_the_three_empires_only() {
    assert_eq!(empire_start_point(1), Some((1, 469_300, 964_200)));
    assert_eq!(empire_start_point(3), Some((41, 969_600, 278_400)));
    assert_eq!(empire_start_point(0), None);
    assert_eq!(empire_start_point(4), None);
}
