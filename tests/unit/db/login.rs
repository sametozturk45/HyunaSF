//! Unit tests of `src/db/src/login.rs`; compiled into that module as its `tests` child.

use super::*;

fn login(name: &str, key: u32, account_id: u32) -> NewLogin {
    NewLogin {
        account_id,
        login_key: key,
        login: name.into(),
        social_id: "1234567".into(),
        hwid: "hw".into(),
        client_key: [1, 2, 3, 4],
    }
}

#[test]
fn normalizes_like_trim_and_lower() {
    assert_eq!(normalize_login("  AdMiN \t"), "admin");
    assert_eq!(normalize_login("ÄBC"), "Äbc", "only ASCII letters are lowered");
    assert_eq!(normalize_login(&"A".repeat(40)).len(), 30);
    // Whitespace that ends up at the cut is trimmed after truncating, like the original.
    assert_eq!(normalize_login(&format!("{}   x", "B".repeat(29))), "b".repeat(29));
    // A multi-byte character straddling the limit is dropped instead of being split.
    assert_eq!(normalize_login(&format!("{}Ä", "c".repeat(29))), "c".repeat(29));
}

#[test]
fn auth_login_registers_a_key_once() {
    let registry = LoginRegistry::default();
    assert!(registry.register_auth_login(&login("admin", 77, 1)));
    assert!(!registry.register_auth_login(&login("other", 77, 2)), "key already in use by another login");
    assert_eq!(registry.find_by_key(77).unwrap().login, "admin");
    assert!(registry.find_by_key(78).is_none());
}

#[test]
fn a_second_auth_login_of_the_same_account_replaces_the_first() {
    let registry = LoginRegistry::default();
    registry.register_auth_login(&login("admin", 1, 1));
    assert!(registry.register_auth_login(&login("admin", 2, 1)));
    assert!(registry.find_by_key(1).is_none(), "old key is gone");
    assert!(registry.find_by_key(2).is_some());
    assert_eq!(registry.record_count(), 1);
}

#[test]
fn logon_is_exclusive_and_peer_bound() {
    let registry = LoginRegistry::default();
    registry.register_auth_login(&login("admin", 1, 1));
    assert!(!registry.insert_logon("ghost", 5, "1.1.1.1"), "no record, no logon");
    assert!(registry.insert_logon("admin", 5, "1.1.1.1"));
    assert!(registry.is_logon("admin"));
    assert!(!registry.insert_logon("admin", 6, "2.2.2.2"), "already logged on");
    assert!(!registry.delete_logon("admin", 6), "another peer cannot log it off");
    assert!(registry.delete_logon("admin", 5));
    assert!(!registry.is_logon("admin"));
}

#[test]
fn a_replaced_record_lives_on_while_logged_on_and_dies_at_logoff() {
    let registry = LoginRegistry::default();
    registry.register_auth_login(&login("admin", 1, 1));
    registry.insert_logon("admin", 5, "1.1.1.1");
    // A new auth login unregisters the old record, but it is still logged on.
    registry.register_auth_login(&login("admin", 2, 1));
    assert_eq!(registry.record_count(), 2);
    assert!(registry.delete_logon("admin", 5));
    assert_eq!(registry.record_count(), 1, "the unregistered record is freed once it logs off");
}

#[test]
fn dc_only_forgets_the_key() {
    let registry = LoginRegistry::default();
    registry.register_auth_login(&login("admin", 1, 1));
    registry.delete_login_key("admin");
    assert!(registry.find_by_key(1).is_none());
    assert!(registry.insert_logon("admin", 5, "1.1.1.1"), "still known by login");
}

#[test]
fn peer_disconnect_logs_off_all_its_accounts() {
    let registry = LoginRegistry::default();
    for (name, key, id) in [("a", 1, 1), ("b", 2, 2), ("c", 3, 3)] {
        registry.register_auth_login(&login(name, key, id));
    }
    registry.insert_logon("a", 5, "x");
    registry.insert_logon("b", 5, "x");
    registry.insert_logon("c", 6, "x");
    registry.remove_peer_logons(5);
    assert!(!registry.is_logon("a") && !registry.is_logon("b"));
    assert!(registry.is_logon("c"));
    // Registered records survive: the clients can come back with their login keys.
    assert!(registry.find_by_key(1).is_some());
}

#[test]
fn setup_replay_restores_logon_and_reuses_an_existing_registration() {
    let registry = LoginRegistry::default();
    let restored = RestoredLogin { login: login("admin", 9, 1), ip: "9.9.9.9".into() };
    assert!(registry.restore_login(&restored, 3));
    assert!(registry.is_logon("admin"));
    assert!(registry.find_by_key(9).is_some());

    // The same core reconnects after a restart: peer 3 vanished, peer 4 replays the account.
    registry.remove_peer_logons(3);
    assert!(registry.restore_login(&restored, 4));
    assert!(registry.is_logon("admin"));
}

#[test]
fn player_ids_skip_empty_slots() {
    let registry = LoginRegistry::default();
    registry.register_auth_login(&login("admin", 1, 1));
    let mut account = AccountTable { id: 1, ..AccountTable::default() };
    account.login = FixedCString::from_text("admin");
    account.players[0].id = 11;
    account.players[2].id = 13;
    registry.store_account("admin", account);
    assert_eq!(registry.player_ids_of("admin"), Some(vec![11, 13]));
    assert_eq!(registry.player_ids_of("nobody"), None);
}

#[test]
fn a_character_is_playing_from_its_load_until_its_account_leaves() {
    let registry = LoginRegistry::default();
    registry.register_auth_login(&login("admin", 1, 1));
    let mut account = AccountTable { id: 1, ..AccountTable::default() };
    account.login = FixedCString::from_text("admin");
    registry.store_account("admin", account);
    assert!(registry.insert_logon("admin", 3, "192.0.2.7"));
    assert!(!registry.is_playing(11), "the account is still choosing");
    assert!(registry.begin_play(1));
    registry.note_last_player(1, 11);
    assert!(registry.is_playing(11));
    assert!(!registry.is_playing(12));
    assert!(registry.delete_logon("admin", 3));
    assert!(!registry.is_playing(11));
}
