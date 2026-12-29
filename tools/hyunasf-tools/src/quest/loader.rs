//! Reads the quest inputs from disk. This is the only file I/O of the quest analyses; everything else works on what
//! is returned here.
//!
//! Files are read as bytes: the original data is latin1 / cp1252, and the analyses only need ASCII names. The list of
//! written server functions comes from the server crate (see [`server_functions`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};

use super::compiler::QuestSource;
use super::lua_syntax::tokenize_script;
use super::natives::{AnalysedScript, ScriptOrigin, ServerFunctions, collect_symbols};
use super::object_tree::SourceFile;
use crate::formats::code_page::CodePage;
use crate::formats::quest_function_list::parse_quest_function_list;
use crate::formats::quest_list::{QuestListEntry, parse_quest_list};
use crate::formats::quest_npc_list::QuestNpcList;

/// Name of the compiled tree inside the quest folder.
pub const OBJECT_DIRECTORY: &str = "object";

/// Reads every file below `directory`, paths relative to it with `/` separators. Hidden entries and `CVS` folders are
/// skipped, like the original loader does.
pub fn read_directory_files(directory: &Path) -> Result<Vec<SourceFile>> {
    let mut files = Vec::new();
    read_directory_recursive(directory, "", &mut files)?;
    Ok(files)
}

fn read_directory_recursive(directory: &Path, relative_prefix: &str, files: &mut Vec<SourceFile>) -> Result<()> {
    let entries = std::fs::read_dir(directory).with_context(|| format!("{} okunamadı (izinleri kontrol et)", directory.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| format!("{} okunamadı", directory.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.eq_ignore_ascii_case("CVS") {
            continue;
        }
        let path = entry.path();
        let relative_path = if relative_prefix.is_empty() { name } else { format!("{relative_prefix}/{name}") };
        if path.is_dir() {
            read_directory_recursive(&path, &relative_path, files)?;
        } else {
            let content = std::fs::read(&path).with_context(|| format!("{} okunamadı", path.display()))?;
            files.push(SourceFile { relative_path, content });
        }
    }
    Ok(())
}

/// The compiled tree `quest/object/`.
pub fn read_object_tree(quest_directory: &Path) -> Result<Vec<SourceFile>> {
    read_directory_files(&quest_directory.join(OBJECT_DIRECTORY))
}

/// `questlib.lua` and `libraries/**/*.lua`, paths relative to the quest folder.
pub fn read_library_scripts(quest_directory: &Path) -> Result<Vec<SourceFile>> {
    let mut scripts = Vec::new();
    let questlib = quest_directory.join("questlib.lua");
    if questlib.is_file() {
        let content = std::fs::read(&questlib).with_context(|| format!("{} okunamadı", questlib.display()))?;
        scripts.push(SourceFile { relative_path: "questlib.lua".into(), content });
    }
    let libraries = quest_directory.join("libraries");
    if libraries.is_dir() {
        for mut file in read_directory_files(&libraries)? {
            if file.relative_path.ends_with(".lua") {
                file.relative_path = format!("libraries/{}", file.relative_path);
                scripts.push(file);
            }
        }
    }
    Ok(scripts)
}

/// `quest/questnpc.txt`.
pub fn read_quest_npc_list(quest_directory: &Path) -> Result<QuestNpcList> {
    let path = quest_directory.join("questnpc.txt");
    let bytes = std::fs::read(&path).with_context(|| format!("{} okunamadı", path.display()))?;
    Ok(QuestNpcList::parse(&String::from_utf8_lossy(&bytes)))
}

/// `quest/quest_functions`.
pub fn read_quest_function_list(quest_directory: &Path) -> Result<BTreeSet<String>> {
    let path = quest_directory.join("quest_functions");
    let bytes = std::fs::read(&path).with_context(|| format!("{} okunamadı", path.display()))?;
    Ok(parse_quest_function_list(&String::from_utf8_lossy(&bytes)))
}

/// `quest/quest_list`: the sources to compile, in order.
pub fn read_quest_list(quest_directory: &Path) -> Result<Vec<QuestListEntry>> {
    let path = quest_directory.join("quest_list");
    let bytes = std::fs::read(&path).with_context(|| format!("{} okunamadı", path.display()))?;
    Ok(parse_quest_list(&String::from_utf8_lossy(&bytes)))
}

/// Reads the source files named by `list_paths` (relative to the quest folder).
pub fn read_quest_sources(quest_directory: &Path, list_paths: &[String]) -> Result<Vec<QuestSource>> {
    list_paths
        .iter()
        .map(|list_path| {
            let path = quest_directory.join(list_path);
            let content = std::fs::read(&path).with_context(|| format!("{} okunamadı (quest_list kaydı: {list_path})", path.display()))?;
            Ok(QuestSource { list_path: list_path.clone(), content })
        })
        .collect()
}

/// The author's source file of a quest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestSourceText {
    /// Path in `quest_list`, relative to the quest folder.
    pub list_path: String,
    pub text: String,
}

/// The source files `quest_list` names, by the quests they define (`quest <name> begin`). A file that cannot be read is
/// left out: the compiled tree is what the server runs, the source is only there to be read.
pub fn read_quest_source_texts(quest_directory: &Path) -> Result<BTreeMap<String, QuestSourceText>> {
    let mut texts = BTreeMap::new();
    for entry in read_quest_list(quest_directory)? {
        let Ok(content) = std::fs::read(quest_directory.join(&entry.path)) else { continue };
        let text = String::from_utf8(content).unwrap_or_else(|error| CodePage::for_language_code("tr").decode(error.as_bytes()));
        for name in quest_names_of(&text) {
            texts.entry(name.to_string()).or_insert_with(|| QuestSourceText { list_path: entry.path.clone(), text: text.clone() });
        }
    }
    Ok(texts)
}

/// The names in the `quest <name> begin` lines of a source.
fn quest_names_of(text: &str) -> impl Iterator<Item = &str> {
    text.trim_start_matches('\u{feff}').lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        (words.next()? == "quest").then_some(())?;
        words.next()
    })
}

