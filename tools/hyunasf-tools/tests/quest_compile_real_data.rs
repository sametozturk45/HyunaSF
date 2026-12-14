//! `quest-compile` against the quest folder (`data/server/locale/quest`): compiling every source of `quest_list` must
//! give the committed `object/` tree byte for byte, and every generated file must parse with the server's Lua parser.
//! Tests return early when the data is not present.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

use hyunasf_tools::context::DataPaths;
use hyunasf_tools::quest::compiler::lua_check::LuaSyntaxChecker;
use hyunasf_tools::quest::compiler::parser::SyntaxChecker;
use hyunasf_tools::quest::compiler::tree_diff::compare_trees;
use hyunasf_tools::quest::compiler::{CompileOutcome, compile_sources};
use hyunasf_tools::quest::loader::{read_object_tree, read_quest_function_list, read_quest_list, read_quest_sources};

fn quest_directory() -> Option<PathBuf> {
    let directory = DataPaths::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")).quest_directory();
    (directory.join("object").is_dir() && directory.join("quest_list").is_file()).then_some(directory)
}

fn compile_everything(directory: &std::path::Path) -> CompileOutcome {
    let list_paths: Vec<String> = read_quest_list(directory).unwrap().into_iter().map(|entry| entry.path).collect();
    let sources = read_quest_sources(directory, &list_paths).unwrap();
    let known_functions = read_quest_function_list(directory).unwrap_or_else(|_| BTreeSet::new());
    compile_sources(&sources, &LuaSyntaxChecker::new(), &known_functions)
}

#[test]
fn compiling_the_quest_list_reproduces_the_committed_tree() {
    let Some(directory) = quest_directory() else { return };
    let outcome = compile_everything(&directory);
    assert_eq!(outcome.error_count(), 0, "{:#?}", outcome.problems);
    let committed = read_object_tree(&directory).unwrap().into_iter().map(|file| (file.relative_path, file.content)).collect();
    let difference = compare_trees(&outcome.tree.files, &committed);
    assert!(difference.is_identical(), "{difference:#?}");
}

#[test]
fn every_generated_file_parses() {
    let Some(directory) = quest_directory() else { return };
    let outcome = compile_everything(&directory);
    let checker = LuaSyntaxChecker::new();
    for (path, content) in &outcome.tree.files {
        // `.arg` files hold a chat text or an NPC name, not Lua.
        if path.ends_with(".arg") {
            continue;
        }
        checker.check(content, path).unwrap_or_else(|error| panic!("{path}: {error}"));
    }
}

#[test]
fn command_line_check_compare_succeeds() {
    let Some(directory) = quest_directory() else { return };
    let output = Command::new(env!("CARGO_BIN_EXE_hyunasf-tools"))
        .args(["--format", "json", "quest-compile", "check", "--compare", "--quest-dir"])
        .arg(&directory)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["error_count"], 0);
    assert_eq!(report["comparison"]["difference"]["only_left"].as_array().unwrap().len(), 0);
}
