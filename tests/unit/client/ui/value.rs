//! Unit tests of `src/client/ui/src/value.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn colors_are_read_in_three_lengths() {
    assert_eq!(Value::color_from_hexadecimal("fff"), Some(Value::Color([1.0; 4])));
    assert_eq!(Value::color_from_hexadecimal("ff000080"), Some(Value::Color([1.0, 0.0, 0.0, 128.0 / 255.0])));
    assert_eq!(Value::color_from_hexadecimal("00ff00"), Some(Value::Color([0.0, 1.0, 0.0, 1.0])));
    assert_eq!(Value::color_from_hexadecimal("ffff"), None);
    assert_eq!(Value::color_from_hexadecimal("ggg"), None);
}
