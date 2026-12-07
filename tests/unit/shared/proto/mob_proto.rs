//! Unit tests of `src/shared/proto/src/mob_proto.rs`; compiled into that module as its `tests` child.

use super::*;

/// A complete 71 column mob row; `overrides` replace columns by index.
fn row(overrides: &[(usize, &str)]) -> String {
    let mut columns: Vec<String> = vec!["0".to_string(); 71];
    columns[0] = "101".into();
    columns[1] = "Wolf".into();
    columns[2] = "PAWN".into();
    columns[3] = "MONSTER".into();
    columns[4] = "MELEE".into();
    columns[6] = "SMALL".into();
    columns[7] = String::new();
    columns[9] = String::new();
    columns[10] = String::new();
    columns[12] = "wolf".into();
    for (column, value) in overrides {
        columns[*column] = (*value).to_string();
    }
    columns.join("\t")
}

fn load(rows: &[String]) -> Result<MobProtoSet, ProtoError> {
    let proto = format!("HEADER\r\n{}\r\n", rows.join("\r\n"));
    load_mob_proto(proto.as_bytes(), b"VNUM\tNAME\r\n101\tWild Dog\r\n")
}

#[test]
fn maps_the_columns_of_the_original_sequence() {
    let set = load(&[row(&[
        (5, "25"), (7, "AGGR,BERSERK"), (9, "ANIMAL,ORC"), (10, "STUN,POISON"), (11, "2"), (14, "30"), (18, "10"), (19, "20"), (20, "1500"), (27, "100"),
        (28, "150"), (34, "-5"), (40, "-1"), (51, "1.5"), (56, "3"), (57, "777"), (70, "9"),
    ])])
    .unwrap();
    let mob = &set.mobs[0];
    assert_eq!((mob.vnum, mob.rank, mob.kind, mob.battle_type, mob.level, mob.size), (101, 0, 0, 0, 25, 0));
    assert_eq!(mob.ai_flag, 1 | (1 << 7), "AGGR bit 0, BERSERK bit 7");
    assert_eq!(mob.race_flag, 1 | (1 << 4), "ANIMAL bit 0, ORC bit 4");
    assert_eq!(mob.immune_flag, 1 | (1 << 4), "STUN bit 0, POISON bit 4");
    assert_eq!((mob.empire, mob.str, mob.damage_range, mob.max_hp), (2, 30, [10, 20], 1500));
    assert_eq!((mob.attack_speed, mob.moving_speed), (100, 150));
    assert_eq!((mob.enchants[0], mob.resists[0]), (-5, -1), "enchants and resists are signed");
    assert_eq!(mob.dam_multiply, 1.5);
    assert_eq!((mob.skills[0].level, mob.skills[0].vnum, mob.revive_point), (3, 777, 9));
    assert_eq!(mob.mount_capacity, 0, "never copied by the original");
    assert_eq!(mob.mob_color, 0, "never copied by the original");
}

#[test]
fn locale_name_comes_from_the_names_file_else_the_proto_name() {
    let set = load(&[row(&[]), row(&[(0, "102"), (1, "Bear")])]).unwrap();
    assert_eq!(set.mobs[0].locale_name.as_bytes(), b"Wild Dog");
    assert_eq!(set.mobs[1].locale_name.as_bytes(), b"Bear");
    assert_eq!(set.mobs[1].name.as_bytes(), b"Bear");
}

#[test]
fn unknown_enums_are_stored_as_255_and_reported_flags_are_comma_separated() {
    let set = load(&[row(&[(2, "KINGDOM"), (7, "AGGR|COWARD")])]).unwrap();
    assert_eq!(set.mobs[0].size, 0, "SMALL is position 0 in the file's table");
    let blank = &load(&[row(&[(6, "")])]).unwrap();
    assert_eq!((blank.mobs[0].size, blank.warnings.len()), (255, 0), "a blank size is stored as -1 without a warning");
    assert_eq!(set.mobs[0].rank, 255, "the original stored -1 as a byte");
    assert_eq!(set.mobs[0].ai_flag, 0, "a pipe is not a mob flag separator");
    assert!(set.warnings.iter().any(|warning| warning.contains("KINGDOM")));
    assert!(set.warnings.iter().any(|warning| warning.contains("AGGR|COWARD")));
}

#[test]
fn short_rows_fail_and_results_are_sorted_by_vnum() {
    assert!(matches!(load_mob_proto(b"H\r\n1\tx\r\n", b""), Err(ProtoError::MissingColumn { .. })));
    let set = load(&[row(&[(0, "300")]), row(&[(0, "100")])]).unwrap();
    assert_eq!(set.mobs.iter().map(|mob| mob.vnum).collect::<Vec<_>>(), vec![100, 300]);
}
