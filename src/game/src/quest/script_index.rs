//! The compiled quest scripts of every NPC (original `quest::NPC::Set` and `LoadStateScript`).
//!
//! The compiled quest tree has this layout:
//!
//! ```text
//! object/<npc script name>/<event>/<quest>.<state>                  one script per (quest, state)
//! object/<npc script name>/<event>/<quest>.<state>.<n>.script       n-th script with a condition and a label
//! object/<npc script name>/<event>/<quest>.<state>.<n>.when         condition of the n-th script (Lua)
//! object/<npc script name>/<event>/<quest>.<state>.<n>.arg          label of the n-th script (chat menu entry)
//! ```
//!
//! An "NPC" here is anything quests attach to: a real NPC or monster (its vnum maps to a script name through
//! `questnpc.txt`), an item (its vnum is the script name) or nobody (`notarget`, vnum 0: events like login).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use super::events::QuestEvent;
use super::registry::QuestRegistry;

/// The vnum under which the scripts without a target (login, kill of anything, level up...) are kept.
pub const NO_TARGET_VNUM: u32 = 0;
/// Script folders that are not in `questnpc.txt` get numbers from here on (above every real vnum).
pub const NAMED_SCRIPT_VNUM_BASE: u32 = 4_000_000_000;
/// The script folder of the scripts without a target.
pub const NO_TARGET_SCRIPT_NAME: &str = "notarget";

/// One script of a chat or target event: shown in the chat menu under `argument` when `when_condition` holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArgumentScript {
    /// Lua chunk that returns whether the script applies (empty: always).
    pub when_condition: String,
    /// The menu entry text, or for the target event `<target name>.<verb>`.
    pub argument: String,
    /// The Lua chunk to run.
    pub script: String,
}

/// The scripts of one NPC.
#[derive(Debug, Default)]
pub struct NpcScripts {
    /// event -> quest -> state -> Lua chunk.
    plain: HashMap<QuestEvent, BTreeMap<u32, BTreeMap<i32, String>>>,
    /// event -> quest -> state -> scripts in file order.
    with_arguments: HashMap<QuestEvent, BTreeMap<u32, BTreeMap<i32, Vec<ArgumentScript>>>>,
}

impl NpcScripts {
    /// The script of a quest in a state, for events without labels.
    pub fn plain_script(&self, event: QuestEvent, quest_index: u32, state_index: i32) -> Option<&str> {
        self.plain.get(&event)?.get(&quest_index)?.get(&state_index).map(String::as_str)
    }

    /// Every quest that has a plain script for the event, with the scripts by state.
    pub fn plain_scripts_of(&self, event: QuestEvent) -> impl Iterator<Item = (u32, &BTreeMap<i32, String>)> {
        self.plain.get(&event).into_iter().flat_map(|quests| quests.iter().map(|(quest, states)| (*quest, states)))
    }

    /// The scripts of a quest in a state, for events with labels (chat, target).
    pub fn argument_scripts(&self, event: QuestEvent, quest_index: u32, state_index: i32) -> &[ArgumentScript] {
        self.with_arguments
            .get(&event)
            .and_then(|quests| quests.get(&quest_index))
            .and_then(|states| states.get(&state_index))
            .map_or(&[], Vec::as_slice)
    }

    /// Every quest that has scripts with labels for the event, with the scripts by state.
    pub fn argument_scripts_of(&self, event: QuestEvent) -> impl Iterator<Item = (u32, &BTreeMap<i32, Vec<ArgumentScript>>)> {
        self.with_arguments.get(&event).into_iter().flat_map(|quests| quests.iter().map(|(quest, states)| (*quest, states)))
    }

    /// Whether the NPC has anything to say in the chat menu.
    pub fn has_chat(&self) -> bool {
        self.with_arguments.get(&QuestEvent::Chat).is_some_and(|quests| !quests.is_empty())
    }

    pub fn is_empty(&self) -> bool {
        self.plain.is_empty() && self.with_arguments.is_empty()
    }
}

/// Which file of an argument script a name belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptPart {
    When,
    Argument,
    Script,
}

