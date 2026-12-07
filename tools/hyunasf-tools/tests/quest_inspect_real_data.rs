//! `quest-inspect` against the original quest folder (`extern/legacy/.../quest`). Every test returns early when the
//! data is not present, so the suite stays green on machines without the legacy files.

use std::path::PathBuf;
use std::process::Command;

use hyunasf_tools::context::DataPaths;
use hyunasf_tools::issues::Severity;
use hyunasf_tools::quest::consistency::check_consistency;
use hyunasf_tools::quest::loader::{
    analyse_scripts, read_library_scripts, read_object_tree, read_quest_function_list, read_quest_npc_list, server_functions,
};
use hyunasf_tools::quest::lua_runtime::StandardLibrary;
use hyunasf_tools::quest::natives::{NativeCategory, build_native_usage};
use hyunasf_tools::quest::object_tree::QuestTree;

fn repository() -> DataPaths {
    DataPaths::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn quest_directory() -> Option<PathBuf> {
    let directory = repository().quest_directory();
    directory.join("object").is_dir().then_some(directory)
}

#[test]
fn compiled_tree_is_fully_understood() {
    let Some(directory) = quest_directory() else { return };
    let tree = QuestTree::build(&read_object_tree(&directory).unwrap());
    assert!(tree.problems.is_empty(), "{:?}", tree.problems);
    assert!(tree.quest_names().len() >= 60, "only {} quests", tree.quest_names().len());
    assert!(tree.scripts.len() >= 2500, "only {} scripts", tree.scripts.len());
    // Every quest has a state table with `start = 0`, and every script's state is in it.
    for script in &tree.scripts {
        let table = tree.state_tables.get(&script.quest).unwrap_or_else(|| panic!("no state table for {}", script.relative_path));
        assert!(table.states.contains_key(&script.state), "{}: unknown state", script.relative_path);
        assert_eq!(table.states["start"], 0);
    }
}

#[test]
fn consistency_errors_are_only_the_known_unloaded_folders() {
    let Some(directory) = quest_directory() else { return };
    let tree = QuestTree::build(&read_object_tree(&directory).unwrap());
    let issues = check_consistency(&tree, &read_quest_npc_list(&directory).unwrap());
    let errors: Vec<&str> = issues.iter().filter(|issue| issue.severity == Severity::Error).map(|issue| issue.location.as_str()).collect();
    // `pc.dead` is not an event the server knows and `pc` is not an NPC folder it opens.
    assert!(errors.contains(&"object/pc"), "{errors:?}");
    assert!(errors.contains(&"object/pc/dead"), "{errors:?}");
}

#[test]
fn natives_report_classifies_every_call() {
    let Some(directory) = quest_directory() else { return };
    let object_files = read_object_tree(&directory).unwrap();
    let library_files = read_library_scripts(&directory).unwrap();
    let (scripts, failures) = analyse_scripts(&object_files, &library_files);
    assert!(failures.is_empty(), "{failures:?}");

    let listed = read_quest_function_list(&directory).unwrap();
    assert!(listed.len() > 900);
    let server = server_functions();
    let standard_library = StandardLibrary::new();
    let usage = build_native_usage(&scripts, &listed, &server, &|name| standard_library.provides(name));

    let row = |name: &str| usage.rows.iter().find(|row| row.name == name).unwrap_or_else(|| panic!("no row for {name}"));
    assert_eq!(row("say").category, NativeCategory::Native);
    assert!(row("say").calls > 1000);
    assert_eq!(row("string.format").category, NativeCategory::Standard);
    assert_eq!(row("say_title").category, NativeCategory::Library);
    // `setstate = q.setstate` in questlib.lua: calls count for the native.
    assert!(usage.rows.iter().all(|row| row.name != "setstate"));
    assert!(row("q.setstate").calls > 1000);
    assert_eq!(row("say").written, Some(true), "the server registers say");
    let unknown_calls: usize = usage.rows.iter().filter(|row| row.category == NativeCategory::Unknown).map(|row| row.calls).sum();
    assert!(unknown_calls < 20, "too many unclassified calls: {unknown_calls}");
}

#[test]
fn command_line_prints_json() {
    if quest_directory().is_none() {
        return;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_hyunasf-tools"))
        .args(["quest-inspect", "summary", "--format", "json", "--repository"])
        .arg(repository().repository_root())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let summary: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(summary["quests"].as_u64().unwrap() >= 60);
    assert!(summary["scripts_per_event"]["chat"].as_u64().unwrap() > 0);
}

#[test]
fn check_exits_with_problem_code_when_errors_exist() {
    if quest_directory().is_none() {
        return;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_hyunasf-tools"))
        .args(["quest-inspect", "check", "--repository"])
        .arg(repository().repository_root())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", String::from_utf8_lossy(&output.stdout));
}
