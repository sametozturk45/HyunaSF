//! Turns a [`CompiledQuest`] into the files `qc` writes below `object/` (the end of `parse()` in `qc.cc`):
//!
//! ```text
//! state/<quest>                              <quest>={["start"]=0,["<state>"]=<crc>,...<functions>}
//! begin_condition/<quest>                    return <condition>           (only with `quest x with ... begin`)
//! notarget/<event>/<quest>.<state>           body of an event without NPC (`login`, `levelup`)
//! <npc>/<event>/<quest>.<state>              body of an NPC event (`20001.click`)
//! <folder>/<event>/<quest>.<state>.<n>.script | .when | .arg      bodies with an argument (`chat."text"`)
//! ```
//! Event folder names are lower case, the NPC folder keeps its spelling. A state's number is the CRC-32 of its name as a
//! signed 32 bit integer; on a clash the number is increased until it is free (the original warns that the numbers may
//! then change between compiles).
//!
//! [`QuestTree`] collects the files of many quests in compile order; a later file with the same path replaces the
//! earlier one, other files stay (like writing into the same folder).

use std::collections::{BTreeMap, BTreeSet};

use super::parser::CompiledQuest;
use crate::formats::crc32::crc32;

/// One output file, its path relative to `object/` with `/` separators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputFile {
    pub relative_path: String,
    pub content: Vec<u8>,
}

/// The files of one quest plus warnings about them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestFiles {
    pub files: Vec<OutputFile>,
    /// State names whose CRC clashed with another state of the quest.
    pub state_number_clashes: Vec<String>,
}

/// The state number `qc` gives a state name (before clash handling).
pub fn state_number(state_name: &[u8]) -> i32 {
    crc32(state_name) as i32
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Builds the files of one quest.
pub fn quest_files(quest: &CompiledQuest) -> QuestFiles {
    let mut output = QuestFiles::default();
    let quest_name = text(&quest.quest_name);
    if !quest.state_names.is_empty() {
        let (content, clashes) = state_table(quest);
        output.files.push(OutputFile { relative_path: format!("state/{quest_name}"), content });
        output.state_number_clashes = clashes;
    }
    if !quest.start_condition.is_empty() {
        let content = [&b"return "[..], &quest.start_condition].concat();
        output.files.push(OutputFile { relative_path: format!("begin_condition/{quest_name}"), content });
    }
    for (event, states) in &quest.argument_scripts {
        let folder = event_folder(event);
        for (state, scripts) in states {
            let state = text(state);
            for (index, script) in scripts.iter().enumerate() {
                let stem = format!("{folder}/{quest_name}.{state}.{index}");
                output.files.push(OutputFile { relative_path: format!("{stem}.script"), content: script.script.clone() });
                let when = if script.condition.is_empty() { Vec::new() } else { [&b"return "[..], &script.condition].concat() };
                output.files.push(OutputFile { relative_path: format!("{stem}.when"), content: when });
                let argument = script.argument.get(1..).unwrap_or_default().to_vec();
                output.files.push(OutputFile { relative_path: format!("{stem}.arg"), content: argument });
            }
        }
    }
    for (event, states) in &quest.plain_scripts {
        let folder = event_folder(event);
        for (state, script) in states {
            output.files.push(OutputFile { relative_path: format!("{folder}/{quest_name}.{}", text(state)), content: script.clone() });
        }
    }
    output
}

/// `login` -> `notarget/login`, `20001.Click` -> `20001/click`.
fn event_folder(event: &[u8]) -> String {
    let event = text(event);
    match event.split_once('.') {
        None => format!("notarget/{}", event.to_ascii_lowercase()),
        Some((npc, event_name)) => format!("{npc}/{}", event_name.to_ascii_lowercase()),
    }
}

/// `<quest>={["start"]=0,["a"]=<crc>,...<functions>}` and the names whose number clashed.
fn state_table(quest: &CompiledQuest) -> (Vec<u8>, Vec<String>) {
    let mut numbers: BTreeMap<&[u8], i32> = BTreeMap::new();
    let mut used_numbers = BTreeSet::new();
    let mut clashes = Vec::new();
    numbers.insert(b"start", 0);
    for name in &quest.state_names {
        let mut number = state_number(name);
        if !used_numbers.insert(number) {
            number = number.wrapping_add(1);
            while used_numbers.contains(&number) {
                number = number.wrapping_add(1);
            }
            used_numbers.insert(number);
            clashes.push(text(name));
        }
        numbers.entry(name).or_insert(number);
    }
    let mut content = quest.quest_name.clone();
    content.extend_from_slice(b"={[\"start\"]=0");
    for name in quest.state_names.iter().filter(|name| name.as_slice() != b"start") {
        content.extend_from_slice(b",[\"");
        content.extend_from_slice(name);
        content.extend_from_slice(format!("\"]={}", numbers[name.as_slice()]).as_bytes());
    }
    content.extend_from_slice(&quest.functions_text);
    content.push(b'}');
    (content, clashes)
}

/// The output of a whole compile: relative path -> content, in path order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestTree {
    pub files: BTreeMap<String, Vec<u8>>,
}

