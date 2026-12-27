//! Is an account in the game, and may its rows be changed in the database? Pure: decided from what the db service
//! printed and when the services started.
//!
//! The db service prints `login by key accepted` when a game core presents an account's key and `logout` when the
//! account leaves (`src/db/src/handlers/login.rs`). It keeps the characters of an account that left in its cache for
//! [`CACHE_LINGER_SECONDS`]; until then a change made in the database would be overwritten.
//!
//! Whatever cannot be decided is [`Presence::Unknown`], which does not allow changes.

use std::collections::HashMap;

use hyunasf_db_service::cache::settings::DEFAULT_LOGOUT_LINGER_SECONDS;
use serde::Serialize;

use super::clock::age_text;
use super::server_log::ServerLogLine;

/// How long after a logout the db service may still write an account's rows: its own linger time and a margin for the
/// flusher's tick and the write itself.
pub const CACHE_LINGER_SECONDS: i64 = DEFAULT_LOGOUT_LINGER_SECONDS as i64 + 30;

/// The messages of the db service this module understands.
const LOGIN_MESSAGE: &str = "login by key accepted";
const LOGOUT_MESSAGE: &str = "logout";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum Presence {
    /// Connected to a game core (in the game or choosing a character). `None`: the running server lists the account, but
    /// the services' output does not say when it came.
    Online { since: Option<i64> },
    /// Left, but the db service still holds its rows for so many seconds.
    Lingering { seconds_left: i64 },
    /// Not in the game and in no cache.
    Offline,
    /// The services' output does not tell.
    Unknown,
}

impl Presence {
    /// May existing rows of the account be changed without the db service overwriting them?
    pub fn allows_changes(self) -> bool {
        self == Self::Offline
    }

    /// The presence when the running server has the account in its list of characters in the game: the list is right, the
    /// services' output may lack the line.
    pub fn listed_by_server(self) -> Self {
        if matches!(self, Self::Online { .. }) { self } else { Self::Online { since: None } }
    }

    /// Short Turkish label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Online { .. } => "Oyunda",
            Self::Lingering { .. } => "Yeni çıktı",
            Self::Offline => "Çevrimdışı",
            Self::Unknown => "Bilinmiyor",
        }
    }

    /// Why changes are refused (`None` when they are not).
    pub fn refusal(self) -> Option<String> {
        match self {
            Self::Offline => None,
            Self::Online { .. } => Some("Hesap şu an oyunda. Sunucu karakteri bellekte tuttuğu için değişiklik ezilir; oyundan çıkmasını bekle.".to_string()),
            Self::Lingering { seconds_left } => Some(format!("Hesap yeni çıktı; sunucu karakteri bir süre daha bellekte tutuyor. {} dakika sonra yeniden dene.", (seconds_left + 59) / 60)),
            Self::Unknown => Some("Hesabın oyunda olup olmadığı anlaşılamadı (sunucunun günlüğü okunamadı ya da çekirdek yeniden başladı). Yığını durdurup ya da db servisini yeniden başlatıp yeniden dene.".to_string()),
        }
    }
}

/// The last thing the db service said about an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastEvent {
    Login(i64),
    Logout(i64),
}

/// What is known about the running services.
#[derive(Debug, Clone, Default)]
pub struct PresenceBook {
    /// `None`: the db service's state or output could not be read.
    db: Option<DbServiceState>,
    /// When the running game cores started.
    core_starts: Vec<i64>,
    last_events: HashMap<String, LastEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DbServiceState {
    /// Not running: everything it held was written when it stopped.
    Stopped,
    Running {
        started_at: i64,
        /// The first line of its output that is still there: logins before it are not known.
        output_starts_at: i64,
    },
}

impl PresenceBook {
    /// The db service is not running: nobody is in a cache.
    pub fn stopped() -> Self {
        Self { db: Some(DbServiceState::Stopped), ..Self::default() }
    }

    /// Nothing is known (docker does not answer).
    pub fn unknown() -> Self {
        Self::default()
    }

    /// From the db service's output, oldest line first.
    pub fn from_output(lines: &[ServerLogLine], db_started_at: i64, core_starts: Vec<i64>) -> Self {
        let mut last_events = HashMap::new();
        for line in lines {
            let (Some(time), Some(login)) = (line.unix_time, line.field("login")) else { continue };
            if line.message.starts_with(LOGIN_MESSAGE) {
                last_events.insert(login.to_string(), LastEvent::Login(time));
            } else if line.message.starts_with(LOGOUT_MESSAGE) {
                last_events.insert(login.to_string(), LastEvent::Logout(time));
            }
        }
        let output_starts_at = lines.iter().find_map(|line| line.unix_time).unwrap_or(db_started_at);
        Self { db: Some(DbServiceState::Running { started_at: db_started_at, output_starts_at }), core_starts, last_events }
    }

