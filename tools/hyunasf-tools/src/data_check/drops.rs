//! Checks of the monster drop files.
//!
//! `mob_drop_item.txt` and `etc_drop_item.txt` follow the Rust server's reader
//! (`hyunasf_game_service::drop_tables::DropTables::parse`), which skips silently what it cannot use; here every skip
//! gets a line number:
//! * a group needs `Mob <vnum>` and `Type drop|limit|kill`; otherwise the whole group is ignored;
//! * a row is `<n> <item vnum or name> <count> <chance>`; an unknown item, a count below 1 or an unreadable chance
//!   drops the row (in a `kill` group the chance is a whole number share);
//! * only the first `limit` and the first `kill` group of a monster count; a `kill` group needs `kill_drop` > 0;
//! * `etc_drop_item.txt` lines are `<item vnum or name> TAB <percent>`; the item is dropped by monsters whose
//!   `DROP_ITEM` column names it.
//!
//! `drop_item_group.txt` and `common_drop_item.txt` are not read by the Rust server; see [`check_other_drop_files`].

use std::collections::{BTreeMap, BTreeSet};

use super::{DataCheck, DataSet, issue, required_text};
use crate::formats::group_text::{GroupNode, parse_group_text};
use crate::issues::{Issue, Severity};

const MOB_DROP_FILE: &str = "mob_drop_item.txt";
const ETC_DROP_FILE: &str = "etc_drop_item.txt";
const DROP_ITEM_GROUP_FILE: &str = "drop_item_group.txt";
const COMMON_DROP_FILE: &str = "common_drop_item.txt";

pub struct DropCheck;

impl DataCheck for DropCheck {
    fn name(&self) -> &'static str {
        "drops"
    }

    fn description(&self) -> &'static str {
        "Canavar düşürmeleri: mob_drop_item.txt, etc_drop_item.txt, drop_item_group.txt, common_drop_item.txt"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &[MOB_DROP_FILE, ETC_DROP_FILE, DROP_ITEM_GROUP_FILE, COMMON_DROP_FILE]
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        if let Some(text) = required_text(data, MOB_DROP_FILE, Severity::Warning, &mut issues) {
            check_mob_drops(text, data, &mut issues);
        }
        if let Some(text) = required_text(data, ETC_DROP_FILE, Severity::Warning, &mut issues) {
            check_etc_drops(text, data, &mut issues);
        }
        check_other_drop_files(data, &mut issues);
        issues
    }
}

fn check_mob_drops(text: &str, data: &DataSet, issues: &mut Vec<Issue>) {
    let parsed = parse_group_text(text);
    for problem in &parsed.problems {
        issues.push(issue(Severity::Error, MOB_DROP_FILE, problem.line, problem.message.clone()));
    }
    let references = &data.references;
    // Line of the group that counts, per (mob, kind), for the "only the first group counts" rule.
    let mut first_group: BTreeMap<(u32, &'static str), usize> = BTreeMap::new();
    for group in &parsed.groups {
        let error = |message: String| issue(Severity::Error, MOB_DROP_FILE, group.line, message);
        let kind = group.first_value_of("Type").map(str::to_ascii_lowercase);
        let mob_vnum = group.first_value_of("Mob").and_then(|field| field.parse::<u32>().ok());
        let (Some(kind), Some(mob_vnum)) = (kind, mob_vnum) else {
            issues.push(error(format!("'{}' grubunda Mob <vnum> ya da Type satırı eksik; grup yok sayılır", group.name)));
            continue;
        };
        let kind: &'static str = match kind.as_str() {
            "drop" => "drop",
            "limit" => "limit",
            "kill" => "kill",
            other => {
                issues.push(error(format!("bilinmeyen Type '{other}' (drop / limit / kill); grup yok sayılır")));
                continue;
            }
        };
        if references.has_mobs() && !references.mobs.contains(mob_vnum) {
            issues.push(error(format!("canavar {mob_vnum} mob_proto'da yok; bu düşürmeler hiç kullanılmaz")));
        }
        if kind != "drop" {
            if let Some(first_line) = first_group.get(&(mob_vnum, kind)) {
                issues.push(error(format!("canavar {mob_vnum} için ikinci '{kind}' grubu ({first_line}. satırdaki sayılır); bu grup yok sayılır")));
                continue;
            }
            first_group.insert((mob_vnum, kind), group.line);
        }
        if kind == "kill" && group.first_value_of("kill_drop").and_then(|field| field.parse::<u32>().ok()).unwrap_or(0) == 0 {
            issues.push(error("kill grubunda kill_drop yok ya da 0; grup yok sayılır".to_string()));
            continue;
        }
        if kind == "limit" && group.first_value_of("level_limit").and_then(|field| field.parse::<u32>().ok()).is_none() {
            issues.push(issue(Severity::Warning, MOB_DROP_FILE, group.line, "limit grubunda level_limit yok; 0 sayılır (her seviyeye düşer)"));
        }
        check_drop_rows(group, kind, data, issues);
    }
}

