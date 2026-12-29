//! What this connection tells the db service about its character: the events for the log database
//! ([`crate::event_log`]) and that the character is in the game ([`PresenceChange`]). Reporting never waits: the frames
//! go into the queue of the link like every other one.

use bytes::Bytes;
use hyunasf_common::game_text;
use hyunasf_protocol::game_events::{CharacterPresence, ChatRecord, ChatRecordKind, GameEventKind, LogRecord, PresenceChange, headers};
use hyunasf_protocol::message_codec::MessageCodec;
use tokio::io::{AsyncRead, AsyncWrite};

use super::ClientConnection;
use crate::event_log::{self, EventDraft, Holdings, HoldingsChange, unix_milliseconds};

/// What is remembered for the reports.
#[derive(Default)]
pub(super) struct Reporting {
    /// The db service asked for a login entry: the character was not just changing maps (original `NEED_LOGIN_LOG`).
    is_login_due: bool,
    /// When the character entered the game on this connection.
    entered_at: Option<tokio::time::Instant>,
    /// The level and the map that were reported last.
    presence: Option<(u8, i32)>,
}

impl<S: AsyncRead + AsyncWrite + Unpin> ClientConnection<S> {
    fn send_log(&self, records: Vec<LogRecord>) {
        if !records.is_empty() {
            self.db.send(headers::GAME_TO_DB_LOG, Bytes::from(records.to_message_bytes()));
        }
    }

    fn event_subject(&self) -> Option<hyunasf_protocol::game_events::EventSubject> {
        let character = self.character.as_ref()?;
        let (x, y, _) = character.position();
        Some(event_log::subject_of(character, self.account.as_ref().map_or(0, |account| account.id), &self.peer_ip, self.context.regions.map_index_at(x, y)))
    }

    /// Reports what happened to the character just now.
    pub(super) fn record(&self, drafts: impl IntoIterator<Item = EventDraft>) {
        self.record_at(unix_milliseconds(), drafts);
    }

    /// Reports what happened to the character at a time that others report too.
    pub(super) fn record_at(&self, happened_at_ms: i64, drafts: impl IntoIterator<Item = EventDraft>) {
        let mut drafts = drafts.into_iter().peekable();
        if drafts.peek().is_none() {
            return;
        }
        let Some(subject) = self.event_subject() else { return };
        self.send_log(drafts.map(|draft| LogRecord::Event { event: draft.happened(happened_at_ms, subject.clone()) }).collect());
    }

    /// Reports a line the character said (the bytes of the client).
    pub(super) fn record_speech(&self, message: &[u8]) {
        let Some(subject) = self.event_subject() else { return };
        let message = game_text::decode(message);
        if !message.trim().is_empty() {
            self.send_log(vec![LogRecord::Chat { chat: ChatRecord { happened_at_ms: unix_milliseconds(), kind: ChatRecordKind::Talk, subject, message } }]);
        }
    }

    /// What the character owns now, to compare with later.
    pub(super) fn holdings(&self) -> Option<Holdings> {
        self.character.as_ref().map(Holdings::of)
    }

    /// What came and went since `before`.
    pub(super) fn change_since(&self, before: Option<&Holdings>) -> HoldingsChange {
        before.zip(self.holdings()).map(|(before, after)| before.change_to(&after)).unwrap_or_default()
    }

    /// `DG_NEED_LOGIN_LOG`: this is a login, not a return from another map. It may come before or after the character
    /// entered the game.
    pub(super) fn on_login_log_asked(&mut self) {
        self.reporting.is_login_due = true;
        self.record_due_login();
    }

    fn record_due_login(&mut self) {
        if self.reporting.is_login_due && self.reporting.entered_at.is_some() {
            self.reporting.is_login_due = false;
            self.record([EventDraft::new(GameEventKind::Login)]);
        }
    }

    pub(super) fn report_entered(&mut self) {
        self.reporting.entered_at = Some(tokio::time::Instant::now());
        self.record_due_login();
        self.report_presence();
    }

    /// Tells where the character is and its level, when one of them is new.
    pub(super) fn report_presence(&mut self) {
        let (Some(character), true) = (&self.character, self.reporting.entered_at.is_some()) else { return };
        let (x, y, _) = character.position();
        let current = (character.level_value(), self.context.regions.map_index_at(x, y));
        if self.reporting.presence == Some(current) {
            return;
        }
        let account = self.account.as_ref();
        let presence = CharacterPresence {
            player_id: character.player_id(),
            character_name: game_text::decode(character.table().name.as_bytes()),
            account_id: account.map_or(0, |account| account.id),
            account_name: account.map_or_else(String::new, |account| account.login.to_text_lossy()),
            level: current.0,
            map_index: current.1,
        };
        self.reporting.presence = Some(current);
        self.db.send(headers::GAME_TO_DB_PRESENCE, Bytes::from(PresenceChange::InGame { character: presence }.to_message_bytes()));
    }

    /// The character leaves this connection. Called when everything it had to store was sent: from here on the db
    /// service may change the stored character. `is_changing_maps`: it comes back at once, this is no logout.
    pub(super) fn report_left(&mut self, is_changing_maps: bool) {
        let Some(character) = &self.character else { return };
        let player_id = character.player_id();
        let reporting = std::mem::take(&mut self.reporting);
        if let Some(entered_at) = reporting.entered_at.filter(|_| !is_changing_maps) {
            self.record([EventDraft::new(GameEventKind::Logout).detail(format!("{} s", entered_at.elapsed().as_secs()))]);
        }
        if reporting.presence.is_some() {
            self.db.send(headers::GAME_TO_DB_PRESENCE, Bytes::from(PresenceChange::Left { player_id }.to_message_bytes()));
        }
    }
}
