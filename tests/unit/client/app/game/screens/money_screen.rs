//! Unit tests of `src/client/app/src/game/screens/money_screen.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn amounts_are_written_in_groups_of_three_digits() {
    let written: Vec<String> = [0, 99, 999, 1000, 999_999, 1_250_000, 999_999_999_999, -1500].into_iter().map(grouped_amount).collect();
    assert_eq!(written, ["0", "99", "999", "1.000", "999.999", "1.250.000", "999.999.999.999", "-1.500"]);
}
