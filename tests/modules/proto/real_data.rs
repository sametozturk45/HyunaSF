//! The loaders against the real proto files of the server, and the name tables against the
//! constants generated from the C++ headers (the numbers the game protocol really uses).
//!
//! Real-data tests are skipped (with a notice) when `data/server/` is missing.

use std::collections::HashMap;
use std::path::PathBuf;

use hyunasf_proto::item_proto::{ItemProtoSources, load_item_proto};
use hyunasf_proto::mob_proto::load_mob_proto;
use hyunasf_proto::tables::{ITEM_APPLY_TYPE_NAMES, ITEM_LIMIT_TYPE_NAMES, ITEM_TYPE_NAMES, ITEM_WEAR_FLAG_NAMES};

/// Groups warnings by kind (digits and quoted values removed) for a readable summary.
fn summarize(warnings: &[String]) -> Vec<(usize, String)> {
    let mut groups: HashMap<String, usize> = HashMap::new();
    for warning in warnings {
        let kind: String = warning.split_once(": ").map_or(warning.as_str(), |(_, rest)| rest).chars().filter(|c| !c.is_ascii_digit()).collect();
        let kind = kind.split('`').next().unwrap_or("").split('[').next().unwrap_or("").trim().to_string();
        *groups.entry(kind).or_default() += 1;
    }
    let mut groups: Vec<(usize, String)> = groups.into_iter().map(|(kind, count)| (count, kind)).collect();
    groups.sort_by(|a, b| b.cmp(a));
    groups
}

fn conf_file(name: &str) -> Option<Vec<u8>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/server/proto").join(name);
    match std::fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(_) => {
            eprintln!("skipping: {} not available", path.display());
            None
        }
    }
}

#[test]
fn loads_every_item_of_the_real_item_proto() {
    let (Some(proto), Some(names)) = (conf_file("item_proto.txt"), conf_file("item_names.txt")) else { return };
    let set = load_item_proto(&ItemProtoSources { proto: &proto, names: &names, language_names: &[] }).expect("the shipped item_proto loads");

    assert_eq!(set.items.len(), 11_627, "one item per data row");
    assert!(set.items.windows(2).all(|pair| pair[0].vnum <= pair[1].vnum), "sorted by vnum");

    let count_of_kind = |kind: &str| {
        let value = ITEM_TYPE_NAMES.iter().position(|name| *name == kind).expect("known type") as u8;
        set.items.iter().filter(|item| item.kind == value).count()
    };
    // Counts taken straight from the TSV (cut -f3 | sort | uniq -c).
    assert_eq!(count_of_kind("ITEM_ARMOR"), 3936);
    assert_eq!(count_of_kind("ITEM_COSTUME"), 2297);
    assert_eq!(count_of_kind("ITEM_WEAPON"), 2065);

    let yang = set.items.iter().find(|item| item.vnum == 1).expect("item 1 exists");
    assert_eq!(yang.kind, 9, "ITEM_ELK");
    assert_eq!(yang.locale_name.as_bytes(), b"Yang", "locale name comes from item_names.txt");
    println!("item warnings: {} {:?}", set.warnings.len(), summarize(&set.warnings));
}

/// AR1 of `docs/plans/apply-random.md`: the random base bonuses of the serpent and Yohara items say `APPLY_RANDOM
/// <group>` and the lost fixed bonuses of two pets and a mount are back; a value under `APPLY_NONE` is left only on
/// the 19 costume weapons, whose bonus nobody knows (left out of the plan on purpose).
#[test]
fn only_the_costume_weapons_still_carry_a_value_under_no_apply() {
    use hyunasf_protocol::apply_types::{APPLY_HIT_PCT, APPLY_RANDOM, APPLY_SUNGMA_HP, APPLY_SUNGMA_MOVE, APPLY_SUNGMA_STR};
    let (Some(proto), Some(names)) = (conf_file("item_proto.txt"), conf_file("item_names.txt")) else { return };
    let set = load_item_proto(&ItemProtoSources { proto: &proto, names: &names, language_names: &[] }).expect("the shipped item_proto loads");

    let with_lost_value: Vec<u32> = set.items.iter().filter(|item| item.applies.iter().any(|apply| apply.kind == 0 && apply.value != 0)).map(|item| item.vnum).collect();
    let costume_weapons = [40213, 40219, 40225, 40226, 40232, 40233, 40239, 40240, 40246, 40247, 40253, 40254, 40260, 40261, 40268, 40274, 40288, 40295, 40302];
    assert_eq!(with_lost_value, costume_weapons);

    let random_items = set.items.iter().filter(|item| item.applies.iter().any(|apply| u32::from(apply.kind) == APPLY_RANDOM)).count();
    let random_applies = set.items.iter().flat_map(|item| item.applies.iter()).filter(|apply| u32::from(apply.kind) == APPLY_RANDOM).count();
    assert_eq!((random_items, random_applies), (478, 1064));

    let applies_of = |vnum: u32| set.items.iter().find(|item| item.vnum == vnum).expect("item exists").applies.iter().map(|apply| (u32::from(apply.kind), apply.value)).collect::<Vec<_>>();
    for pet in [53308, 53317] {
        assert_eq!(applies_of(pet), [(APPLY_HIT_PCT, 5), (APPLY_SUNGMA_HP, 5), (0, 0)], "pet {pet}");
    }
    assert_eq!(applies_of(71260)[1..], [(APPLY_SUNGMA_STR, 10), (APPLY_SUNGMA_MOVE, 10)]);
    assert_eq!(applies_of(360), [(APPLY_RANDOM, 18), (APPLY_RANDOM, 19), (APPLY_RANDOM, 20)], "serpent sword +0");
}