/// The quest functions the Rust server registers, asked from the server crate itself (no source scanning).
pub fn server_functions() -> ServerFunctions {
    ServerFunctions { written: hyunasf_game_service::quest::api::written_function_names().into_iter().collect() }
}

/// A script that could not be split into tokens.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ScanFailure {
    pub path: String,
    pub message: String,
}

/// Tokenizes the object tree and library scripts. Object scripts belong to the quest named by their file name
/// (`<quest>.<state>...` or `state/<quest>`).
pub fn analyse_scripts(object_files: &[SourceFile], library_files: &[SourceFile]) -> (Vec<AnalysedScript>, Vec<ScanFailure>) {
    let mut scripts = Vec::new();
    let mut failures = Vec::new();
    let mut analyse = |display_path: String, origin: ScriptOrigin, content: &[u8]| match tokenize_script(content, &display_path) {
        Ok(tokens) => scripts.push(AnalysedScript { display_path, origin, symbols: collect_symbols(&tokens) }),
        Err(message) => failures.push(ScanFailure { path: display_path, message }),
    };
    for file in object_files {
        let file_name = file.relative_path.rsplit('/').next().unwrap_or_default();
        let quest = file_name.split('.').next().unwrap_or_default().to_string();
        analyse(format!("{OBJECT_DIRECTORY}/{}", file.relative_path), ScriptOrigin::Quest(quest), &file.content);
    }
    for file in library_files {
        analyse(file.relative_path.clone(), ScriptOrigin::Library, &file.content);
    }
    (scripts, failures)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quests_are_named_by_their_first_lines() {
        let text = "\u{feff}quest first begin\n  state start begin\n  -- quest not_this\n  end\nend\nquest\tsecond begin\nquestion x\nquest";
        assert_eq!(quest_names_of(text).collect::<Vec<_>>(), ["first", "second"]);
    }

    #[test]
    fn object_scripts_belong_to_their_quest() {
        let object_files = [
            SourceFile { relative_path: "20011/chat/oxevent.start.0.script".into(), content: b"say()".to_vec() },
            SourceFile { relative_path: "state/oxevent".into(), content: b"oxevent={[\"start\"]=0}".to_vec() },
            SourceFile { relative_path: "1/click/broken.start".into(), content: b"say(\"open".to_vec() },
        ];
        let library_files = [SourceFile { relative_path: "questlib.lua".into(), content: b"function f() end".to_vec() }];
        let (scripts, failures) = analyse_scripts(&object_files, &library_files);
        assert_eq!(scripts.len(), 3);
        assert_eq!(scripts[0].origin, ScriptOrigin::Quest("oxevent".into()));
        assert_eq!(scripts[0].display_path, "object/20011/chat/oxevent.start.0.script");
        assert_eq!(scripts[1].origin, ScriptOrigin::Quest("oxevent".into()));
        assert_eq!(scripts[2].origin, ScriptOrigin::Library);
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, "object/1/click/broken.start");
    }
}
