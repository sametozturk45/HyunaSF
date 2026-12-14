//! Checks of the mob group files `group.txt` and `group_group.txt`, plus the shared syntax rules of every
//! `Group <name> { ... }` file.
//!
//! The Rust server reads the groups with `hyunasf_game_service::spawn_rules::MobGroups` (groups need a numeric `Vnum`
//! and a `Leader <name> <vnum>` line). Like the original (`CMobManager::LoadGroup` / `LoadGroupGroup`,
//! `game/src/mob_manager.cpp`) it keeps the *first* group of a repeated vnum; a duplicate is therefore reported as a
//! warning (the later definition is never used). In `group_group.txt` the probability
//! column is read by neither server: every listed group is equally likely.
//!
//! Shared syntax rules (`CTextFileLoader`, `game/src/text_file_loader.cpp`), checked by [`check_group_syntax`]:
//! a `Group` line with other than two words stops the original server (`exit(1)`); a key without a value breaks the
//! rest of the group; when a key appears twice only the first one counts.

use std::collections::{BTreeMap, BTreeSet};

use super::{DataCheck, DataSet, issue, required_text};
use crate::formats::group_text::{GroupNode, GroupText, parse_group_text, split_fields};
use crate::issues::{Issue, Severity};

const GROUP_FILE: &str = "group.txt";
const GROUP_GROUP_FILE: &str = "group_group.txt";

/// Syntax findings shared by every `Group` file: structure problems of the reader, `Group` lines with a space in
/// the name, keys without a value and keys given twice in one group.
pub fn check_group_syntax(file: &str, text: &str, parsed: &GroupText, issues: &mut Vec<Issue>) {
    for problem in &parsed.problems {
        issues.push(issue(Severity::Error, file, problem.line, problem.message.clone()));
    }
    for (position, line) in text.lines().enumerate() {
        let fields: Vec<String> = split_fields(line).into_iter().take_while(|field| !field.starts_with('#') || field == "#--#").collect();
        if fields.first().is_some_and(|key| key.eq_ignore_ascii_case("group")) && fields.len() != 2 {
            issues.push(issue(Severity::Error, file, position + 1, "Group satırı tam iki sözcük olmalı (adda boşluk olamaz); orijinal sunucu açılmaz"));
        }
    }
    let mut stack: Vec<&GroupNode> = parsed.groups.iter().collect();
    while let Some(group) = stack.pop() {
        stack.extend(group.children.iter());
        let mut first_line_of_key: BTreeMap<String, usize> = BTreeMap::new();
        for line in &group.lines {
            if line.key == "#--#" {
                continue;
            }
            if line.fields.is_empty() {
                issues.push(issue(Severity::Error, file, line.line, format!("'{}' anahtarının değeri yok; orijinal okuyucu grubun kalanını bozar", line.key)));
                continue;
            }
            if let Some(first_line) = first_line_of_key.insert(line.key.to_ascii_lowercase(), line.line) {
                issues.push(issue(Severity::Warning, file, line.line, format!("'{}' anahtarı {first_line}. satırda da var; yalnız ilki sayılır", line.key)));
                // Keep the first line as the reference for later duplicates.
                first_line_of_key.insert(line.key.to_ascii_lowercase(), first_line);
            }
        }
    }
}

pub struct GroupCheck;

impl DataCheck for GroupCheck {
    fn name(&self) -> &'static str {
        "groups"
    }

    fn description(&self) -> &'static str {
        "Canavar grupları: group.txt, group_group.txt"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &[GROUP_FILE, GROUP_GROUP_FILE]
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        if let Some(text) = required_text(data, GROUP_FILE, Severity::Error, &mut issues) {
            check_groups(text, data, &mut issues);
        }
        if let Some(text) = required_text(data, GROUP_GROUP_FILE, Severity::Error, &mut issues) {
            check_group_groups(text, data, &mut issues);
        }
        issues
    }
}

fn check_duplicate_vnum(file: &str, vnum: u32, line: usize, first_lines: &mut BTreeMap<u32, usize>, issues: &mut Vec<Issue>) {
    if let Some(first_line) = first_lines.get(&vnum) {
        issues.push(issue(
            Severity::Warning,
            file,
            line,
            format!("Vnum {vnum} {first_line}. satırdaki grupta da var; yalnız ilki kullanılır, bu tanım yok sayılır"),
        ));
    } else {
        first_lines.insert(vnum, line);
    }
}