fn check_drop_rows(group: &GroupNode, kind: &str, data: &DataSet, issues: &mut Vec<Issue>) {
    let mut row_count = 0;
    for row in group.numbered_lines() {
        let error = |message: String| issue(Severity::Error, MOB_DROP_FILE, row.line, message);
        let Some(item) = row.fields.first() else {
            issues.push(error("eşya alanı yok; satır atlanır".into()));
            continue;
        };
        if data.references.has_items() && data.references.resolve_item(item).is_none() {
            issues.push(error(format!("eşya '{item}' item_proto'da yok (ne vnum ne iç ad); satır atlanır")));
            continue;
        }
        if !row.fields.get(1).and_then(|field| field.parse::<u32>().ok()).is_some_and(|count| count >= 1) {
            issues.push(error(format!("adet '{}' geçersiz (en az 1 olmalı); satır atlanır", row.fields.get(1).map_or("", String::as_str))));
            continue;
        }
        let chance = row.fields.get(2).map_or("", String::as_str);
        let readable = if kind == "kill" { chance.parse::<u32>().is_ok() } else { chance.parse::<f32>().is_ok_and(f32::is_finite) };
        if !readable {
            let expected = if kind == "kill" { "tam sayı pay" } else { "yüzde" };
            issues.push(error(format!("şans '{chance}' okunamadı ({expected} bekleniyor); satır atlanır")));
            continue;
        }
        row_count += 1;
    }
    if row_count == 0 {
        issues.push(issue(Severity::Warning, MOB_DROP_FILE, group.line, format!("'{}' grubunda kullanılabilir satır yok", group.name)));
    }
}

fn check_etc_drops(text: &str, data: &DataSet, issues: &mut Vec<Issue>) {
    let references = &data.references;
    let mob_drop_items: BTreeSet<u32> = references.mobs.iter().map(|mob| mob.drop_item_vnum).filter(|vnum| *vnum != 0).collect();
    let mut first_line_of_item: BTreeMap<u32, usize> = BTreeMap::new();
    for (position, line) in text.lines().enumerate() {
        let line_number = position + 1;
        let trimmed = line.trim_end();
        if trimmed.trim().is_empty() {
            continue;
        }
        let warning = |message: String| issue(Severity::Warning, ETC_DROP_FILE, line_number, message);
        let Some((item, percent)) = trimmed.rsplit_once('\t') else {
            issues.push(warning("sekmeyle ayrılmış '<eşya> <yüzde>' değil; satır atlanır".into()));
            continue;
        };
        let Ok(percent_value) = percent.trim().parse::<f32>() else {
            issues.push(warning(format!("yüzde '{}' okunamadı; satır atlanır", percent.trim())));
            continue;
        };
        if item.is_empty() || percent_value == 0.0 {
            issues.push(issue(Severity::Info, ETC_DROP_FILE, line_number, "eşya adı boş ya da yüzde 0; satır atlanır"));
            continue;
        }
        if !references.has_items() {
            continue;
        }
        let Some(vnum) = references.resolve_item(item) else {
            issues.push(issue(Severity::Error, ETC_DROP_FILE, line_number, format!("eşya '{item}' item_proto'da yok; satır atlanır")));
            continue;
        };
        if let Some(first_line) = first_line_of_item.insert(vnum, line_number) {
            issues.push(warning(format!("eşya {vnum} {first_line}. satırda da var; sonraki geçerli")));
        }
        if references.has_mobs() && !mob_drop_items.contains(&vnum) {
            issues.push(issue(Severity::Info, ETC_DROP_FILE, line_number, format!("eşya {vnum} hiçbir canavarın DROP_ITEM sütununda yok; satır kullanılmaz")));
        }
    }
}

