//! Unit tests of `src/db/src/party.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn parties_are_per_channel() {
    let mut registry = PartyRegistry::default();
    registry.create(1, 10).unwrap();
    assert_eq!(registry.create(1, 10), Err(PartyError::AlreadyExists { leader: 10 }));
    registry.create(2, 10).unwrap();
    assert_eq!(registry.snapshot(1).len(), 1);
    assert!(registry.snapshot(3).is_empty());
}

#[test]
fn members_join_leave_and_change() {
    let mut registry = PartyRegistry::default();
    assert_eq!(registry.add_member(1, 10, 11), Err(PartyError::UnknownParty { leader: 10 }));
    registry.create(1, 10).unwrap();
    registry.add_member(1, 10, 11).unwrap();
    assert_eq!(registry.add_member(1, 10, 11), Err(PartyError::AlreadyMember { leader: 10, player: 11 }));

    registry.change_state(1, 10, 11, 3, true).unwrap();
    registry.set_member_level(1, 10, 11, 42).unwrap();
    assert_eq!(registry.snapshot(1)[0].members, vec![(11, PartyMember { role: 3, level: 42 })]);
    // Switching the flag off clears the role instead of storing the requested one.
    registry.change_state(1, 10, 11, 3, false).unwrap();
    assert_eq!(registry.snapshot(1)[0].members[0].1.role, 0);

    assert_eq!(registry.change_state(1, 10, 99, 1, true), Err(PartyError::NotMember { leader: 10, player: 99 }));
    registry.remove_member(1, 10, 11).unwrap();
    assert_eq!(registry.remove_member(1, 10, 11), Err(PartyError::NotMember { leader: 10, player: 11 }));
    registry.delete(1, 10).unwrap();
    assert_eq!(registry.delete(1, 10), Err(PartyError::UnknownParty { leader: 10 }));
}
