//! The quest progress of one player (original `quest::PC`: flags and per quest state).
//!
//! Progress is a set of integer flags named `<quest>.<flag>`. The flag `<quest>.__status` holds the state the player
//! is in for that quest. A flag set to 0 does not exist: setting it deletes it. Every change is remembered until
//! the next save, which writes only what changed (`GD_QUEST_SAVE`: value 0 deletes the row).

use std::collections::BTreeMap;

use hyunasf_protocol::generated::tables::QuestTable;
use hyunasf_protocol::wire::FixedCString;

/// The flag of a quest that holds its state number.
pub const STATUS_FLAG_SUFFIX: &str = ".__status";

#[derive(Debug, Default)]
pub struct PlayerQuests {
    flags: BTreeMap<String, i32>,
    /// What changed since the last save; value 0 means the flag was deleted.
    unsaved: BTreeMap<String, i32>,
    /// The quests the player has started, with their state (original `m_QuestInfo`). A quest in the start state
    /// has no stored flag, so after a reload it counts as not started - same as the original.
    states: BTreeMap<String, i32>,
    loaded: bool,
}

impl PlayerQuests {
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Takes the rows the db service delivered (original `CInputDB::QuestLoad`). Only the first delivery counts.
    pub fn load(&mut self, rows: &[QuestTable]) {
        if self.loaded {
            return;
        }
        for row in rows {
            let flag_name = format!("{}.{}", row.name.to_text_lossy(), row.state.to_text_lossy());
            self.set_flag(&flag_name, row.value);
        }
        // What was just loaded is already saved.
        self.unsaved.clear();
        self.loaded = true;
        // Original `PC::Build`: every `<quest>.__status` flag is a quest in progress.
        self.states = self
            .flags
            .iter()
            .filter_map(|(name, &state)| name.strip_suffix(STATUS_FLAG_SUFFIX).map(|quest| (quest.to_string(), state)))
            .collect();
    }

    pub fn flag(&self, name: &str) -> i32 {
        self.flags.get(name).copied().unwrap_or(0)
    }

    /// Sets a flag; 0 deletes it.
    pub fn set_flag(&mut self, name: &str, value: i32) {
        if value == 0 {
            self.delete_flag(name);
        } else if self.flags.insert(name.to_string(), value) != Some(value) {
            self.unsaved.insert(name.to_string(), value);
        }
    }

    /// Deletes a flag; returns whether it existed.
    pub fn delete_flag(&mut self, name: &str) -> bool {
        let existed = self.flags.remove(name).is_some();
        if existed {
            self.unsaved.insert(name.to_string(), 0);
        }
        existed
    }

    /// The state of a quest the player has started.
    pub fn quest_state(&self, quest_name: &str) -> Option<i32> {
        self.states.get(quest_name).copied()
    }

    /// The quests the player has started (name and state), by name.
    pub fn started_quests(&self) -> impl Iterator<Item = (&str, i32)> {
        self.states.iter().map(|(name, &state)| (name.as_str(), state))
    }

    /// Puts the player in a state of a quest (original `PC::SetQuest`): the quest counts as started.
    pub fn set_quest_state(&mut self, quest_name: &str, state: i32) {
        self.states.insert(quest_name.to_string(), state);
        self.set_flag(&format!("{quest_name}{STATUS_FLAG_SUFFIX}"), state);
    }

    /// Forgets the progress of a quest (original `PC::ClearQuest`): its flags are deleted and its state goes back to the start.
    pub fn clear_quest(&mut self, quest_name: &str) {
        let prefix = format!("{quest_name}.");
        let names: Vec<String> = self.flags.keys().filter(|name| name.starts_with(&prefix)).cloned().collect();
        for name in names {
            self.delete_flag(&name);
        }
        if let Some(state) = self.states.get_mut(quest_name) {
            *state = 0;
        }
    }

    /// Forgets all progress: every flag is deleted (saved as such) and no quest counts as started.
    pub fn clear_all(&mut self) {
        let names: Vec<String> = self.flags.keys().cloned().collect();
        for name in names {
            self.delete_flag(&name);
        }
        self.states.clear();
    }

    /// Every flag with its value (for the GM flag list).
    pub fn flags(&self) -> impl Iterator<Item = (&str, i32)> {
        self.flags.iter().map(|(name, &value)| (name.as_str(), value))
    }

    /// The rows to send to the db service, and forgets them (original `PC::Save`).
    pub fn take_unsaved_rows(&mut self, player_id: u32) -> Vec<QuestTable> {
        std::mem::take(&mut self.unsaved)
            .into_iter()
            .filter_map(|(flag_name, value)| {
                let (quest, flag) = flag_name.split_once('.')?;
                if quest.is_empty() || flag.is_empty() {
                    return None;
                }
                Some(QuestTable { pid: player_id, name: FixedCString::from_text(quest), state: FixedCString::from_text(flag), value })
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/game/quest/player_quests.rs"]
mod tests;
