//! Unit tests of `src/game/src/quest/events.rs`; compiled into that module as its `tests` child.

use super::*;
use std::collections::HashSet;

#[test]
fn every_event_has_its_own_directory_name() {
    let names: HashSet<&str> = QuestEvent::ALL.iter().map(|event| event.directory_name()).collect();
    assert_eq!(names.len(), QuestEvent::ALL.len());
}
