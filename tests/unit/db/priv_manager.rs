//! Unit tests of `src/db/src/priv_manager.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn guild_priv_expires_and_the_newest_grant_wins() {
    let mut privs = PrivManager::default();
    privs.add_guild(7, 1, 50, 100, 1000).unwrap();
    privs.add_guild(7, 1, 80, 300, 1010).unwrap(); // replaces the first one
    assert!(privs.expire(1100).is_empty(), "the superseded grant expires silently");
    assert_eq!(privs.expire(1310), vec![PrivChange::Guild { guild_id: 7, kind: 1, value: 0, end_time: 0 }]);
    assert!(privs.active().is_empty());
}

#[test]
fn empire_priv_clamps_negative_durations_and_supersedes() {
    let mut privs = PrivManager::default();
    let change = privs.add_empire(2, 3, 10, -50, 500).unwrap();
    assert_eq!(change, PrivChange::Empire { empire: 2, kind: 3, value: 10, end_time: 500 });
    privs.add_empire(2, 3, 25, 60, 500).unwrap();
    assert!(privs.expire(500).is_empty(), "the clamped first grant was superseded");
    assert_eq!(privs.expire(560).len(), 1);
    assert!(privs.add_empire(9, 1, 1, 1, 0).is_none(), "empire out of range");
    assert!(privs.add_empire(0, 9, 1, 1, 0).is_none(), "type out of range");
}

#[test]
fn character_priv_rules() {
    let mut privs = PrivManager::default();
    assert!(privs.add_character(5, 1, 0, 0).is_none(), "value 0 is ignored");
    assert!(privs.add_character(5, 1, 30, 0).is_some());
    assert!(privs.add_character(5, 1, 99, 0).is_none(), "one priv per type and character");
    assert!(privs.add_character(5, 2, -20, 0).is_some());
    assert!(privs.expire(CHARACTER_BAD_PRIV_SECONDS).iter().eq([PrivChange::Character { player_id: 5, kind: 2, value: 0 }].iter()));
    assert_eq!(privs.expire(CHARACTER_GOOD_PRIV_SECONDS).len(), 1);
    assert!(privs.add_character(5, 1, 99, CHARACTER_GOOD_PRIV_SECONDS).is_some(), "possible again after expiry");
}

#[test]
fn zero_valued_guild_grants_are_never_announced_as_removed() {
    let mut privs = PrivManager::default();
    privs.add_guild(3, 2, 0, 10, 0).unwrap();
    assert!(privs.expire(100).is_empty());
    assert_eq!(privs.active(), vec![PrivChange::Guild { guild_id: 3, kind: 2, value: 0, end_time: 10 }]);
}

#[test]
fn active_lists_everything_except_type_zero() {
    let mut privs = PrivManager::default();
    privs.add_empire(1, 0, 5, 10, 0).unwrap(); // type 0 is stored but not replayed
    privs.add_empire(1, 1, 5, 10, 0).unwrap();
    privs.add_guild(4, 2, 6, 10, 0).unwrap();
    privs.add_character(9, 3, 7, 0).unwrap();
    assert_eq!(privs.active().len(), 3);
}
