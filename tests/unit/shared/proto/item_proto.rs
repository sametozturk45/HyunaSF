//! Unit tests of `src/shared/proto/src/item_proto.rs`; compiled into that module as its `tests` child.

use super::*;

/// Builds a data row with sensible defaults; `overrides` replace columns by index.
fn row(overrides: &[(usize, &str)]) -> String {
    let mut columns: Vec<String> = vec![
        "1", "Name", "ITEM_WEAPON", "WEAPON_SWORD", "2", "NONE", "NONE", "NONE", "NONE", "100", "50", "0", "0", "0", "LIMIT_NONE", "0", "LIMIT_NONE", "0",
        "APPLY_NONE", "0", "APPLY_NONE", "0", "APPLY_NONE", "0", "0", "0", "0", "0", "0", "0", "0", "0", "0",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    for (column, value) in overrides {
        columns[*column] = (*value).to_string();
    }
    columns.join("\t")
}

fn load(rows: &[String]) -> Result<ItemProtoSet, ProtoError> {
    let proto = format!("HEADER\r\n{}\r\n", rows.join("\r\n"));
    load_item_proto(&ItemProtoSources { proto: proto.as_bytes(), names: b"VNUM\tNAME\r\n", language_names: &[] })
}

#[test]
fn resolves_names_flags_and_columns() {
    let set = load(&[row(&[(0, "10"), (5, "ANTI_FEMALE | ANTI_SELL"), (7, "WEAR_WEAPON"), (14, "LEVEL"), (15, "30"), (18, "APPLY_MAX_HP"), (19, "500"), (24, "7")])]).unwrap();
    let item = &set.items[0];
    assert_eq!((item.vnum, item.kind, item.sub_type, item.size), (10, 1, 0, 2));
    assert_eq!(item.anti_flags, 1 | (1 << 8), "ANTI_FEMALE is bit 0, ANTI_SELL bit 8");
    assert_eq!(item.wear_flags, 1 << 4, "WEAR_WEAPON is bit 4");
    assert_eq!((item.limits[0].kind, item.limits[0].value), (1, 30));
    assert_eq!((item.applies[0].kind, item.applies[0].value), (1, 500));
    assert_eq!(item.values[0], 7);
    assert_eq!((item.limit_real_time_first_use_index, item.limit_timer_based_on_wear_index), (-1, -1));
}

#[test]
fn numeric_cells_are_taken_literally() {
    let set = load(&[row(&[(2, "3"), (3, "0"), (5, "12"), (14, "1"), (18, "5")])]).unwrap();
    let item = &set.items[0];
    assert_eq!((item.kind, item.anti_flags, item.limits[0].kind, item.applies[0].kind), (3, 12, 1, 5));
}

#[test]
fn vnum_ranges_and_invalid_ranges() {
    let item = &load(&[row(&[(0, "100~109")])]).unwrap().items[0];
    assert_eq!((item.vnum, item.vnum_range), (100, 9));
    assert!(matches!(load(&[row(&[(0, "0~5")])]), Err(ProtoError::InvalidVnum { .. })));
    assert!(matches!(load(&[row(&[(0, "50~40")])]), Err(ProtoError::InvalidVnum { .. })));
}

#[test]
fn unknown_type_sub_type_limit_and_apply_abort_the_load() {
    for (column, value) in [(2, "ITEM_BOGUS"), (3, "WEAPON_BOGUS"), (14, "LIMIT_BOGUS"), (18, "APPLY_BOGUS")] {
        let error = load(&[row(&[(column, value)])]).unwrap_err();
        assert!(matches!(error, ProtoError::InvalidValue { column: failed, .. } if failed == column), "column {column}: {error}");
    }
}

#[test]
fn the_apply_types_added_with_owsap_numbers_are_known() {
    let set = load(&[row(&[(18, "APPLY_RANDOM"), (19, "18"), (20, "APPLY_SUNGMA_STR"), (21, "10"), (22, "APPLY_ATTBONUS_STONE"), (23, "7")])]).unwrap();
    let applies: Vec<(u8, i32)> = set.items[0].applies.iter().map(|apply| (apply.kind, apply.value)).collect();
    assert_eq!(applies, [(244, 18), (239, 10), (214, 7)]);
    for (name, value) in [("APPLY_SUNGMA_HP", 240), ("APPLY_SUNGMA_MOVE", 241), ("APPLY_SUNGMA_IMMUNE", 242), ("APPLY_HIT_PCT", 243), ("APPLY_MOUNT", 118), ("APPLY_NONE", 0)] {
        assert_eq!(apply_type_value(name), value, "{name}");
    }
    // The unnamed numbers between stay unknown by name.
    assert_eq!(apply_type_value("APPLY_RESIST_FIST"), -1);
}

#[test]
fn unknown_flag_tokens_are_warned_about_not_fatal() {
    let set = load(&[row(&[(5, "ANTI_GET | ANTI_TYPO")])]).unwrap();
    assert_eq!(set.items[0].anti_flags, 1 << 6);
    assert!(set.warnings.iter().any(|warning| warning.contains("ANTI_TYPO")));
}

#[test]
fn size_is_clamped_and_sell_price_is_raised() {
    let tall = &load(&[row(&[(4, "9")])]).unwrap().items[0];
    let flat = &load(&[row(&[(4, "0")])]).unwrap().items[0];
    assert_eq!((tall.size, flat.size), (3, 1));

    let cheap = load(&[row(&[(9, "10"), (10, "500")])]).unwrap();
    assert_eq!(cheap.items[0].gold, 100, "gold is raised to shop_buy_price / 5");
    assert_eq!(cheap.warnings.len(), 1);
}

#[test]
fn real_time_limits_record_their_slot() {
    let item = &load(&[row(&[(14, "LEVEL"), (16, "REAL_TIME_FIRST_USE"), (17, "3600")])]).unwrap().items[0];
    assert_eq!(item.limit_real_time_first_use_index, 1);
    let item = &load(&[row(&[(14, "TIMER_BASED_ON_WEAR"), (15, "60")])]).unwrap().items[0];
    assert_eq!(item.limit_timer_based_on_wear_index, 0);
}

#[test]
fn locale_names_come_from_the_names_file_with_raw_bytes() {
    let proto = format!("HEADER\r\n{}\r\n", row(&[(0, "7")]));
    let set = load_item_proto(&ItemProtoSources {
        proto: proto.as_bytes(),
        names: b"VNUM\tNAME\r\n7\tS\xE9ra\r\n",
        language_names: &[(ItemLanguage::French, b"VNUM\tNAME\r\n7\tEp\xE9e\r\n")],
    })
    .unwrap();
    assert_eq!(set.items[0].locale_name.as_bytes(), b"S\xE9ra");
    assert_eq!(set.items[0].locale_name_fr.as_bytes(), b"Ep\xE9e");
    assert_eq!(set.items[0].locale_name_en.as_bytes(), b"", "languages without a file stay empty");
    assert_eq!(set.items[0].name.as_bytes(), b"Name", "the proto name stays as written");
}

#[test]
fn short_rows_are_an_error_and_items_are_sorted_by_vnum() {
    assert!(matches!(load_item_proto(&ItemProtoSources { proto: b"H\r\n1\t2\r\n", names: b"", language_names: &[] }), Err(ProtoError::MissingColumn { .. })));
    let set = load(&[row(&[(0, "30")]), row(&[(0, "10")]), row(&[(0, "20")])]).unwrap();
    assert_eq!(set.items.iter().map(|item| item.vnum).collect::<Vec<_>>(), vec![10, 20, 30]);
}