impl QuestTree {
    /// Adds a quest's files; a file with the same path replaces the earlier one.
    pub fn add(&mut self, files: &QuestFiles) {
        for file in &files.files {
            self.files.insert(file.relative_path.clone(), file.content.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quest::compiler::parser::{NoSyntaxCheck, compile_quest};

    fn files_of(source: &str) -> BTreeMap<String, String> {
        let quest = compile_quest(source.as_bytes(), &NoSyntaxCheck).unwrap();
        quest_files(&quest).files.into_iter().map(|file| (file.relative_path, String::from_utf8(file.content).unwrap())).collect()
    }

    #[test]
    fn state_numbers_are_signed_crc32() {
        assert_eq!(state_number(b"use"), -1_800_287_157);
    }

    #[test]
    fn layout_matches_the_original() {
        let files = files_of(
            "quest stash begin state start begin when warehouse_keeper.chat.\"Open\" with pc.level > 1 begin set_state(use) end \
             when LOGIN begin x() end when 20001.Click begin end end state use begin end end",
        );
        let expected: BTreeMap<String, String> = [
            ("state/stash", "stash={[\"start\"]=0,[\"use\"]=-1800287157}"),
            ("warehouse_keeper/chat/stash.start.0.script", "set_state ( \"use\" ) "),
            ("warehouse_keeper/chat/stash.start.0.when", "return pc . level > 1"),
            ("warehouse_keeper/chat/stash.start.0.arg", "\"Open\""),
            ("notarget/login/stash.start", "x ( ) "),
            ("20001/click/stash.start", ""),
        ]
        .into_iter()
        .map(|(path, content)| (path.to_string(), content.to_string()))
        .collect();
        assert_eq!(files, expected);
    }

    #[test]
    fn functions_and_begin_conditions() {
        let files = files_of("quest q with pc.level > 1 begin state start begin function f() return 1 end end end");
        assert_eq!(files["state/q"], "q={[\"start\"]=0,f= function ()return 1 end }");
        assert_eq!(files["begin_condition/q"], "return pc . level > 1");
    }

    #[test]
    fn later_quests_replace_files_with_the_same_path() {
        let mut tree = QuestTree::default();
        tree.add(&QuestFiles { files: vec![OutputFile { relative_path: "a".into(), content: b"1".to_vec() }, OutputFile { relative_path: "b".into(), content: b"1".to_vec() }], ..Default::default() });
        tree.add(&QuestFiles { files: vec![OutputFile { relative_path: "a".into(), content: b"2".to_vec() }], ..Default::default() });
        assert_eq!(tree.files["a"], b"2");
        assert_eq!(tree.files["b"], b"1");
    }
}
