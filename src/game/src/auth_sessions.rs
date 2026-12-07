//! Logins that are in use on this auth core (original `DESC_MANAGER` login name and login key maps).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// A login that passed the checks: its name and the key the client presents at the channel.
/// Dropping the ticket (the auth connection ended) frees both again.
pub struct LoginTicket {
    pub login: String,
    pub key: u32,
    sessions: Arc<AuthSessions>,
}

#[derive(Default)]
pub struct AuthSessions {
    logins: Mutex<HashSet<String>>,
    keys: Mutex<HashSet<u32>>,
}

impl AuthSessions {
    /// Is somebody logged in with this login right now?
    pub fn is_in_use(&self, login: &str) -> bool {
        self.logins.lock().expect("logins poisoned").contains(login)
    }

    /// Reserves the login and a fresh random key (1..=i32::MAX like the original); `None` when the login is taken.
    pub fn issue(self: &Arc<Self>, login: &str) -> Option<LoginTicket> {
        if !self.logins.lock().expect("logins poisoned").insert(login.to_string()) {
            return None;
        }
        let mut keys = self.keys.lock().expect("keys poisoned");
        let key = loop {
            let candidate = fastrand::u32(1..=i32::MAX as u32);
            if keys.insert(candidate) {
                break candidate;
            }
        };
        Some(LoginTicket { login: login.to_string(), key, sessions: Arc::clone(self) })
    }
}

impl Drop for LoginTicket {
    fn drop(&mut self) {
        self.sessions.logins.lock().expect("logins poisoned").remove(&self.login);
        self.sessions.keys.lock().expect("keys poisoned").remove(&self.key);
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/auth_sessions.rs"]
mod tests;