/// A file name of the compiled tree, taken apart.
#[derive(Debug, PartialEq, Eq)]
struct ScriptFileName<'a> {
    quest_name: &'a str,
    state_name: &'a str,
    /// `Some((index, part))` for `<quest>.<state>.<index>.<part>`, `None` for `<quest>.<state>`.
    argument_part: Option<(usize, ScriptPart)>,
}

/// Why a file name is not a script of the compiled tree.
#[derive(Debug, PartialEq, Eq)]
enum ScriptFileNameError {
    MissingState,
    BadIndex,
    BadPart,
}

fn parse_script_file_name(file_name: &str) -> Result<ScriptFileName<'_>, ScriptFileNameError> {
    let mut pieces = file_name.split('.');
    let quest_name = pieces.next().unwrap_or_default();
    let state_name = pieces.next().filter(|state| !state.is_empty()).ok_or(ScriptFileNameError::MissingState)?;
    let Some(index_text) = pieces.next() else {
        return Ok(ScriptFileName { quest_name, state_name, argument_part: None });
    };
    let index = index_text.parse::<usize>().map_err(|_| ScriptFileNameError::BadIndex)?;
    let part = match pieces.next() {
        Some("when") => ScriptPart::When,
        Some("arg") => ScriptPart::Argument,
        Some("script") => ScriptPart::Script,
        _ => return Err(ScriptFileNameError::BadPart),
    };
    if pieces.next().is_some() {
        return Err(ScriptFileNameError::BadPart);
    }
    Ok(ScriptFileName { quest_name, state_name, argument_part: Some((index, part)) })
}

/// All NPC scripts of the server, by vnum.
#[derive(Debug, Default)]
pub struct QuestScriptIndex {
    npcs: HashMap<u32, NpcScripts>,
    /// NPC script name -> vnum (original `m_mapNPCNameID`).
    vnum_by_script_name: HashMap<String, u32>,
    /// Problems found while reading the tree; a bad file never stops the others from loading.
    pub warnings: Vec<String>,
}

