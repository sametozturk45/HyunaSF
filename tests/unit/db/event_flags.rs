//! Unit tests of `src/db/src/event_flags.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn set_reports_what_changed() {
    let flags = EventFlagRegistry::default();
    assert_eq!(flags.set("exp_event", 5), FlagChange::Changed);
    assert_eq!(flags.set("exp_event", 5), FlagChange::Unchanged);
    assert_eq!(flags.set("exp_event", 0), FlagChange::Changed);
    assert_eq!(flags.get("exp_event"), 0);
    assert_eq!(flags.get("missing"), 0);
}

#[test]
fn transient_flags_are_never_stored() {
    let flags = EventFlagRegistry::default();
    for name in ["boss_track_1", "achievement_reload", "worldboss_spawn"] {
        assert_eq!(flags.set(name, 1), FlagChange::Transient, "{name}");
    }
    assert!(flags.snapshot().is_empty());
}

#[test]
fn load_keeps_the_first_row_and_snapshot_is_ordered() {
    let flags = EventFlagRegistry::default();
    flags.load([("b".to_string(), 2), ("a".to_string(), 1), ("b".to_string(), 9)]);
    assert_eq!(flags.snapshot(), vec![("a".to_string(), 1), ("b".to_string(), 2)]);
}
