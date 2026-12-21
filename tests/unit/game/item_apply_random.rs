//! Unit tests of `src/game/src/item_apply_random.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::apply_types::{APPLY_ATTBONUS_STONE, APPLY_SUNGMA_STR};
use hyunasf_protocol::generated::constants::{APPLY_ATTBONUS_MONSTER, APPLY_MAX_HP, APPLY_NORMAL_HIT_DAMAGE_BONUS};
use hyunasf_protocol::generated::tables::ItemApply;
use hyunasf_protocol::wire::FixedCString;

/// A line of the table: group, type, path and the values +0 .. +15 counting up from `first`.
fn line(group: u32, name: &str, path: u8, first: i32) -> String {
    let values: Vec<String> = (0..REFINE_LEVELS as i32).map(|level| (first + level).to_string()).collect();
    format!("{group}\t{name}\t{path}\t{}", values.join("\t"))
}

/// Group 18 with two types of two paths each, group 20 with one type of one path.
fn table() -> ItemApplyRandomTable {
    let text = [
        "# comment".to_string(),
        String::new(),
        line(18, "APPLY_NORMAL_HIT_DAMAGE_BONUS", 1, 10),
        line(18, "APPLY_NORMAL_HIT_DAMAGE_BONUS", 2, 100),
        line(18, "APPLY_ATTBONUS_MONSTER", 1, 20),
        line(18, "APPLY_ATTBONUS_MONSTER", 2, 200),
        line(20, "APPLY_ATTBONUS_STONE", 1, 30),
    ]
    .join("\r\n");
    ItemApplyRandomTable::parse(&text).unwrap()
}

fn item(vnum: u32, name: &str, applies: [(u32, i32); 3]) -> ItemTable {
    ItemTable { vnum, name: FixedCString::from_text(name), applies: applies.map(|(kind, value)| ItemApply { kind: kind as u8, value }), ..ItemTable::default() }
}

#[test]
fn the_table_reads_groups_types_and_paths() {
    let table = table();
    assert_eq!(table.group_count(), 2);
    assert_eq!(table.value(18, APPLY_NORMAL_HIT_DAMAGE_BONUS as u8, 1, 0), Some(10));
    assert_eq!(table.value(18, APPLY_NORMAL_HIT_DAMAGE_BONUS as u8, 2, 7), Some(107));
    assert_eq!(table.value(18, APPLY_ATTBONUS_MONSTER as u8, 2, 15), Some(215));
    assert_eq!(table.value(20, APPLY_ATTBONUS_STONE as u8, 1, 3), Some(33));
    assert_eq!(table.value(18, APPLY_ATTBONUS_STONE as u8, 1, 0), None, "the type is not in the group");
    assert_eq!(table.value(18, APPLY_ATTBONUS_MONSTER as u8, 3, 0), None, "no third path");
    assert_eq!(table.value(18, APPLY_ATTBONUS_MONSTER as u8, 0, 0), None, "paths count from 1");
    assert_eq!(table.value(19, APPLY_ATTBONUS_MONSTER as u8, 1, 0), None, "no such group");
}

#[test]
fn levels_outside_the_table_read_its_ends() {
    let table = table();
    assert_eq!(table.value(20, APPLY_ATTBONUS_STONE as u8, 1, 20), Some(45), "above +15 reads +15");
    assert_eq!(table.value(20, APPLY_ATTBONUS_STONE as u8, 1, -1), Some(30));
}

#[test]
fn a_broken_table_is_refused_with_the_line() {
    let refused = |text: &str| ItemApplyRandomTable::parse(text).unwrap_err();
    assert_eq!(refused(&line(1, "APPLY_NOT_A_BONUS", 1, 0)), ItemApplyRandomError::UnknownApplyType { line: 1, name: "APPLY_NOT_A_BONUS".into() });
    assert_eq!(refused(&line(1, "APPLY_NONE", 1, 0)), ItemApplyRandomError::UnknownApplyType { line: 1, name: "APPLY_NONE".into() }, "no bonus is not a bonus to roll");
    let short = line(1, "APPLY_MAX_HP", 1, 0).rsplit_once('\t').unwrap().0.to_string();
    assert_eq!(refused(&format!("# head\n{short}")), ItemApplyRandomError::ColumnCount { line: 2, found: 18 });
    assert_eq!(refused(&format!("{}\t0", line(1, "APPLY_MAX_HP", 1, 0))), ItemApplyRandomError::ColumnCount { line: 1, found: 20 }, "an extra column is no less wrong");
    assert!(matches!(refused(&line(1, "APPLY_MAX_HP", 1, 0).replace("\t5\t", "\tfive\t")), ItemApplyRandomError::InvalidNumber { line: 1, column: 9, .. }));
    assert!(matches!(refused(&line(1, "APPLY_MAX_HP", 1, 40_000)), ItemApplyRandomError::InvalidNumber { line: 1, column: 4, .. }), "values are 16 bit");
    assert!(matches!(refused(&line(0, "APPLY_MAX_HP", 1, 0)), ItemApplyRandomError::InvalidNumber { line: 1, column: 1, .. }), "groups count from 1");
    let skipped_path = [line(1, "APPLY_MAX_HP", 1, 0), line(1, "APPLY_MAX_HP", 3, 0)].join("\n");
    assert!(matches!(refused(&skipped_path), ItemApplyRandomError::PathOrder { line: 2, group: 1, path: 3, expected: 2, .. }));
    assert_eq!(refused("# only comments\n\n"), ItemApplyRandomError::Empty);
}

