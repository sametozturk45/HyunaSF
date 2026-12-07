//! Unit tests of `src/game/src/quest/player_quests.rs`; compiled into that module as its `tests` child.

use super::*;

fn row(quest: &str, flag: &str, value: i32) -> QuestTable {
    QuestTable { pid: 1, name: FixedCString::from_text(quest), state: FixedCString::from_text(flag), value }
}

#[test]
fn loading_builds_the_started_quests_and_nothing_is_unsaved_afterwards() {
    let mut quests = PlayerQuests::default();
    quests.load(&[row("fisher", "__status", 7), row("fisher", "count", 3)]);
    assert!(quests.is_loaded());
    assert_eq!(quests.quest_state("fisher"), Some(7));
    assert_eq!(quests.flag("fisher.count"), 3);
    assert!(quests.take_unsaved_rows(1).is_empty());
}

#[test]
fn only_what_changed_is_saved_and_zero_deletes() {
    let mut quests = PlayerQuests::default();
    quests.load(&[row("a", "x", 1)]);
    quests.set_flag("a.x", 1);
    assert!(quests.take_unsaved_rows(1).is_empty(), "the same value is not a change");
    quests.set_flag("a.y", 5);
    quests.set_flag("a.x", 0);
    let rows = quests.take_unsaved_rows(9);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|saved| saved.state.to_text_lossy() == "y" && saved.value == 5 && saved.pid == 9));
    assert!(rows.iter().any(|saved| saved.state.to_text_lossy() == "x" && saved.value == 0));
    assert!(quests.take_unsaved_rows(9).is_empty());
    assert_eq!(quests.flag("a.x"), 0);
}

#[test]
fn a_quest_in_the_start_state_is_started_in_memory_but_not_stored() {
    let mut quests = PlayerQuests::default();
    quests.set_quest_state("a", 12);
    quests.set_quest_state("a", 0);
    assert_eq!(quests.quest_state("a"), Some(0));
    assert_eq!(quests.flag("a.__status"), 0);
    quests.clear_quest("a");
    assert_eq!(quests.quest_state("a"), Some(0));
}

#[test]
fn clearing_everything_deletes_all_flags_and_starts_no_quest() {
    let mut quests = PlayerQuests::default();
    quests.load(&[row("a", "__status", 7), row("b", "x", 2)]);
    quests.clear_all();
    assert_eq!(quests.started_quests().count(), 0);
    let rows = quests.take_unsaved_rows(1);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|saved| saved.value == 0), "the db service deletes rows saved with value 0");
}

#[test]
fn clearing_a_quest_deletes_its_flags_only() {
    let mut quests = PlayerQuests::default();
    quests.set_quest_state("a", 4);
    quests.set_flag("a.count", 2);
    quests.set_flag("ab.count", 2);
    quests.clear_quest("a");
    assert_eq!(quests.flag("a.count"), 0);
    assert_eq!(quests.flag("ab.count"), 2, "another quest with the same prefix stays");
    assert_eq!(quests.quest_state("a"), Some(0));
}
