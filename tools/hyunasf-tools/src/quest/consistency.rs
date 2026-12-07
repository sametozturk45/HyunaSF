//! Checks that the compiled quest tree loads the way its author meant (`quest-inspect check`).
//!
//! The rules follow the original loader:
//! * named NPC folders are only opened for names in `questnpc.txt` and for `notarget` (`CQuestManager::Initialize`);
//!   numeric folders are opened per vnum when an NPC / item with that vnum appears (`RegisterNPCVnum`);
//! * only known event folders are opened (`NPC::Set`, see [`super::events`]);
//! * every script's quest needs a state table, otherwise `GetQuestIndexByName` fails and the server asserts
//!   (`NPC::LoadStateScript`);
//! * a script's state must be in the quest's state table;
//! * a labelled entry needs its `.script` part (`.when` / `.arg` alone do nothing).

use std::collections::{BTreeMap, BTreeSet};

use super::events::is_known_event;
use super::object_tree::{LabelledPartKind, QuestTree, ScriptPart};
use crate::formats::quest_npc_list::QuestNpcList;
use crate::issues::{Issue, Severity, sort_issues};

/// Folder for events without a target, always loaded.
const NO_TARGET_FOLDER: &str = "notarget";

/// Whether the server opens the NPC folder `folder_name`, given the names loaded from `questnpc.txt`.
pub fn is_npc_folder_loaded(folder_name: &str, questnpc_names: &BTreeSet<&str>) -> bool {
    let is_numeric = !folder_name.is_empty() && folder_name.bytes().all(|byte| byte.is_ascii_digit());
    is_numeric || folder_name == NO_TARGET_FOLDER || questnpc_names.contains(folder_name)
}

