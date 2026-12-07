//! Event folder names of the compiled quest tree (`object/<npc>/<event>/`).
//!
//! Counterpart of the `m_mapEventName` table filled in the original `CQuestManager::Initialize`
//! (`game/src/questmanager.cpp`). `NPC::Set` only opens folders named here, so scripts under any other event folder are
//! never loaded. `die`, `boot` and `dnd` are behind `ENABLE_QUEST_*_EVENT` switches that this server build enables.

pub const KNOWN_EVENT_NAMES: [&str; 26] = [
    "click",
    "kill",
    "timer",
    "levelup",
    "login",
    "logout",
    "button",
    "info",
    "chat",
    "in",
    "out",
    "use",
    "server_timer",
    "enter",
    "leave",
    "letter",
    "take",
    "target",
    "party_kill",
    "unmount",
    "pick",
    "sig_use",
    "item_informer",
    "die",
    "boot",
    "dnd",
];

/// Whether the server loads scripts from an event folder named `name`.
pub fn is_known_event(name: &str) -> bool {
    KNOWN_EVENT_NAMES.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_events() {
        assert!(is_known_event("chat"));
        assert!(is_known_event("party_kill"));
        assert!(!is_known_event("dead"));
    }
}
