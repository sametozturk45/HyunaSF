//! Login sessions of the db service (the original `CLoginData` plus its indexes).
//!
//! A *login record* is created by `GD_AUTH_LOGIN` (the auth core hands out a login key) and is
//! looked up by `GD_LOGIN_BY_KEY` when the client reaches a game core. A record is reachable
//! through up to four indexes:
//!
//! * by login key, by login name and by account id: the *registered* indexes;
//! * the *logon* map (login name -> record): accounts currently connected through a core.
//!
//! The original freed records with raw `delete` and a `deleted` flag. Here records live in one
//! arena and are removed as soon as neither the registered indexes nor the logon map reference
//! them, which reproduces the same lifetime rules without dangling pointers.

use std::collections::HashMap;
use std::sync::Mutex;

use hyunasf_protocol::generated::tables::AccountTable;
use hyunasf_protocol::wire::FixedCString;

use crate::peer::PeerId;

pub use hyunasf_common::login::normalize_login;

/// Everything `GD_AUTH_LOGIN` stores about a fresh login key. The packet also carries billing
/// data (bill type/id, premium times); this server has no billing, so it is not kept.
#[derive(Debug, Clone)]
pub struct NewLogin {
    pub account_id: u32,
    pub login_key: u32,
    pub login: String,
    pub social_id: String,
    pub hwid: String,
    pub client_key: [u32; 4],
}

/// A login record to recreate when a core re-announces its connected accounts in `GD_SETUP`.
#[derive(Debug, Clone)]
pub struct RestoredLogin {
    pub login: NewLogin,
    pub ip: String,
}

/// Read-only copy of the fields `GD_LOGIN_BY_KEY` validates against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginSnapshot {
    pub account_id: u32,
    pub login: String,
    pub social_id: String,
    pub hwid: String,
    pub client_key: [u32; 4],
}

#[derive(Debug, Clone)]
struct LoginRecord {
    key: u32,
    client_key: [u32; 4],
    account: AccountTable,
    connected_peer: Option<PeerId>,
    ip: String,
    playing: bool,
    /// True while the record is in the registered indexes.
    registered: bool,
    last_player_id: u32,
}

type RecordId = u64;

#[derive(Default)]
struct Inner {
    records: HashMap<RecordId, LoginRecord>,
    by_key: HashMap<u32, RecordId>,
    by_login: HashMap<String, RecordId>,
    by_account_id: HashMap<u32, RecordId>,
    logon: HashMap<String, RecordId>,
    next_record_id: RecordId,
}

impl Inner {
    fn create_record(&mut self, new: &NewLogin) -> RecordId {
        let mut account = AccountTable { id: new.account_id, ..AccountTable::default() };
        account.login = FixedCString::from_text(&new.login);
        account.social_id = FixedCString::from_text(&new.social_id);
        account.hwid = FixedCString::from_text(&new.hwid);
        // The password never travels through the db: the auth core already checked it.
        account.passwd = FixedCString::from_text("TEMP");

        let record_id = self.next_record_id;
        self.next_record_id += 1;
        self.records.insert(
            record_id,
            LoginRecord {
                key: new.login_key,
                client_key: new.client_key,
                account,
                connected_peer: None,
                ip: String::new(),
                playing: false,
                registered: false,
                last_player_id: 0,
            },
        );
        record_id
    }

    /// `InsertLoginData`: index maps never overwrite an existing entry (`emplace` semantics).
    fn register(&mut self, record_id: RecordId) {
        let record = self.records.get_mut(&record_id).expect("record exists");
        record.registered = true;
        let (key, login, account_id) = (record.key, record.account.login.to_text_lossy(), record.account.id);
        self.by_key.entry(key).or_insert(record_id);
        self.by_login.entry(login).or_insert(record_id);
        self.by_account_id.entry(account_id).or_insert(record_id);
    }

