//! Checks of `special_item_group.txt` (chest contents, attribute sets of special items). The Rust server reads the
//! chests of the file (`hyunasf_game_service::treasure_chests`); the rules here are the original's (`ITEM_MANAGER::ReadSpecialDropItemFile`,
//! `game/src/item_manager_read_tables.cpp:115`):
//! * every group needs `Vnum` (otherwise the original refuses to boot); a second group with the same vnum is ignored;
//! * `Type attr` rows are `<n> <apply type> <value>` with an apply name the server knows ([`APPLY_TYPE_SCRIPT_NAMES`]);
//! * other rows are `<n> <item vnum or name> <count> <probability> [<rare>]`; the item must exist, or the field must be
//!   one of the keywords [`ROW_KEYWORDS`] (otherwise the original refuses to boot); a probability of 0 drops the row;
//! * `Type` other than `pct` / `quest` / `special` / `attr` silently means a normal group.

use std::collections::BTreeMap;

use super::groups::check_group_syntax;
use super::{DataCheck, DataSet, issue, required_text};
use crate::formats::group_text::parse_group_text;
use crate::issues::{Issue, Severity};

const FILE: &str = "special_item_group.txt";

/// Words a row may name instead of an item (`exp`, `mob`, ...). `bleeding` exists because the original enables
/// `ENABLE_WOLFMAN_CHARACTER`; the Korean spelling of `exp` is also accepted there (not listed, it is CP949 text).
pub const ROW_KEYWORDS: &[&str] = &["exp", "mob", "slow", "drain_hp", "poison", "bleeding", "group"];

/// Group types the original knows.
const GROUP_TYPES: &[&str] = &["pct", "quest", "special", "attr"];

/// Apply type names of the server's scripts and data files (`c_aApplyTypeNames`, `game/src/constants.cpp:1380`;
/// matched without regard to case). Shared with `blend.txt`.
pub const APPLY_TYPE_SCRIPT_NAMES: &[&str] = &[
    "STR", "DEX", "CON", "INT", "MAX_HP", "MAX_SP", "MAX_STAMINA", "POISON_REDUCE", "EXP_DOUBLE_BONUS", "GOLD_DOUBLE_BONUS", "ITEM_DROP_BONUS", "HP_REGEN", "SP_REGEN",
    "ATTACK_SPEED", "MOVE_SPEED", "CAST_SPEED", "ATT_BONUS", "DEF_BONUS", "MAGIC_ATT_GRADE", "MAGIC_DEF_GRADE", "SKILL", "ATTBONUS_ANIMAL", "ATTBONUS_UNDEAD",
    "ATTBONUS_DEVIL", "ATTBONUS_HUMAN", "ADD_BOW_DISTANCE", "DODGE", "BLOCK", "RESIST_SWORD", "RESIST_TWOHAND", "RESIST_DAGGER", "RESIST_BELL", "RESIST_FAN",
    "RESIST_BOW", "RESIST_FIRE", "RESIST_ELEC", "RESIST_MAGIC", "RESIST_WIND", "REFLECT_MELEE", "REFLECT_CURSE", "RESIST_ICE", "RESIST_EARTH", "RESIST_DARK",
    "RESIST_CRITICAL", "RESIST_PENETRATE", "POISON", "SLOW", "STUN", "STEAL_HP", "STEAL_SP", "MANA_BURN_PCT", "CRITICAL", "PENETRATE", "KILL_SP_RECOVER",
    "KILL_HP_RECOVER", "PENETRATE_PCT", "CRITICAL_PCT", "POISON_PCT", "STUN_PCT", "ATT_BONUS_TO_WARRIOR", "ATT_BONUS_TO_ASSASSIN", "ATT_BONUS_TO_SURA",
    "ATT_BONUS_TO_SHAMAN", "ATT_BONUS_TO_MONSTER", "ATT_BONUS_TO_MOB", "MALL_ATTBONUS", "MALL_EXPBONUS", "MALL_DEFBONUS", "MALL_ITEMBONUS", "MALL_GOLDBONUS",
    "MAX_HP_PCT", "MAX_SP_PCT", "SKILL_DAMAGE_BONUS", "NORMAL_HIT_DAMAGE_BONUS", "SKILL_DEFEND_BONUS", "NORMAL_HIT_DEFEND_BONUS", "PCBANG_EXP_BONUS",
    "PCBANG_DROP_BONUS", "RESIST_WARRIOR", "RESIST_ASSASSIN", "RESIST_SURA", "RESIST_SHAMAN", "INFINITE_AFFECT_DURATION", "ENERGY", "COSTUME_ATTR_BONUS",
    "MAGIC_ATTBONUS_PER", "MELEE_MAGIC_ATTBONUS_PER", "BLEEDING_REDUCE", "BLEEDING_PCT", "ATT_BONUS_TO_WOLFMAN", "RESIST_WOLFMAN", "RESIST_CLAW",
    "ACCEDRAIN_RATE", "RESIST_MAGIC_REDUCTION", "ENCHANT_ELECT", "ENCHANT_FIRE", "ENCHANT_ICE", "ENCHANT_WIND", "ENCHANT_EARTH", "ENCHANT_DARK",
];

