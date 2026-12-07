//! Unit tests of `src/shared/lua/src/format.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn general_format_picks_the_short_form() {
    assert_eq!(format_general(100000.0, 6, false), "100000");
    assert_eq!(format_general(1000000.0, 6, false), "1e+06");
    assert_eq!(format_general(0.0001, 6, false), "0.0001");
    assert_eq!(format_general(0.00001, 6, false), "1e-05");
    assert_eq!(format_general(123.456, 4, false), "123.5");
    assert_eq!(format_general(0.1 + 0.2, 14, false), "0.3");
    assert_eq!(format_general(0.0, 6, false), "0");
}

#[test]
fn exponent_format_has_two_digit_exponents() {
    assert_eq!(format_exponent(1500.0, 2, false), "1.50e+03");
    assert_eq!(format_exponent(0.00015, 1, true), "1.5E-04");
}
