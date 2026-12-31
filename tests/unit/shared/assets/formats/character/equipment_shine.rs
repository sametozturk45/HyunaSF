//! Unit tests of `src/shared/assets/src/formats/character/equipment_shine.rs`; compiled into that module as its `tests`
//! child.

use super::*;

fn effect_file(table: &EquipmentShineTable, vnum: u32) -> Option<&str> {
    table.shine_of(vnum).map(|entry| entry.effect_file.as_str())
}

#[test]
fn a_line_names_the_effect_of_an_item() {
    let table = EquipmentShineTable::parse(b"57577\t\"D:\\Ymir Work\\glow\\dagger_glow.mse\"\r\n\r\n57575 \"d:/ymir work/glow/first.mse\"\r\nsword\t\"a.mse\"\r\n57576\r\n57575\t\"d:/ymir work/glow/sword_glow.mse\"\r\n");
    assert_eq!(table.len(), 2);
    assert_eq!(effect_file(&table, 57_577), Some("d:/ymir work/glow/dagger_glow.mse"));
    assert_eq!(effect_file(&table, 57_575), Some("d:/ymir work/glow/sword_glow.mse"), "the last line of an item counts");
    assert_eq!(table.shine_of(57_576), None);
    assert_eq!(table.rejected_lines, [4, 5]);
    assert!(EquipmentShineTable::parse(b"").is_empty());
}

#[test]
fn a_line_may_name_the_bone_the_effect_is_made_for() {
    let table = EquipmentShineTable::parse(b"690001\t\"d:/ymir work/wings.mse\"\t\"Bip01 Spine2\"\r\n690002\t\"d:/ymir work/wings.mse\"\r\n690003\t\"d:/ymir work/wings.mse\"\t\"\"\r\n690004\t\"a.mse\"\t\"Bip01\"\t\"more\"\r\n");
    let bone_name = |vnum| table.shine_of(vnum).map(|entry| entry.bone_name.as_deref());
    assert_eq!((bone_name(690_001), bone_name(690_002)), (Some(Some("Bip01 Spine2")), Some(None)));
    assert_eq!(table.rejected_lines, [3, 4]);
}