#[test]
fn loads_every_mob_of_the_real_mob_proto() {
    let (Some(proto), Some(names)) = (conf_file("mob_proto.txt"), conf_file("mob_names.txt")) else { return };
    let set = load_mob_proto(&proto, &names).expect("the shipped mob_proto loads");

    assert_eq!(set.mobs.len(), 2_945, "one mob per data row");
    assert!(set.mobs.windows(2).all(|pair| pair[0].vnum <= pair[1].vnum), "sorted by vnum");
    let wild_dog = set.mobs.iter().find(|mob| mob.vnum == 101).expect("mob 101 exists");
    assert_eq!(wild_dog.locale_name.as_bytes(), b"Wild Dog");
    println!("mob warnings: {} {:?}", set.warnings.len(), summarize(&set.warnings));
}

/// `NAME -> value` for every `pub const NAME: <type> = <value>;` of the generated constants.
fn generated_constants() -> HashMap<String, i64> {
    include_str!("../../../src/shared/protocol/src/generated/constants.rs")
        .lines()
        .filter_map(|line| {
            let line = line.trim().strip_prefix("pub const ")?;
            let (name, rest) = line.split_once(':')?;
            let value = rest.split('=').nth(1)?.trim().trim_end_matches(';').trim();
            Some((name.trim().to_string(), value.parse().ok()?))
        })
        .collect()
}

/// The proto name tables derive a value from the position of a name. That only works if the
/// position equals the value of the same-named constant in the C++ headers; this proves it.
fn assert_positions_match_constants(table: &[&str], label: &str, constant_name: impl Fn(&str) -> String) {
    let constants = generated_constants();
    let mut checked = 0;
    for (position, name) in table.iter().enumerate() {
        if let Some(value) = constants.get(&constant_name(name)) {
            assert_eq!(*value, position as i64, "{label}: `{name}` sits at position {position} but the header says {value}");
            checked += 1;
        }
    }
    assert!(checked * 2 > table.len(), "{label}: only {checked} of {} names have a matching constant", table.len());
    println!("{label}: {checked}/{} names verified against the C++ headers", table.len());
}

#[test]
fn item_type_names_match_the_header_values() {
    assert_positions_match_constants(ITEM_TYPE_NAMES, "item types", |name| name.to_string());
}

#[test]
fn apply_type_names_match_the_header_values() {
    assert_positions_match_constants(ITEM_APPLY_TYPE_NAMES, "apply types", |name| name.to_string());
}

#[test]
fn limit_type_names_match_the_header_values() {
    // The file says `LEVEL`, the header calls it `LIMIT_LEVEL`.
    assert_positions_match_constants(ITEM_LIMIT_TYPE_NAMES, "limit types", |name| if name.starts_with("LIMIT_") { name.to_string() } else { format!("LIMIT_{name}") });
}

/// Positions whose bit differs from the header mask (or that have no header constant), as
/// `NAME@position: ...` lines.
fn bit_mismatches(table: &[&str], constant_name: impl Fn(&str) -> String) -> Vec<String> {
    let constants = generated_constants();
    table
        .iter()
        .enumerate()
        .filter_map(|(position, name)| match constants.get(&constant_name(name)) {
            None => Some(format!("{name}@{position}: no header constant")),
            Some(mask) if *mask != 1 << position => Some(format!("{name}@{position}: header bit {}", mask.trailing_zeros())),
            Some(_) => None,
        })
        .collect()
}

