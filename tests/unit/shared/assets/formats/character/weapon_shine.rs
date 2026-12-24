//! Unit tests of `src/shared/assets/src/formats/character/weapon_shine.rs`; compiled into that module as its `tests`
//! child.

use super::*;

#[test]
fn a_line_names_the_effect_of_a_weapon() {
    let table = WeaponShineTable::parse(b"57577\t\"D:\\Ymir Work\\glow\\dagger_glow.mse\"\r\n\r\n57575 \"d:/ymir work/glow/first.mse\"\r\nsword\t\"a.mse\"\r\n57576\r\n57575\t\"d:/ymir work/glow/sword_glow.mse\"\r\n");
    assert_eq!(table.len(), 2);
    assert_eq!(table.effect_file(57_577), Some("d:/ymir work/glow/dagger_glow.mse"));
    assert_eq!(table.effect_file(57_575), Some("d:/ymir work/glow/sword_glow.mse"), "the last line of a weapon counts");
    assert_eq!(table.effect_file(57_576), None);
    assert_eq!(table.rejected_lines, [4, 5]);
    assert!(WeaponShineTable::parse(b"").is_empty());
}
