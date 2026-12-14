//! `quest-compile`: a Rust port of the original quest compiler (`quest/pre_qc.py` + `quest/qc`, source
//! `extern/legacy/server/src/Server/game/src/quest/qc.cc`). It turns the `.quest` sources listed in `quest_list` into
//! the `object/` tree the server loads, byte for byte like the original.
//!
//! Steps (each a pure module, tested without files):
//! 1. [`preprocessor`]: `define` substitution (`pre_qc.py`);
//! 2. [`lexer`] + [`parser`]: the modified Lua 5.0 lexer and `qc`'s state machine -> [`parser::CompiledQuest`];
//! 3. [`output_tree`]: the files of each quest, merged into one [`output_tree::QuestTree`] in list order.
//!
//! [`tree_diff`] compares two trees (verification against the committed `object/`); [`lua_check`] is the syntax
//! checker the commands plug in. [`compile_sources`] runs the steps over a whole list and collects every problem
//! instead of stopping at the first one like the original.

pub mod lexer;
pub mod lua_check;
pub mod output_tree;
pub mod parser;
pub mod preprocessor;
pub mod tree_diff;

use std::collections::BTreeSet;

use serde::Serialize;

use self::output_tree::{QuestTree, quest_files};
use self::parser::{SyntaxChecker, compile_quest};
use self::preprocessor::preprocess;

/// One source file to compile: its `quest_list` entry and its bytes.
#[derive(Debug, Clone)]
pub struct QuestSource {
    pub list_path: String,
    pub content: Vec<u8>,
}

/// What compiling one source produced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompiledSourceSummary {
    pub list_path: String,
    pub quest_name: String,
    pub state_count: usize,
    pub file_count: usize,
    pub define_count: usize,
}

/// A problem found while compiling. Errors stop that source; warnings do not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompileProblem {
    pub list_path: String,
    /// 1-based line, when known.
    pub line: Option<usize>,
    pub is_error: bool,
    pub message: String,
}

/// The result of compiling a whole list.
#[derive(Debug, Clone, Default)]
pub struct CompileOutcome {
    pub tree: QuestTree,
    pub compiled: Vec<CompiledSourceSummary>,
    pub problems: Vec<CompileProblem>,
}

impl CompileOutcome {
    pub fn error_count(&self) -> usize {
        self.problems.iter().filter(|problem| problem.is_error).count()
    }
}

/// Compiles `sources` in order. `known_functions` is the server's `quest_functions` list, used for the
/// "undeclared function" warnings (pass an empty set to skip them).
pub fn compile_sources(sources: &[QuestSource], syntax_checker: &dyn SyntaxChecker, known_functions: &BTreeSet<String>) -> CompileOutcome {
    let mut outcome = CompileOutcome::default();
    for source in sources {
        let problem = |line: Option<usize>, is_error: bool, message: String| CompileProblem { list_path: source.list_path.clone(), line, is_error, message };
        let preprocessed = match preprocess(&source.content) {
            Ok(preprocessed) => preprocessed,
            Err(error) => {
                outcome.problems.push(problem(Some(error.line), true, error.message));
                continue;
            }
        };
        for line in &preprocessed.ignored_definition_lines {
            outcome.problems.push(problem(Some(*line), false, "geçersiz define satırı yok sayıldı (en fazla 'define ad değer')".into()));
        }
        // Errors after the definitions count lines of the pre-processed text; add the removed lines back.
        let removed_lines = if preprocessed.definitions.is_empty() {
            0
        } else {
            source.content.iter().filter(|byte| **byte == b'\n').count() - preprocessed.source.iter().filter(|byte| **byte == b'\n').count()
        };
        let quest = match compile_quest(&preprocessed.source, syntax_checker) {
            Ok(quest) => quest,
            Err(error) => {
                outcome.problems.push(problem(Some(error.line as usize + removed_lines), true, error.message));
                continue;
            }
        };
        let undeclared = quest.undeclared_functions(known_functions);
        if !known_functions.is_empty() && !undeclared.is_empty() {
            outcome.problems.push(problem(None, false, format!("tanımsız fonksiyon çağrısı: {}", undeclared.join(", "))));
        }
        let files = quest_files(&quest);
        for state in &files.state_number_clashes {
            outcome.problems.push(problem(None, false, format!("state numarası çakıştı: '{state}' (numara derlemeden derlemeye değişebilir)")));
        }
        outcome.compiled.push(CompiledSourceSummary {
            list_path: source.list_path.clone(),
            quest_name: String::from_utf8_lossy(&quest.quest_name).into_owned(),
            state_count: quest.state_names.len(),
            file_count: files.files.len(),
            define_count: preprocessed.definitions.len(),
        });
        outcome.tree.add(&files);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quest::compiler::parser::NoSyntaxCheck;

    fn source(list_path: &str, content: &str) -> QuestSource {
        QuestSource { list_path: list_path.into(), content: content.as_bytes().to_vec() }
    }

    #[test]
    fn a_list_is_compiled_and_problems_are_collected() {
        let sources = [
            source("a.quest", "define npc 20001\nquest a begin state start begin when npc.click begin say(1) end end end"),
            source("broken.quest", "define x 1\n\nquest b begin\nstate start begin\nwhen login begin set_state(nowhere) end end end"),
            source("b.quest", "quest c begin state start begin when login begin unknown_call() end end end"),
        ];
        let known = BTreeSet::from(["say".to_string()]);
        let outcome = compile_sources(&sources, &NoSyntaxCheck, &known);
        assert_eq!(outcome.compiled.len(), 2);
        assert_eq!(outcome.compiled[0].define_count, 1);
        assert_eq!(outcome.tree.files[&"20001/click/a.start".to_string()], b"say ( 1 ) ");
        assert_eq!(outcome.error_count(), 1);
        let error = outcome.problems.iter().find(|problem| problem.is_error).unwrap();
        assert_eq!((error.list_path.as_str(), error.line), ("broken.quest", Some(5)));
        assert!(outcome.problems.iter().any(|problem| !problem.is_error && problem.message.contains("unknown_call")));
    }
}
