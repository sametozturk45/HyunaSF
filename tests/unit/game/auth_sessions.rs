//! Unit tests of `src/game/src/auth_sessions.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_login_is_exclusive_until_its_ticket_is_dropped() {
    let sessions = Arc::new(AuthSessions::default());
    let ticket = sessions.issue("player").expect("first login");
    assert!((1..=i32::MAX as u32).contains(&ticket.key));
    assert!(sessions.is_in_use("player"));
    assert!(sessions.issue("player").is_none());
    assert!(sessions.issue("other").is_some());
    drop(ticket);
    assert!(!sessions.is_in_use("player"));
    assert!(sessions.issue("player").is_some());
}
