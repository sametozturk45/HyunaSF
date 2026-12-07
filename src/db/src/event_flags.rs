//! Server-wide event flags (original `m_map_lEventFlag`): named integers kept in RAM, persisted as
//! `quest` rows of player 0 and mirrored to every core.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// Flags whose changes are forwarded to the cores but never stored (original `SetEventFlag` filters:
/// `__BOSS_TRACK__`, `__ACHIEVEMENT__`, `__WORLDBOSS__`).
fn is_transient(name: &str) -> bool {
    name.contains("track") || name == "achievement_reload" || name.contains("worldboss_")
}

#[derive(Default)]
pub struct EventFlagRegistry {
    flags: Mutex<BTreeMap<String, i32>>,
}

/// What a `GD_SET_EVENT_FLAG` request changed.
#[derive(Debug, PartialEq, Eq)]
pub enum FlagChange {
    /// Transient flag: forwarded only.
    Transient,
    /// Same value as before: nothing to store.
    Unchanged,
    /// New or different value: must be persisted.
    Changed,
}

impl EventFlagRegistry {
    /// Replaces the content with the flags loaded at startup.
    pub fn load(&self, flags: impl IntoIterator<Item = (String, i32)>) {
        let mut map = self.flags.lock().expect("event flags poisoned");
        for (name, value) in flags {
            // `emplace` semantics: the first row of a name wins.
            map.entry(name).or_insert(value);
        }
    }

    /// Original `SetEventFlag` bookkeeping (the forwarding to cores happens in the handler).
    pub fn set(&self, name: &str, value: i32) -> FlagChange {
        if is_transient(name) {
            return FlagChange::Transient;
        }
        let mut map = self.flags.lock().expect("event flags poisoned");
        match map.get_mut(name) {
            Some(current) if *current == value => FlagChange::Unchanged,
            Some(current) => {
                *current = value;
                FlagChange::Changed
            }
            None => {
                map.insert(name.to_string(), value);
                FlagChange::Changed
            }
        }
    }

    /// Original `GetEventFlag`: unknown flags read as 0.
    pub fn get(&self, name: &str) -> i32 {
        self.flags.lock().expect("event flags poisoned").get(name).copied().unwrap_or(0)
    }

    /// All flags in name order (replayed to a core that sets up).
    pub fn snapshot(&self) -> Vec<(String, i32)> {
        self.flags.lock().expect("event flags poisoned").iter().map(|(name, value)| (name.clone(), *value)).collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/event_flags.rs"]
mod tests;
