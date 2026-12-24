//! Unit tests of `src/client/app/src/game/shortcuts.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_first_letter_becomes_a_turkish_capital() {
    assert_eq!(["işaret", "ısı", "özel envanter", "I", "1-4", ""].map(capitalized), ["İşaret", "Isı", "Özel envanter", "I", "1-4", ""]);
}