/// The number `strtol(text, NULL, 10)` reads: optional sign and the leading digits (`"2.5"` -> 2, `"x"` -> 0).
pub fn leading_integer(text: &str) -> i64 {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    sign * digits.parse::<i64>().unwrap_or(0)
}

/// Whether `name` is an apply type name (`FN_get_apply_type` != 0) or an apply number in range. Deliberate deviation
/// from the original: the apply types HyunaSF adds (`hyunasf_protocol::apply_types`, 214..244, Owsap's numbers; see
/// `docs/plans/apply-random.md`) are known too, by number and by name without the `APPLY_` prefix (`HIT_PCT`).
pub fn is_known_apply_type(name: &str) -> bool {
    match name.parse::<usize>() {
        Ok(number) => {
            (number > 0 && number < hyunasf_proto::tables::ITEM_APPLY_TYPE_NAMES.len())
                || u32::try_from(number).is_ok_and(|number| hyunasf_protocol::apply_types::extension_name(number).is_some())
        }
        Err(_) => {
            APPLY_TYPE_SCRIPT_NAMES.iter().any(|known| known.eq_ignore_ascii_case(name))
                || hyunasf_protocol::apply_types::APPLY_TYPE_EXTENSIONS
                    .iter()
                    .any(|(_, known)| known.strip_prefix("APPLY_").is_some_and(|short| short.eq_ignore_ascii_case(name)))
        }
    }
}

pub struct SpecialItemGroupCheck;

