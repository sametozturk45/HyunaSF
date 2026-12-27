//! Unit tests of `src/game/src/mob_elements.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::combat::{ELEMENT_FIRE, ELEMENT_ICE};

const FIRE_KING: &str = "2206\t0\t1\t0\t0\t0\t0\t0\t-30\t0\t0\t0\t0";

#[test]
fn a_line_gives_the_powers_and_then_the_resistances() {
    let table = MobElementTable::parse(&format!("# comment\n\n{FIRE_KING}\r\n")).unwrap();
    let elements = table.of(2206).unwrap();
    assert_eq!((elements.powers.0, elements.resists.0), ([0, 1, 0, 0, 0, 0], [0, -30, 0, 0, 0, 0]));
    assert_eq!(table.of(101), None, "a monster that is not listed has no element");
}

#[test]
fn a_broken_table_is_refused_with_its_line() {
    let error = |text: &str| MobElementTable::parse(text).unwrap_err();
    assert_eq!(error("# only a comment"), MobElementsError::Empty);
    assert_eq!(error("2206\t1"), MobElementsError::ColumnCount { line: 1, found: 2 });
    assert_eq!(error(&format!("{FIRE_KING}\n{FIRE_KING}")), MobElementsError::Repeated { line: 2, vnum: 2206 });
    let negative_power = FIRE_KING.replacen("\t1\t", "\t-1\t", 1);
    assert_eq!(error(&negative_power), MobElementsError::InvalidNumber { line: 1, column: 3, text: "-1".to_string() });
    assert_eq!(error(&FIRE_KING.replace("-30", "weak")), MobElementsError::InvalidNumber { line: 1, column: 9, text: "weak".to_string() });
}

/// The shipped table: readable, about known monsters only, and every monster the monster table gives an element flag
/// has a power here.
#[test]
fn the_shipped_table_fits_the_monster_table() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/server");
    let table = MobElementTable::parse(&std::fs::read_to_string(data.join("locale").join(MOB_ELEMENTS_FILE_NAME)).unwrap()).unwrap();
    let monsters = String::from_utf8_lossy(&std::fs::read(data.join("proto/mob_proto.txt")).unwrap()).into_owned();
    let rows: HashMap<u32, String> = monsters.lines().skip(1).filter_map(|line| {
        let fields: Vec<&str> = line.split('\t').collect();
        Some((fields.first()?.parse().ok()?, (*fields.get(9)?).to_string()))
    }).collect();
    assert!(table.by_vnum.keys().all(|vnum| rows.contains_key(vnum)));
    let without_power: Vec<_> = rows.iter().filter(|(vnum, flags)| flags.contains("ATT_") && table.of(**vnum).is_none_or(|elements| elements.powers.0 == [0; ELEMENT_COUNT])).collect();
    assert!(without_power.is_empty(), "{without_power:?}");
    let ice_witch = table.of(6191).unwrap();
    assert_eq!((ice_witch.powers.0[ELEMENT_ICE], ice_witch.resists.0[ELEMENT_ICE]), (10, -30));
    assert_eq!(table.of(2206).unwrap().powers.0[ELEMENT_FIRE], 1);
}
