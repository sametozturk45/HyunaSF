//! Unit tests of `src/game/src/dragon_soul_table.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{APPLY_ENCHANT_ICE, APPLY_INT, APPLY_RESIST_ICE};

use super::*;

fn real_file() -> Vec<u8> {
    std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/server/locale/dragon_soul_table.txt")).unwrap()
}

/// The real file with one text replaced (its names are Korean, so the bytes are taken one character each).
fn changed_file(from: &str, to: &str) -> Vec<u8> {
    let text: String = real_file().into_iter().map(char::from).collect();
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1).chars().map(|character| character as u8).collect()
}

#[test]
fn the_real_table_has_six_types_with_their_bonuses() {
    let table = DragonSoulTable::parse(&real_file()).unwrap();
    assert_eq!(table.type_count(), 6);
    assert!(table.rules(10).is_none() && table.rules(17).is_none());
    let white = table.rules(11).unwrap();
    let basic: Vec<(u32, i32)> = white.basic.iter().map(|bonus| (u32::from(bonus.kind), bonus.value)).collect();
    assert_eq!(basic, [(APPLY_INT, 10), (APPLY_RESIST_ICE, 10), (APPLY_ENCHANT_ICE, 10)]);
    assert_eq!(white.counts[0], BonusCounts { basic: 1, additional_minimum: 0, additional_maximum: 0 });
    assert_eq!(white.counts[5], BonusCounts { basic: 3, additional_minimum: 0, additional_maximum: 3 });
}

#[test]
fn the_refines_have_the_prices_and_chances_of_the_file() {
    let table = DragonSoulTable::parse(&real_file()).unwrap();
    let rules = table.rules(13).unwrap();
    assert_eq!(rules.grade_refine(0).map(|refine| (refine.needed, refine.fee)), Some((2, 30_000)));
    assert_eq!(rules.grade_refine(5), None, "nothing is above the best class");
    assert_eq!(rules.step_refine(3).map(|refine| (refine.needed, refine.fee)), Some((2, 50_000)));
    assert_eq!(rules.step_refine(4), None);
    assert_eq!(rules.strength_refine(MATERIAL_DS_REFINE_NORMAL, 0), Some((10_000, 100.0)));
    assert_eq!(rules.strength_refine(MATERIAL_DS_REFINE_HOLLY, 5), Some((30_000, 40.0 - 10.0)));
    assert_eq!(rules.strength_refine(MATERIAL_DS_REFINE_NORMAL, 6), None);
    assert_eq!(rules.heart_charges, [0.0, 5.0, 15.0, 30.0, 50.0]);
}

#[test]
fn a_broken_table_is_refused_with_the_place_of_the_mistake() {
    assert!(matches!(DragonSoulTable::parse(b""), Err(DragonSoulTableError::MissingGroup(_))));
    assert_eq!(DragonSoulTable::parse(b"Group VnumMapper\n{\n"), Err(DragonSoulTableError::Unclosed));
    assert_eq!(DragonSoulTable::parse(b"}\n"), Err(DragonSoulTableError::NotOpened { line: 1 }));
    assert_eq!(DragonSoulTable::parse(b"Group A\n{\n1 2\n1 3\n}\n"), Err(DragonSoulTableError::Duplicate { line: 4, key: "1".to_string() }));
    let unknown = DragonSoulTable::parse(&changed_file("RESIST_ICE", "RESIST_ICY"));
    assert_eq!(unknown, Err(DragonSoulTableError::UnknownApplyType { group: "BasicApplys", name: "RESIST_ICY".to_string() }));
}
