//! Unit tests of `src/game/src/quest/registry.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn quests_are_numbered_from_one_and_states_are_found_both_ways() {
    let mut registry = QuestRegistry::default();
    let fishing = registry.register_quest("buy_fishrod");
    assert_eq!(fishing, 1);
    assert_eq!(registry.register_quest("buy_fishrod"), 1, "a name is registered once");
    registry.register_state(fishing, "start", START_STATE_INDEX);
    registry.register_state(fishing, "reward", 1_322_349_139);
    assert_eq!(registry.state_index(fishing, "reward"), Some(1_322_349_139));
    assert_eq!(registry.state_name(fishing, START_STATE_INDEX), Some(START_STATE_NAME));
    assert_eq!(registry.quest_index("missing"), None);
    assert_eq!(registry.quest_name(0), None, "number 0 means no quest");
}