impl DataCheck for SpecialItemGroupCheck {
    fn name(&self) -> &'static str {
        "special-items"
    }

    fn description(&self) -> &'static str {
        "Sandık / özel eşya grupları: special_item_group.txt"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &[FILE]
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        let Some(text) = required_text(data, FILE, Severity::Error, &mut issues) else { return issues };
        let parsed = parse_group_text(text);
        check_group_syntax(FILE, text, &parsed, &mut issues);
        let references = &data.references;
        let mut first_lines: BTreeMap<u32, usize> = BTreeMap::new();
        for group in &parsed.groups {
            let error = |line: usize, message: String| issue(Severity::Error, FILE, line, message);
            let Some(vnum) = group.first_value_of("Vnum").and_then(|field| field.parse::<u32>().ok()) else {
                issues.push(error(group.line, format!("'{}' grubunda sayısal Vnum yok; orijinal sunucu açılmaz", group.name)));
                continue;
            };
            if let Some(first_line) = first_lines.get(&vnum) {
                issues.push(issue(Severity::Warning, FILE, group.line, format!("Vnum {vnum} {first_line}. satırdaki grupta da var; bu grup yok sayılır")));
                continue;
            }
            first_lines.insert(vnum, group.line);
            let group_type = group.first_value_of("Type").map(str::to_ascii_lowercase);
            if let Some(unknown) = group_type.as_deref().filter(|kind| !GROUP_TYPES.contains(kind)) {
                issues.push(issue(Severity::Warning, FILE, group.line, format!("bilinmeyen Type '{unknown}'; normal grup sayılır")));
            }
            let mut usable_rows = 0;
            for row in group.numbered_lines() {
                let field = |position: usize| row.fields.get(position).map_or("", String::as_str);
                if group_type.as_deref() == Some("attr") {
                    if !is_known_apply_type(field(0)) {
                        issues.push(error(row.line, format!("bilinmeyen efsun türü '{}'; orijinal sunucu açılmaz", field(0))));
                    } else {
                        usable_rows += 1;
                    }
                    continue;
                }
                if row.fields.len() < 3 {
                    issues.push(error(row.line, "satır '<n> <eşya> <adet> <olasılık>' değil; orijinal sunucu çöker".into()));
                    continue;
                }
                let target = field(0);
                let is_keyword = ROW_KEYWORDS.iter().any(|keyword| keyword.eq_ignore_ascii_case(target)) || !target.is_ascii();
                if !is_keyword && references.has_items() && references.resolve_item(target).is_none() {
                    issues.push(error(row.line, format!("'{target}' ne item_proto'da bir eşya ne de bilinen bir sözcük; orijinal sunucu açılmaz")));
                    continue;
                }
                let probability = leading_integer(field(2));
                if probability == 0 {
                    issues.push(issue(Severity::Warning, FILE, row.line, format!("olasılık '{}' 0 ya da okunamadı; satır atlanır", field(2))));
                    continue;
                }
                if field(2).parse::<i64>().is_err() {
                    issues.push(issue(Severity::Warning, FILE, row.line, format!("olasılık '{}' tam sayı değil; orijinal {probability} okur (ondalık kısmı atılır)", field(2))));
                }
                usable_rows += 1;
            }
            if usable_rows == 0 {
                issues.push(issue(Severity::Warning, FILE, group.line, format!("grup {vnum} boş; açıldığında bir şey vermez")));
            }
            if group.numbered_lines().count() >= 1024 {
                issues.push(issue(Severity::Warning, FILE, group.line, "1023'ten fazla satır; fazlası okunmaz"));
            }
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_check::test_support::{data_set, summarize};

    #[test]
    fn special_item_group_rules() {
        let text = "Group a\n{\n\tVnum\t50300\n\tType\tpct\n\t1\t19\t1\t30\n\t2\tmob\t101\t5\n\t3\t99999\t1\t5\n\t4\tpotion\t1\t0\n\t5\t19\t1\n\t6\t19\t1\t2.5\n}\n\
                    Group b\n{\n\tVnum\t50300\n}\n\
                    Group c\n{\n\tVnum\t7\n\tType\tattr\n\t1\tMAX_HP\t500\n\t2\tNOT_AN_APPLY\t5\n\t3\t66\t30\n}\n\
                    Group d\n{\n\tType\tweird\n}\n";
        let data = data_set(&[(FILE, text)]);
        let found = summarize(&SpecialItemGroupCheck.check(&data));
        let lines: Vec<(Severity, &str)> = found.iter().map(|(severity, location, _)| (*severity, location.as_str())).collect();
        assert_eq!(
            lines,
            vec![
                (Severity::Error, "special_item_group.txt:7"),
                (Severity::Warning, "special_item_group.txt:8"),
                (Severity::Error, "special_item_group.txt:9"),
                (Severity::Warning, "special_item_group.txt:10"),
                (Severity::Warning, "special_item_group.txt:12"),
                (Severity::Error, "special_item_group.txt:21"),
                (Severity::Error, "special_item_group.txt:24"),
            ],
            "{found:#?}"
        );
        assert!(found[3].2.contains("orijinal 2 okur"));
        assert_eq!((leading_integer("2.5"), leading_integer("-7x"), leading_integer("x")), (2, -7, 0));
        assert!(is_known_apply_type("critical_pct"));
        assert!(!is_known_apply_type("0"));
    }

    #[test]
    fn the_apply_types_hyunasf_adds_are_known_by_number_and_by_name() {
        assert!(is_known_apply_type("214"));
        assert!(is_known_apply_type("244"));
        assert!(is_known_apply_type("hit_pct"));
        assert!(is_known_apply_type("SUNGMA_STR"));
        // The unnamed numbers between the original list and the additions stay unknown.
        assert!(!is_known_apply_type("119"));
        assert!(!is_known_apply_type("215"));
        assert!(!is_known_apply_type("245"));
    }
}