    /// `DeleteLoginData`: drops the registered indexes; the record survives while it is logged on.
    fn unregister(&mut self, record_id: RecordId) {
        let Some(record) = self.records.get_mut(&record_id) else { return };
        let (key, login, account_id) = (record.key, record.account.login.to_text_lossy(), record.account.id);
        record.registered = false;
        self.by_key.remove(&key);
        self.by_login.remove(&login);
        self.by_account_id.remove(&account_id);
        if !self.logon.contains_key(&login) {
            self.records.remove(&record_id);
        }
    }

    fn release_if_unreferenced(&mut self, record_id: RecordId) {
        if self.records.get(&record_id).is_some_and(|record| !record.registered) {
            self.records.remove(&record_id);
        }
    }

    fn logon_insert(&mut self, login: &str, peer: PeerId, ip: &str) -> bool {
        if self.logon.contains_key(login) {
            return false;
        }
        let Some(&record_id) = self.by_login.get(login) else { return false };
        let record = self.records.get_mut(&record_id).expect("indexed record exists");
        record.connected_peer = Some(peer);
        record.ip = ip.to_string();
        self.logon.insert(login.to_string(), record_id);
        true
    }
}

#[derive(Default)]
pub struct LoginRegistry {
    inner: Mutex<Inner>,
}