    /// The presence of an account. `last_play` is when the auth core last let it in (`account.last_play`).
    pub fn presence_of(&self, login: &str, last_play: i64, now: i64) -> Presence {
        let (db_started_at, output_starts_at) = match self.db {
            None => return Presence::Unknown,
            Some(DbServiceState::Stopped) => return Presence::Offline,
            Some(DbServiceState::Running { started_at, output_starts_at }) => (started_at, output_starts_at),
        };
        let core_runs_since = |time: i64| self.core_starts.iter().any(|start| *start <= time);
        match self.last_events.get(&hyunasf_common::login::normalize_login(login)) {
            Some(LastEvent::Login(time)) if core_runs_since(*time) => Presence::Online { since: Some(*time) },
            // The core it was on is gone. A db service that started later holds nothing of it; an older one may.
            Some(LastEvent::Login(time)) if db_started_at > *time => Presence::Offline,
            Some(LastEvent::Login(_)) => Presence::Unknown,
            Some(LastEvent::Logout(time)) => {
                let seconds_left = CACHE_LINGER_SECONDS - (now - time);
                if db_started_at > *time || seconds_left <= 0 { Presence::Offline } else { Presence::Lingering { seconds_left } }
            }
            // Never mentioned: it can only be in the game when it came in before the output starts, on a core that has
            // been running since (such a core announces its accounts to a restarted db service without a line).
            None if last_play < output_starts_at && core_runs_since(last_play) => Presence::Unknown,
            None => Presence::Offline,
        }
    }

    /// The accounts that are connected right now, with the time they came in.
    pub fn online_logins(&self) -> Vec<(String, i64)> {
        let mut online: Vec<(String, i64)> = self
            .last_events
            .iter()
            .filter_map(|(login, event)| match event {
                LastEvent::Login(time) if self.core_starts.iter().any(|start| start <= time) => Some((login.clone(), *time)),
                _ => None,
            })
            .collect();
        online.sort();
        online
    }
}

/// "Oyunda (2 saat önce girdi)".
pub fn presence_text(presence: Presence, now: i64) -> String {
    match presence {
        Presence::Online { since: Some(since) } => format!("{} ({} girdi)", presence.label(), age_text(now - since)),
        Presence::Lingering { seconds_left } => format!("{} ({} sn daha bellekte)", presence.label(), seconds_left),
        Presence::Online { since: None } | Presence::Offline | Presence::Unknown => presence.label().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::server_log::LogLevel;
    use super::*;

    fn line(time: i64, message: &str) -> ServerLogLine {
        ServerLogLine { service: "db".to_string(), time: String::new(), unix_time: Some(time), level: Some(LogLevel::Info), message: message.to_string() }
    }

    fn book(lines: &[ServerLogLine], db_started_at: i64, core_starts: &[i64]) -> PresenceBook {
        PresenceBook::from_output(lines, db_started_at, core_starts.to_vec())
    }

    #[test]
    fn the_list_of_the_server_wins_over_the_output() {
        assert_eq!(Presence::Online { since: Some(5) }.listed_by_server(), Presence::Online { since: Some(5) }, "the time is kept");
        for presence in [Presence::Offline, Presence::Unknown, Presence::Lingering { seconds_left: 1 }] {
            let listed = presence.listed_by_server();
            assert!(!listed.allows_changes());
            assert_eq!(presence_text(listed, 9), "Oyunda");
        }
    }

    #[test]
    fn the_last_event_decides() {
        let lines = [line(100, "connected"), line(200, "login by key accepted login=anna account_id=1"), line(210, "login by key accepted login=bora account_id=2"), line(300, "logout login=anna")];
        let book = book(&lines, 100, &[90]);
        assert_eq!(book.presence_of("bora", 205, 5000), Presence::Online { since: Some(210) });
        assert_eq!(book.presence_of(" BORA ", 205, 5000), Presence::Online { since: Some(210) }, "logins are compared normalised");
        assert_eq!(book.presence_of("anna", 195, 310), Presence::Lingering { seconds_left: CACHE_LINGER_SECONDS - 10 });
        assert_eq!(book.presence_of("anna", 195, 300 + CACHE_LINGER_SECONDS), Presence::Offline);
        assert_eq!(book.online_logins(), [("bora".to_string(), 210)]);
    }

    #[test]
    fn a_restarted_core_ends_the_session_but_not_the_cache() {
        let lines = [line(100, "connected"), line(200, "login by key accepted login=anna")];
        // The core started after the login; the db service that heard of it still runs.
        assert_eq!(book(&lines, 100, &[500]).presence_of("anna", 190, 9000), Presence::Unknown);
        // Both restarted: nothing is left of the session.
        assert_eq!(book(&lines, 400, &[500]).presence_of("anna", 190, 9000), Presence::Offline);
        // Only the db service restarted: the core still has the player and announces it again.
        assert_eq!(book(&lines, 400, &[90]).presence_of("anna", 190, 9000), Presence::Online { since: Some(200) });
    }

    #[test]
    fn an_account_nobody_mentioned_may_have_come_in_before_the_output_starts() {
        let lines = [line(1000, "connected")];
        assert_eq!(book(&lines, 1000, &[500]).presence_of("anna", 600, 2000), Presence::Unknown);
        assert_eq!(book(&lines, 1000, &[500]).presence_of("anna", 400, 2000), Presence::Offline);
        assert_eq!(book(&lines, 1000, &[1001]).presence_of("anna", 600, 2000), Presence::Offline);
    }

    #[test]
    fn only_offline_accounts_may_be_changed() {
        assert_eq!(PresenceBook::stopped().presence_of("anna", 0, 10), Presence::Offline);
        assert_eq!(PresenceBook::unknown().presence_of("anna", 0, 10), Presence::Unknown);
        assert!(Presence::Offline.allows_changes() && Presence::Offline.refusal().is_none());
        for presence in [Presence::Unknown, Presence::Online { since: Some(0) }, Presence::Lingering { seconds_left: 61 }] {
            assert!(!presence.allows_changes() && presence.refusal().is_some());
        }
        assert!(Presence::Lingering { seconds_left: 61 }.refusal().unwrap().contains("2 dakika"));
    }
}