/// `drop_item_group.txt` and `common_drop_item.txt`: read by the original server only. An empty or missing file is
/// fine (the original then has no such drops); non-empty content is reported, since the Rust server ignores it.
fn check_other_drop_files(data: &DataSet, issues: &mut Vec<Issue>) {
    for file in [DROP_ITEM_GROUP_FILE, COMMON_DROP_FILE] {
        if data.locale_text(file).is_some_and(|text| text.lines().any(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))) {
            issues.push(issue(Severity::Info, file, 0, "dosya dolu ama Rust sunucusu henüz okumuyor"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_check::test_support::{data_set, summarize};

    #[test]
    fn mob_drop_rules() {
        let text = "Group a\n{\n\tMob\t101\n\tType\tdrop\n\t1\t19\t1\t3\n\t2\tunknown\t1\t3\n\t3\tpotion\t0\t3\n\t4\t19\t1\tx\n}\n\
                    Group b\n{\n\tMob\t101\n\tType\tlimit\n\t1\t19\t1\t3\n}\n\
                    Group c\n{\n\tMob\t101\n\tType\tlimit\n\tlevel_limit\t5\n\t1\t19\t1\t3\n}\n\
                    Group d\n{\n\tMob\t555\n\tType\tkill\n\t1\t19\t1\t3\n}\n\
                    Group e\n{\n\tMob\t101\n\tType\tweird\n}\n\
                    Group f\n{\n\tType\tdrop\n}\n";
        let data = data_set(&[(MOB_DROP_FILE, text), (ETC_DROP_FILE, "")]);
        let found = summarize(&DropCheck.check(&data));
        let lines: Vec<(Severity, &str)> = found.iter().map(|(severity, location, _)| (*severity, location.as_str())).collect();
        assert_eq!(
            lines,
            vec![
                (Severity::Error, "mob_drop_item.txt:6"),
                (Severity::Error, "mob_drop_item.txt:7"),
                (Severity::Error, "mob_drop_item.txt:8"),
                (Severity::Warning, "mob_drop_item.txt:10"),
                (Severity::Error, "mob_drop_item.txt:16"),
                (Severity::Error, "mob_drop_item.txt:23"),
                (Severity::Error, "mob_drop_item.txt:23"),
                (Severity::Error, "mob_drop_item.txt:29"),
                (Severity::Error, "mob_drop_item.txt:34"),
            ],
            "{found:#?}"
        );
        assert!(found[4].2.contains("ikinci 'limit'"));
        assert!(found[6].2.contains("kill_drop"));
    }

    #[test]
    fn etc_drop_rules() {
        let data = data_set(&[(MOB_DROP_FILE, ""), (ETC_DROP_FILE, "potion\t2.0\nno tab here\nsword\tx\nmissing\t1.0\npotion\t1.0\nore\t0\n")]);
        let found = summarize(&DropCheck.check(&data));
        let lines: Vec<(Severity, &str)> = found.iter().map(|(severity, location, _)| (*severity, location.as_str())).collect();
        assert_eq!(
            lines,
            vec![
                (Severity::Info, "etc_drop_item.txt:1"),
                (Severity::Warning, "etc_drop_item.txt:2"),
                (Severity::Warning, "etc_drop_item.txt:3"),
                (Severity::Error, "etc_drop_item.txt:4"),
                (Severity::Warning, "etc_drop_item.txt:5"),
                (Severity::Info, "etc_drop_item.txt:5"),
                (Severity::Info, "etc_drop_item.txt:6"),
            ],
            "{found:#?}"
        );
    }
}