fn check_groups(text: &str, data: &DataSet, issues: &mut Vec<Issue>) {
    let parsed = parse_group_text(text);
    check_group_syntax(GROUP_FILE, text, &parsed, issues);
    let mobs = &data.references.mobs;
    let check_mobs = data.references.has_mobs();
    let mut first_lines = BTreeMap::new();
    for group in &parsed.groups {
        let Some(vnum) = group.first_value_of("Vnum").and_then(|field| field.parse::<u32>().ok()) else {
            issues.push(issue(Severity::Error, GROUP_FILE, group.line, format!("'{}' grubunda sayısal Vnum yok; grup yüklenmez", group.name)));
            continue;
        };
        let Some(leader) = group.value_of("Leader").and_then(|fields| fields.get(1)).and_then(|field| field.parse::<u32>().ok()) else {
            issues.push(issue(Severity::Error, GROUP_FILE, group.line, format!("grup {vnum}: 'Leader <ad> <vnum>' satırı yok ya da eksik; grup yüklenmez")));
            continue;
        };
        check_duplicate_vnum(GROUP_FILE, vnum, group.line, &mut first_lines, issues);
        if check_mobs && !mobs.contains(leader) {
            let line = group.lines.iter().find(|line| line.key.eq_ignore_ascii_case("leader")).map_or(group.line, |line| line.line);
            issues.push(issue(Severity::Error, GROUP_FILE, line, format!("lider {leader} mob_proto'da yok; doğmaz")));
        }
        for row in group.numbered_lines() {
            match row.fields.get(1).map(|field| field.parse::<u32>()) {
                Some(Ok(member)) if check_mobs && !mobs.contains(member) => {
                    issues.push(issue(Severity::Error, GROUP_FILE, row.line, format!("üye {member} mob_proto'da yok; doğmaz")));
                }
                Some(Ok(_)) => {}
                _ => issues.push(issue(Severity::Error, GROUP_FILE, row.line, "satır '<n> <ad> <vnum>' değil; Rust sunucusu atlar, orijinal çöker")),
            }
        }
    }
}

fn check_group_groups(text: &str, data: &DataSet, issues: &mut Vec<Issue>) {
    let parsed = parse_group_text(text);
    check_group_syntax(GROUP_GROUP_FILE, text, &parsed, issues);
    let loaded_groups: &BTreeSet<u32> = &data.references.group_vnums;
    let mut first_lines = BTreeMap::new();
    for group in &parsed.groups {
        let Some(vnum) = group.first_value_of("Vnum").and_then(|field| field.parse::<u32>().ok()) else {
            issues.push(issue(Severity::Error, GROUP_GROUP_FILE, group.line, format!("'{}' grubunda sayısal Vnum yok; grup yüklenmez", group.name)));
            continue;
        };
        check_duplicate_vnum(GROUP_GROUP_FILE, vnum, group.line, &mut first_lines, issues);
        let mut choices = 0;
        for row in group.numbered_lines() {
            match row.fields.first().map(|field| field.parse::<u32>()) {
                Some(Ok(0)) | Some(Err(_)) | None => issues.push(issue(Severity::Warning, GROUP_GROUP_FILE, row.line, "grup vnum'u okunamadı ya da 0; satır atlanır")),
                Some(Ok(member)) => {
                    choices += 1;
                    if !loaded_groups.contains(&member) {
                        issues.push(issue(Severity::Error, GROUP_GROUP_FILE, row.line, format!("grup {member} group.txt'te yüklenen bir grup değil; seçilirse hiçbir şey doğmaz")));
                    }
                }
            }
        }
        if choices == 0 {
            issues.push(issue(Severity::Error, GROUP_GROUP_FILE, group.line, format!("grup {vnum} hiçbir grup listelemiyor; hiçbir şey doğmaz")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_check::test_support::{data_set, summarize};

    #[test]
    fn group_rules() {
        let groups = "Group a\n{\n\tLeader\tx\t101\n\tVnum\t1\n\t1\ty\t102\n\t2\ty\t999\n\t3\tbroken\n}\n\
                      Group b\n{\n\tVnum\t2\n}\n\
                      Group c\n{\n\tLeader\tx\t101\n\tVnum\t1\n\tVnum\t5\n}\n\
                      Group two words\n{\n\tLeader\tx\t101\n\tVnum\t3\n\tempty\n}\n";
        let group_groups = "Group r\n{\n\tVnum\t10\n\t1\t1\t50\n\t2\t2\t50\n\t3\tx\n}\nGroup s\n{\n\tVnum\t11\n}\n";
        let data = data_set(&[(GROUP_FILE, groups), (GROUP_GROUP_FILE, group_groups)]);
        let found = summarize(&GroupCheck.check(&data));
        let lines: Vec<(Severity, &str)> = found.iter().map(|(severity, location, _)| (*severity, location.as_str())).collect();
        assert_eq!(
            lines,
            vec![
                (Severity::Error, "group.txt:19"),
                (Severity::Error, "group.txt:23"),
                (Severity::Warning, "group.txt:17"),
                (Severity::Error, "group.txt:6"),
                (Severity::Error, "group.txt:7"),
                (Severity::Error, "group.txt:9"),
                (Severity::Warning, "group.txt:13"),
                (Severity::Error, "group_group.txt:5"),
                (Severity::Warning, "group_group.txt:6"),
                (Severity::Error, "group_group.txt:8"),
            ],
            "{found:#?}"
        );
    }
}