impl LoginRegistry {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("login registry poisoned")
    }

    /// `QUERY_AUTH_LOGIN`: replaces any older record of the same login and registers the new key.
    /// Returns false when the login key is already taken by someone else.
    pub fn register_auth_login(&self, new: &NewLogin) -> bool {
        let mut inner = self.lock();
        if let Some(&existing) = inner.by_login.get(&new.login) {
            inner.unregister(existing);
        }
        if inner.by_key.contains_key(&new.login_key) {
            return false;
        }
        let record_id = inner.create_record(new);
        inner.register(record_id);
        true
    }

    pub fn find_by_key(&self, login_key: u32) -> Option<LoginSnapshot> {
        let inner = self.lock();
        let record = inner.records.get(inner.by_key.get(&login_key)?)?;
        Some(LoginSnapshot {
            account_id: record.account.id,
            login: record.account.login.to_text_lossy(),
            social_id: record.account.social_id.to_text_lossy(),
            hwid: record.account.hwid.to_text_lossy(),
            client_key: record.client_key,
        })
    }

    pub fn is_logon(&self, login: &str) -> bool {
        self.lock().logon.contains_key(login)
    }

    /// `InsertLogonAccount`: marks the account as connected through `peer`.
    /// Fails if it is already logged on or has no record.
    pub fn insert_logon(&self, login: &str, peer: PeerId, ip: &str) -> bool {
        self.lock().logon_insert(login, peer, ip)
    }

    /// Stores the full account (with its players) in the record after a successful login.
    pub fn store_account(&self, login: &str, account: AccountTable) {
        let mut inner = self.lock();
        if let Some(&record_id) = inner.by_login.get(login) {
            inner.records.get_mut(&record_id).expect("indexed record exists").account = account;
        }
    }

    /// Player ids of the account's character slots (zero slots omitted).
    pub fn player_ids_of(&self, login: &str) -> Option<Vec<u32>> {
        let inner = self.lock();
        let record = inner.records.get(inner.by_login.get(login)?)?;
        Some(record.account.players.iter().map(|player| player.id).filter(|id| *id != 0).collect())
    }

    /// `DeleteLogonAccount`: only the peer that logged the account on may log it off.
    pub fn delete_logon(&self, login: &str, peer: PeerId) -> bool {
        let mut inner = self.lock();
        let Some(&record_id) = inner.logon.get(login) else { return false };
        if inner.records[&record_id].connected_peer != Some(peer) {
            return false;
        }
        inner.records.get_mut(&record_id).expect("record exists").playing = false;
        inner.logon.remove(login);
        inner.release_if_unreferenced(record_id);
        true
    }

    /// `DeleteLoginKey` (`GD_DC`): forgets only the login key, the record stays registered by login.
    pub fn delete_login_key(&self, login: &str) {
        let mut inner = self.lock();
        let Some(&record_id) = inner.by_login.get(login) else { return };
        let key = inner.records[&record_id].key;
        inner.by_key.remove(&key);
    }

    /// `social_id` of the account registered under `login` (used to verify the delete private code).
    pub fn social_id_of(&self, login: &str) -> Option<String> {
        let inner = self.lock();
        let record_id = inner.by_login.get(login)?;
        Some(inner.records[record_id].account.social_id.to_text_lossy())
    }

    /// Account ids of the characters stored with the account's login record (empty when unknown).
    pub fn player_ids_of_account(&self, account_id: u32) -> Vec<u32> {
        let inner = self.lock();
        let Some(record_id) = inner.by_account_id.get(&account_id) else { return Vec::new() };
        inner.records[record_id].account.players.iter().map(|slot| slot.id).filter(|id| *id != 0).collect()
    }

    /// Login name of the account with `account_id`, if it has a login record.
    pub fn login_of_account(&self, account_id: u32) -> Option<String> {
        let inner = self.lock();
        let record_id = inner.by_account_id.get(&account_id)?;
        Some(inner.records[record_id].account.login.to_text_lossy())
    }

    /// Original `pkLD->SetPlay(true)` guard of the player load: fails when the account has no login
    /// record or is already playing a character.
    pub fn begin_play(&self, account_id: u32) -> bool {
        let mut inner = self.lock();
        let Some(&record_id) = inner.by_account_id.get(&account_id) else { return false };
        let record = inner.records.get_mut(&record_id).expect("indexed record exists");
        if record.playing {
            return false;
        }
        record.playing = true;
        true
    }

    /// Whether an account has this character loaded right now, in the game or on the way into it.
    pub fn is_playing(&self, player_id: u32) -> bool {
        self.lock().records.values().any(|record| record.playing && record.last_player_id == player_id)
    }

    /// Original `SetLastPlayerID`: remembers the last loaded character; returns true when it changed
    /// (the core then needs a login log entry).
    pub fn note_last_player(&self, account_id: u32, player_id: u32) -> bool {
        let mut inner = self.lock();
        let Some(&record_id) = inner.by_account_id.get(&account_id) else { return false };
        let record = inner.records.get_mut(&record_id).expect("indexed record exists");
        if record.last_player_id == player_id {
            return false;
        }
        record.last_player_id = player_id;
        true
    }

    /// `ResetLastPlayerID` (`GD_VALID_LOGOUT`): looks the record up by account id.
    pub fn reset_last_player_id(&self, account_id: u32) {
        let mut inner = self.lock();
        if let Some(&record_id) = inner.by_account_id.get(&account_id) {
            inner.records.get_mut(&record_id).expect("indexed record exists").last_player_id = 0;
        }
    }

    /// Drops every account logged on through a peer whose connection ended (`RemovePeer`).
    pub fn remove_peer_logons(&self, peer: PeerId) {
        let mut inner = self.lock();
        let logins: Vec<String> =
            inner.logon.iter().filter(|(_, record_id)| inner.records[record_id].connected_peer == Some(peer)).map(|(login, _)| login.clone()).collect();
        for login in logins {
            let record_id = inner.logon.remove(&login).expect("collected from the map");
            inner.records.get_mut(&record_id).expect("record exists").playing = false;
            inner.release_if_unreferenced(record_id);
        }
    }

    /// `GD_SETUP` login replay: recreates the record (registered indexes never overwrite existing
    /// ones) and logs it on through `peer` as playing. Returns whether the logon succeeded.
    pub fn restore_login(&self, restored: &RestoredLogin, peer: PeerId) -> bool {
        let mut inner = self.lock();
        let record_id = inner.create_record(&restored.login);
        inner.register(record_id);
        let logged_on = inner.logon_insert(&restored.login.login, peer, &restored.ip);
        if logged_on && let Some(&logon_id) = inner.logon.get(&restored.login.login) {
            inner.records.get_mut(&logon_id).expect("record exists").playing = true;
        }
        logged_on
    }

    /// Number of live records (diagnostics and tests).
    pub fn record_count(&self) -> usize {
        self.lock().records.len()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/login.rs"]
mod tests;