/// KNOWN DISCREPANCIES OF THE ORIGINAL SERVER, reproduced on purpose.
///
/// `ProtoReader.cpp` derives flag bits from the *position* of a name in its own tables, but several
/// tables do not line up with the masks of `item_length.h` / `length.h` (the values the game
/// compares against). The port keeps the original output so behaviour is unchanged; this test pins
/// the exact list so any difference is a conscious decision. See docs/reference/legacy-findings.md.
#[test]
fn known_discrepancies_with_the_cpp_headers_are_pinned() {
    let anti_alias = |name: &str| match name {
        "ANTI_MUSA" => "ITEM_ANTIFLAG_WARRIOR".to_string(),
        "ANTI_MUDANG" => "ITEM_ANTIFLAG_SHAMAN".to_string(),
        other => format!("ITEM_ANTIFLAG_{}", other.trim_start_matches("ANTI_")),
    };
    // Only the two pet bits are beyond the header: harmless extensions.
    assert_eq!(
        bit_mismatches(hyunasf_proto::tables::ITEM_ANTI_FLAG_NAMES, anti_alias),
        ["ANTI_PET20@19: no header constant", "ANTI_PET21@20: no header constant"]
    );

    // SHIELD and UNIQUE trade places: 163 shield and 110 unique rows of the shipped item_proto are affected.
    assert_eq!(
        bit_mismatches(ITEM_WEAR_FLAG_NAMES, |name| format!("WEARABLE_{}", name.trim_start_matches("WEAR_"))),
        ["WEAR_SHIELD@7: header bit 8", "WEAR_UNIQUE@8: header bit 7"]
    );

    // The table skips the header's unused bit 5, so UNIQUE..QUEST_GIVE sit one bit low and the repeated
    // alternative spellings at 14-18 land on unrelated bits: 166 rows of the shipped item_proto are affected.
    let item_flag = |name: &str| format!("ITEM_FLAG_{}", name.trim_start_matches("ITEM_").replace("TUNABLE", "REFINEABLE"));
    assert_eq!(
        bit_mismatches(hyunasf_proto::tables::ITEM_FLAG_NAMES, item_flag),
        [
            "ITEM_UNIQUE@5: header bit 6",
            "ITEM_MAKECOUNT@6: header bit 7",
            "ITEM_IRREMOVABLE@7: header bit 8",
            "CONFIRM_WHEN_USE@8: header bit 9",
            "QUEST_USE@9: header bit 10",
            "QUEST_USE_MULTIPLE@10: header bit 11",
            "QUEST_GIVE@11: header bit 12",
            "ITEM_QUEST@12: no header constant",
            "STACKABLE@14: header bit 2",
            "SLOW_QUERY@15: header bit 4",
            "REFINEABLE@16: header bit 0",
            "IRREMOVABLE@17: header bit 8",
            "ITEM_APPLICABLE@18: header bit 14",
        ]
    );

    // Mob AI: JINNO and CHUNJO are swapped, SPAWN_ANIMATION sits at bit 12 instead of 22.
    let ai_flag = |name: &str| {
        let renamed = match name {
            "AGGR" => "AGGRESSIVE",
            "NOATTSHINSU" => "NOATTACKSHINSU",
            "NOATTCHUNJO" => "NOATTACKCHUNJO",
            "NOATTJINNO" => "NOATTACKJINNO",
            "ATTMOB" => "ATTACKMOB",
            other => other,
        };
        format!("AIFLAG_{renamed}")
    };
    assert_eq!(
        bit_mismatches(hyunasf_proto::tables::MOB_AI_FLAG_NAMES, ai_flag),
        ["NOATTCHUNJO@4: header bit 5", "NOATTJINNO@5: header bit 4", "SPAWN_ANIMATION@12: header bit 22"]
    );

    // These two line up completely.
    assert!(bit_mismatches(hyunasf_proto::tables::MOB_RACE_FLAG_NAMES, |name| format!("RACE_FLAG_{}", if name == "ZODIAC" { "CZ" } else { name })).is_empty());
    assert!(bit_mismatches(hyunasf_proto::tables::MOB_IMMUNE_FLAG_NAMES, |name| format!("IMMUNE_{name}")).is_empty());

    // Mob size is a value, not a mask: the file's SMALL/MEDIUM/BIG start at 0 while the header's start at 1.
    let constants = generated_constants();
    let sizes: Vec<(usize, i64)> = hyunasf_proto::tables::MOB_SIZE_NAMES.iter().enumerate().map(|(position, name)| (position, constants[&format!("MOBSIZE_{name}")])).collect();
    assert_eq!(sizes, [(0, 1), (1, 2), (2, 3)]);
}
