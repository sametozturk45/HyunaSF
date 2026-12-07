//! The quests and their states (original `CQuestManager::RegisterQuest`, `BuildStateIndexToName`).
//!
//! Every quest has a name and a number (starting at 1; 0 means "no such quest"). Its states are named in the state
//! file of the compiled quest tree, a Lua table like `{["start"]=0, ["reward"]=1322349139}`: the number of a
//! state is a hash of its name, chosen by the quest compiler. The number is what a player's progress stores.

use std::collections::HashMap;

/// The state every quest starts in.
pub const START_STATE_NAME: &str = "start";
/// The number of the start state.
pub const START_STATE_INDEX: i32 = 0;

#[derive(Debug, Default)]
struct QuestEntry {
    name: String,
    /// State number -> name.
    state_names: HashMap<i32, String>,
    /// State name -> number.
    state_indices: HashMap<String, i32>,
}

/// All quests of the server.
#[derive(Debug, Default)]
pub struct QuestRegistry {
    entries: Vec<QuestEntry>,
    quest_indices: HashMap<String, u32>,
    /// The category page of the quest list each quest belongs to (`questcategory.txt`).
    categories: HashMap<u32, u16>,
}

impl QuestRegistry {
    /// Registers a quest and returns its number. Registering a name twice returns the first number.
    pub fn register_quest(&mut self, name: &str) -> u32 {
        if let Some(&index) = self.quest_indices.get(name) {
            return index;
        }
        self.entries.push(QuestEntry { name: name.to_string(), ..QuestEntry::default() });
        let index = self.entries.len() as u32;
        self.quest_indices.insert(name.to_string(), index);
        index
    }

    /// Names a state of a quest.
    pub fn register_state(&mut self, quest_index: u32, state_name: &str, state_index: i32) {
        if let Some(entry) = self.entry_mut(quest_index) {
            entry.state_names.insert(state_index, state_name.to_string());
            entry.state_indices.insert(state_name.to_string(), state_index);
        }
    }

    /// The number of the quest, or `None` when there is no quest of that name.
    pub fn quest_index(&self, name: &str) -> Option<u32> {
        self.quest_indices.get(name).copied()
    }

    pub fn quest_name(&self, quest_index: u32) -> Option<&str> {
        self.entry(quest_index).map(|entry| entry.name.as_str())
    }

    pub fn state_index(&self, quest_index: u32, state_name: &str) -> Option<i32> {
        self.entry(quest_index)?.state_indices.get(state_name).copied()
    }

    pub fn state_name(&self, quest_index: u32, state_index: i32) -> Option<&str> {
        self.entry(quest_index)?.state_names.get(&state_index).map(String::as_str)
    }

    pub fn set_category(&mut self, quest_index: u32, category: u16) {
        self.categories.insert(quest_index, category);
    }

    /// The category page of a quest, 0 when it has none.
    pub fn category(&self, quest_index: u32) -> u16 {
        self.categories.get(&quest_index).copied().unwrap_or(0)
    }

    pub fn quest_count(&self) -> usize {
        self.entries.len()
    }

    fn entry(&self, quest_index: u32) -> Option<&QuestEntry> {
        self.entries.get((quest_index as usize).checked_sub(1)?)
    }

    fn entry_mut(&mut self, quest_index: u32) -> Option<&mut QuestEntry> {
        self.entries.get_mut((quest_index as usize).checked_sub(1)?)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/game/quest/registry.rs"]
mod tests;