/// Runs every check; issues are sorted by severity, then location.
pub fn check_consistency(tree: &QuestTree, npc_list: &QuestNpcList) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut report = |severity, location: String, message: String| issues.push(Issue::new(severity, location, message));

    for problem in &tree.problems {
        report(Severity::Error, format!("object/{}", problem.relative_path), problem.message.clone());
    }
    for problem in &npc_list.problems {
        report(Severity::Error, format!("questnpc.txt:{}", problem.line), problem.message.clone());
    }

    // questnpc.txt duplicates: the later record wins in the server's maps.
    let mut vnum_by_name: BTreeMap<&str, (u32, usize)> = BTreeMap::new();
    let mut name_by_vnum: BTreeMap<u32, (&str, usize)> = BTreeMap::new();
    for entry in &npc_list.entries {
        if let Some((other_vnum, other_line)) = vnum_by_name.insert(&entry.name, (entry.vnum, entry.line)) {
            report(
                Severity::Warning,
                format!("questnpc.txt:{}", entry.line),
                format!("'{}' adı {other_line}. satırda da var (vnum {other_vnum}); isimden vnum bulmada bu kayıt geçerli olur", entry.name),
            );
        }
        if let Some((other_name, other_line)) = name_by_vnum.insert(entry.vnum, (&entry.name, entry.line)) {
            report(
                Severity::Warning,
                format!("questnpc.txt:{}", entry.line),
                format!("vnum {} {other_line}. satırda '{other_name}' olarak da var; iki klasör de yüklenir, aynı NPC'ye bağlanır", entry.vnum),
            );
        }
    }

    let loaded_names: BTreeSet<&str> = npc_list.entries.iter().map(|entry| entry.name.as_str()).collect();
    let npc_folders = tree.npc_names();
    for npc in &npc_folders {
        if !is_npc_folder_loaded(npc, &loaded_names) {
            report(
                Severity::Error,
                format!("object/{npc}"),
                format!("'{npc}' questnpc.txt'de yok ve sayı değil: sunucu bu klasörü hiç yüklemez"),
            );
        }
    }
    for entry in &npc_list.entries {
        if !npc_folders.contains(entry.name.as_str()) {
            report(
                Severity::Info,
                format!("questnpc.txt:{}", entry.line),
                format!("'{}' ({}) için object/ altında script yok", entry.name, entry.vnum),
            );
        }
    }

    let mut reported_event_folders = BTreeSet::new();
    let mut reported_missing_tables = BTreeSet::new();
    for script in &tree.scripts {
        let event_folder = format!("object/{}/{}", script.npc, script.event);
        if !is_known_event(&script.event) && reported_event_folders.insert(event_folder.clone()) {
            report(
                Severity::Error,
                event_folder,
                format!("'{}' sunucunun bildiği bir olay değil: bu klasördeki scriptler hiç yüklenmez", script.event),
            );
        }
        match tree.state_tables.get(&script.quest) {
            None => {
                if reported_missing_tables.insert(script.quest.clone()) {
                    report(
                        Severity::Error,
                        format!("object/{}", script.relative_path),
                        format!("'{}' quest'inin state tablosu yok (object/state/{}); sunucu yüklerken çöker", script.quest, script.quest),
                    );
                }
            }
            Some(table) if !table.states.contains_key(&script.state) => report(
                Severity::Error,
                format!("object/{}", script.relative_path),
                format!("'{}' state'i '{}' quest'inin state tablosunda yok", script.state, script.quest),
            ),
            Some(_) => {}
        }
    }

    // Labelled entries: (npc, event, quest, state, index) -> parts present.
    let mut labelled_parts: BTreeMap<(&str, &str, &str, &str, u32), BTreeSet<LabelledPartKind>> = BTreeMap::new();
    for script in &tree.scripts {
        if let ScriptPart::Labelled { index, kind } = script.part {
            labelled_parts
                .entry((&script.npc, &script.event, &script.quest, &script.state, index))
                .or_default()
                .insert(kind);
        }
    }
    for ((npc, event, quest, state, index), parts) in &labelled_parts {
        if !parts.contains(&LabelledPartKind::Script) {
            report(
                Severity::Warning,
                format!("object/{npc}/{event}/{quest}.{state}.{index}"),
                "etiketli girişin .script dosyası yok; .when / .arg tek başına bir şey çalıştırmaz".into(),
            );
        }
    }

    let quests_with_scripts: BTreeSet<&str> = tree.scripts.iter().map(|script| script.quest.as_str()).collect();
    for quest in tree.state_tables.keys() {
        if !quests_with_scripts.contains(quest.as_str()) {
            report(Severity::Info, format!("object/state/{quest}"), "state tablosu var ama hiçbir NPC/olay altında scripti yok".into());
        }
    }

    sort_issues(&mut issues);
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quest::object_tree::SourceFile;

    fn tree(files: &[(&str, &str)]) -> QuestTree {
        let files: Vec<SourceFile> = files
            .iter()
            .map(|(path, content)| SourceFile { relative_path: (*path).into(), content: content.as_bytes().to_vec() })
            .collect();
        QuestTree::build(&files)
    }

    fn messages(issues: &[Issue], severity: Severity) -> Vec<String> {
        issues.iter().filter(|issue| issue.severity == severity).map(|issue| issue.location.clone()).collect()
    }

    #[test]
    fn healthy_tree_has_no_errors() {
        let tree = tree(&[
            ("state/q", r#"q={["start"]=0,["run"]=5}"#),
            ("guard/chat/q.start.0.when", "return true"),
            ("guard/chat/q.start.0.script", "say ( 1 )"),
            ("20011/click/q.run", ""),
            ("notarget/login/q.start", ""),
        ]);
        let issues = check_consistency(&tree, &QuestNpcList::parse("100 guard\n"));
        assert!(messages(&issues, Severity::Error).is_empty(), "{issues:?}");
        assert!(messages(&issues, Severity::Warning).is_empty(), "{issues:?}");
    }

    #[test]
    fn finds_unreachable_folders_and_bad_states() {
        let tree = tree(&[
            ("state/q", r#"q={["start"]=0}"#),
            ("pc/dead/q.start", ""),
            ("100/click/q.missing_state", ""),
            ("100/click/orphan.start", ""),
            ("100/chat/q.start.0.when", ""),
        ]);
        let issues = check_consistency(&tree, &QuestNpcList::parse("1 a\n2 a\n"));
        assert_eq!(
            messages(&issues, Severity::Error),
            ["object/100/click/orphan.start", "object/100/click/q.missing_state", "object/pc", "object/pc/dead"]
        );
        assert_eq!(messages(&issues, Severity::Warning), ["object/100/chat/q.start.0", "questnpc.txt:2"]);
    }
}