impl QuestScriptIndex {
    /// Reads `questnpc.txt` and the scripts of the NPCs listed in it, the folders named after a vnum, and the scripts
    /// without a target.
    pub fn load(quest_directory: &Path, registry: &QuestRegistry) -> std::io::Result<Self> {
        let mut index = Self::default();
        let object_directory = quest_directory.join("object");
        let npc_list = fs::read_to_string(quest_directory.join("questnpc.txt"))?;
        for (vnum, script_name) in parse_npc_list(&npc_list) {
            index.vnum_by_script_name.insert(script_name.clone(), vnum);
            index.load_npc(&object_directory, vnum, &script_name, registry);
        }
        index.load_npc(&object_directory, NO_TARGET_VNUM, NO_TARGET_SCRIPT_NAME, registry);
        // A folder named after a vnum holds the scripts of that NPC or item (the original loads it when the first
        // character of that vnum appears; loading every one at boot is the same and costs little).
        if let Ok(entries) = fs::read_dir(&object_directory) {
            let mut vnum_folders: Vec<(u32, String)> = entries
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter_map(|name| name.parse::<u32>().ok().map(|vnum| (vnum, name)))
                .collect();
            vnum_folders.sort();
            for (vnum, folder) in vnum_folders {
                index.load_npc(&object_directory, vnum, &folder, registry);
            }
        }
        // Folders named after a script (timers like `ss_exit`) belong to nobody in `questnpc.txt`: the original gives
        // them a number when the first timer of that name is set (`LoadTimerScript`). Doing it at boot is the same.
        if let Ok(entries) = fs::read_dir(&object_directory) {
            let mut script_folders: Vec<String> = entries
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| name.parse::<u32>().is_err() && name != "state" && name != NO_TARGET_SCRIPT_NAME && !index.vnum_by_script_name.contains_key(name))
                .collect();
            script_folders.sort();
            for (offset, folder) in script_folders.into_iter().enumerate() {
                let vnum = NAMED_SCRIPT_VNUM_BASE + offset as u32;
                index.vnum_by_script_name.insert(folder.clone(), vnum);
                index.load_npc(&object_directory, vnum, &folder, registry);
            }
        }
        Ok(index)
    }

    /// Reads the scripts of one NPC from `object/<script_name>/` and files them under `vnum`.
    /// Used for the NPCs of `questnpc.txt` and later for items, whose script folder is named after the vnum.
    pub fn load_npc(&mut self, object_directory: &Path, vnum: u32, script_name: &str, registry: &QuestRegistry) {
        let mut scripts = self.npcs.remove(&vnum).unwrap_or_default();
        for event in QuestEvent::ALL {
            let event_directory = object_directory.join(script_name).join(event.directory_name());
            let Ok(entries) = fs::read_dir(&event_directory) else { continue };
            // Directory order is arbitrary; sorting keeps the loading (and its warnings) reproducible.
            let mut file_names: Vec<String> = entries.flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
            file_names.sort();
            for file_name in file_names.iter().filter(|name| !name.starts_with('.') && !name.to_ascii_lowercase().starts_with("cvs")) {
                match fs::read(event_directory.join(file_name)) {
                    Ok(bytes) => self.file_script(&mut scripts, event, file_name, &String::from_utf8_lossy(&bytes), registry),
                    Err(error) => self.warnings.push(format!("cannot read {}: {error}", event_directory.join(file_name).display())),
                }
            }
        }
        self.npcs.insert(vnum, scripts);
    }

    /// Files the contents of one script file under its quest, state and event (original `LoadStateScript`).
    fn file_script(&mut self, scripts: &mut NpcScripts, event: QuestEvent, file_name: &str, contents: &str, registry: &QuestRegistry) {
        let parsed = match parse_script_file_name(file_name) {
            Ok(parsed) => parsed,
            Err(problem) => {
                self.warnings.push(format!("{event:?}/{file_name}: not a script file name ({problem:?})"));
                return;
            }
        };
        let Some(quest_index) = registry.quest_index(parsed.quest_name) else {
            self.warnings.push(format!("{event:?}/{file_name}: unknown quest {}", parsed.quest_name));
            return;
        };
        let Some(state_index) = registry.state_index(quest_index, parsed.state_name) else {
            self.warnings.push(format!("{event:?}/{file_name}: quest {} has no state {}", parsed.quest_name, parsed.state_name));
            return;
        };
        match parsed.argument_part {
            None => {
                scripts.plain.entry(event).or_default().entry(quest_index).or_default().insert(state_index, contents.to_string());
            }
            Some((index, part)) => {
                let list = scripts.with_arguments.entry(event).or_default().entry(quest_index).or_default().entry(state_index).or_default();
                if list.len() <= index {
                    list.resize_with(index + 1, ArgumentScript::default);
                }
                let entry = &mut list[index];
                match part {
                    ScriptPart::When => entry.when_condition = contents.to_string(),
                    // The original reads only the first line of the label.
                    ScriptPart::Argument => entry.argument = contents.lines().next().unwrap_or_default().to_string(),
                    ScriptPart::Script => entry.script = contents.to_string(),
                }
            }
        }
    }

    pub fn npc(&self, vnum: u32) -> Option<&NpcScripts> {
        self.npcs.get(&vnum)
    }

    /// The vnum of the NPC with that script name (original `FindNPCIDByName`).
    pub fn vnum_of_script_name(&self, script_name: &str) -> Option<u32> {
        self.vnum_by_script_name.get(script_name).copied()
    }

    pub fn npc_count(&self) -> usize {
        self.npcs.len()
    }

    /// How many scripts (plain and with labels) were loaded in total.
    pub fn script_count(&self) -> usize {
        self.npcs
            .values()
            .map(|npc| {
                let plain: usize = npc.plain.values().flat_map(BTreeMap::values).map(BTreeMap::len).sum();
                let labelled: usize = npc.with_arguments.values().flat_map(BTreeMap::values).flat_map(BTreeMap::values).map(Vec::len).sum();
                plain + labelled
            })
            .sum()
    }
}

/// The lines of `questnpc.txt`: `<vnum> <script name>`. A script name that is a number is skipped (as the original does).
fn parse_npc_list(text: &str) -> Vec<(u32, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (vnum_text, name) = line.split_once(char::is_whitespace)?;
            let name = name.trim();
            if name.is_empty() || name.parse::<i64>().is_ok_and(|number| number != 0) {
                return None;
            }
            Some((vnum_text.parse().ok()?, name.to_string()))
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../../tests/unit/game/quest/script_index.rs"]
mod tests;