#[test]
fn every_type_and_every_path_of_a_group_comes_up() {
    let table = table();
    let mut random = fastrand::Rng::with_seed(7);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..400 {
        let rolled = table.roll(18, 4, &mut random).unwrap();
        assert_eq!(table.value(18, rolled.kind, rolled.path, 4), Some(rolled.value), "the value is the path's at the level");
        seen.insert((rolled.kind, rolled.path));
    }
    let monster = APPLY_ATTBONUS_MONSTER as u8;
    let normal_hit = APPLY_NORMAL_HIT_DAMAGE_BONUS as u8;
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), [(monster, 1), (monster, 2), (normal_hit, 1), (normal_hit, 2)]);
    assert_eq!(table.roll(99, 0, &mut random), None);
}

#[test]
fn a_new_item_rolls_its_random_slots_at_its_refine_level() {
    let table = table();
    let sword = item(363, "Serpent Sword+3", [(APPLY_RANDOM, 18), (APPLY_MAX_HP, 500), (APPLY_RANDOM, 20)]);
    let rolled = table.roll_item(&sword, &mut fastrand::Rng::with_seed(1));
    assert!(rolled[0].is_rolled() && !rolled[1].is_rolled());
    assert_eq!(table.value(18, rolled[0].kind, rolled[0].path, 3), Some(rolled[0].value));
    assert_eq!(rolled[2], RandomApply { kind: APPLY_ATTBONUS_STONE as u8, value: 33, path: 1 });
    let plain = item(11, "Sword+3", [(APPLY_MAX_HP, 500), (0, 0), (0, 0)]);
    assert_eq!(table.roll_item(&plain, &mut fastrand::Rng::with_seed(1)), RandomApplies::default());
}

#[test]
fn a_refine_keeps_type_and_path_and_reads_the_new_level() {
    let table = table();
    let monster = APPLY_ATTBONUS_MONSTER as u8;
    let rolled = [RandomApply { kind: monster, value: 203, path: 2 }, RandomApply::default(), RandomApply { kind: APPLY_ATTBONUS_STONE as u8, value: 33, path: 1 }];
    let next = item(364, "Serpent Sword+4", [(APPLY_RANDOM, 18), (APPLY_MAX_HP, 500), (APPLY_RANDOM, 20)]);
    assert_eq!(table.carry_over(&rolled, &next), [RandomApply { kind: monster, value: 204, path: 2 }, RandomApply::default(), RandomApply { kind: APPLY_ATTBONUS_STONE as u8, value: 34, path: 1 }]);
    // A failed scroll sends it a grade back: the same, at the lower level.
    let back = item(362, "Serpent Sword+2", [(APPLY_RANDOM, 18), (APPLY_MAX_HP, 500), (APPLY_RANDOM, 20)]);
    assert_eq!(table.carry_over(&rolled, &back)[0], RandomApply { kind: monster, value: 202, path: 2 });
    // An item that never rolled stays without (old items are not repaired).
    assert_eq!(table.carry_over(&RandomApplies::default(), &next), RandomApplies::default());
    // A type the new group does not have keeps type and path, with nothing to give.
    let other_group = item(365, "Other+5", [(APPLY_RANDOM, 20), (0, 0), (0, 0)]);
    assert_eq!(table.carry_over(&rolled, &other_group)[0], RandomApply { kind: monster, value: 0, path: 2 });
}

#[test]
fn every_group_of_the_item_table_must_be_in_the_table() {
    let table = table();
    let known = item(363, "Serpent Sword+3", [(APPLY_RANDOM, 18), (0, 0), (APPLY_RANDOM, 20)]);
    let unknown = item(500, "Broken+0", [(APPLY_MAX_HP, 19), (APPLY_RANDOM, 19), (0, 0)]);
    assert_eq!(table.check_items([&known]), Ok(()));
    assert_eq!(table.check_items([&known, &unknown]), Err(ItemApplyRandomError::MissingGroup { vnum: 500, group: 19 }));
}

#[test]
fn a_random_slot_gives_what_was_rolled_and_never_the_group_number() {
    let sword = item(363, "Serpent Sword+3", [(APPLY_RANDOM, 18), (APPLY_MAX_HP, 500), (APPLY_RANDOM, 20)]);
    let rolled = [RandomApply { kind: APPLY_SUNGMA_STR as u8, value: 11, path: 2 }, RandomApply::default(), RandomApply::default()];
    assert_eq!(effective_applies(&sword, &rolled), [(APPLY_SUNGMA_STR as u8, 11), (APPLY_MAX_HP as u8, 500), (0, 0)]);
}

/// The shipped table against the shipped item table: it reads, it has every group the items roll from (1..29, 32,
/// 34), and the type of a group 11 paths long (the element group of the mysterious talisman) keeps all of them.
#[test]
fn the_shipped_table_covers_the_shipped_item_table() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/server");
    let (Ok(text), Ok(proto), Ok(names)) = (
        std::fs::read_to_string(data.join("locale").join(ITEM_APPLY_RANDOM_FILE_NAME)),
        std::fs::read(data.join("proto/item_proto.txt")),
        std::fs::read(data.join("proto/item_names.txt")),
    ) else {
        eprintln!("skipping: data/server is not available");
        return;
    };
    let table = ItemApplyRandomTable::parse(&text).expect("the shipped table reads");
    assert_eq!(table.groups.keys().copied().collect::<Vec<_>>(), (1..=29).chain([32, 34]).collect::<Vec<_>>());
    assert_eq!(table.groups.values().map(|types| types.iter().map(|known| known.paths.len()).sum::<usize>()).sum::<usize>(), 274, "one path per line");
    assert_eq!(table.groups[&29].iter().map(|known| known.paths.len()).max(), Some(11));
    let items = hyunasf_proto::item_proto::load_item_proto(&hyunasf_proto::item_proto::ItemProtoSources { proto: &proto, names: &names, language_names: &[] }).expect("the shipped item table reads").items;
    assert_eq!(table.check_items(&items), Ok(()));
}
