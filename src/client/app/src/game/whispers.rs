//! The whispers of the played character (pure): one conversation for every other player, which of them have an open
//! window and which wait as a letter at the edge of the screen, and what a line of a conversation looks like.
//!
//! This is what the old client keeps in `CPythonChat`'s whisper map and in `interfacemodule.py` (`whisperDialogDict`,
//! `whisperButtonList`, `RecvWhisper`, `MinimizeWhisperDialog`, `CloseWhisperDialog`); `screens/whisper_windows.rs` puts it
//! into the parts of a theme.
//!
//! Nothing of it is written anywhere: whispers are recorded neither by the server nor here (decision of the project
//! owner, 2026-12-28). They are gone with the session, or with the closing of their window.
//!
//! Different from the old client: a refusal does not announce in the chat that its addressee sent a message, a
//! conversation keeps only its newest [`MAXIMUM_LINE_COUNT`] lines, and the client stops before the server closes the
//! connection for whispering too fast ([`WhisperPace`]).

use std::collections::{HashSet, VecDeque};

/// The most lines a conversation keeps; older ones go.
pub const MAXIMUM_LINE_COUNT: usize = 200;
/// Longest name a character can have (the name field of the packet without its end, `CHARACTER_NAME_MAX_LEN`).
pub const MAXIMUM_NAME_LENGTH: usize = 24;
/// The most characters of one whisper, however large the window is.
const MAXIMUM_TEXT_LENGTH: usize = 230;
/// The server closes the connection at the tenth whisper within five seconds. One less is let through, and the time is
/// taken a little longer: the whispers may arrive closer together than they were sent.
const WHISPERS_PER_PACE: usize = 9;
const PACE_SECONDS: f64 = 6.0;

/// Who speaks in a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Voice {
    /// One of the two players.
    Player,
    GameMaster,
    /// The game itself: why a whisper did not arrive.
    System,
}

impl Voice {
    /// The color of the line: red, green, blue (`CPythonChat::CWhisper::AppendChat`).
    pub fn color(self) -> [u8; 3] {
        match self {
            Self::Player => [255, 255, 255],
            Self::GameMaster => [255, 161, 0],
            Self::System => [255, 200, 200],
        }
    }
}

/// One line of a conversation, as it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhisperLine {
    pub voice: Voice,
    pub text: String,
}

impl WhisperLine {
    /// What the player `name` said.
    pub fn said(voice: Voice, name: &str, text: &str) -> Self {
        Self { voice, text: format!("{name} : {}", without_markup(text)) }
    }

    /// What the game itself says.
    pub fn system(text: impl Into<String>) -> Self {
        Self { voice: Voice::System, text: text.into() }
    }
}

/// `text` without the markup the old client colors texts and links items with (`|cffffffff`, `|H...|h[name]|h`, `|r`):
/// what is meant to be read stays. `||` is a written bar.
pub fn without_markup(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(bar) = rest.find('|') {
        plain.push_str(&rest[..bar]);
        let tag = &rest[bar + 1..];
        rest = match tag.as_bytes().first() {
            Some(b'|') => {
                plain.push('|');
                &tag[1..]
            }
            Some(b'c') => {
                let has_color = tag.get(1..=COLOR_DIGITS).is_some_and(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()));
                &tag[if has_color { 1 + COLOR_DIGITS } else { 1 }..]
            }
            Some(b'r' | b'h') => &tag[1..],
            // The head of a link reaches to the mark its name starts behind.
            Some(b'H') => tag.find("|h").map_or("", |head_end| &tag[head_end + 2..]),
            _ => {
                plain.push('|');
                tag
            }
        };
    }
    plain.push_str(rest);
    plain
}

/// Digits of a color in the markup: opacity, red, green, blue.
const COLOR_DIGITS: usize = 8;

/// Whether a character can have this name: letters of the ASCII and digits, and the marks around the rank in a game
/// master's name. The server is not asked about any other.
pub fn is_possible_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAXIMUM_NAME_LENGTH && name.bytes().all(|byte| byte.is_ascii_graphic())
}

/// How many characters may be typed in a window this wide (theme pixels), as the old client reckons it: what its three
/// lines hold (`SetWhisperDialogSize`).
pub fn typed_length_limit(window_width: f32) -> usize {
    let letters_per_line = ((window_width - 90.0) / 6.0).max(0.0) as usize;
    (letters_per_line * 3).saturating_sub(6).clamp(1, MAXIMUM_TEXT_LENGTH)
}

/// Counts the whispers sent, so that the server never has a reason to close the connection.
#[derive(Debug, Default)]
pub struct WhisperPace {
    sent_at: VecDeque<f64>,
}

impl WhisperPace {
    /// Whether another whisper may be sent at `now`; it counts as sent then.
    pub fn allows(&mut self, now: f64) -> bool {
        while self.sent_at.front().is_some_and(|sent_at| now - sent_at >= PACE_SECONDS) {
            self.sent_at.pop_front();
        }
        if self.sent_at.len() >= WHISPERS_PER_PACE {
            return false;
        }
        self.sent_at.push_back(now);
        true
    }
}

/// The talk with one other player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub partner_name: String,
    pub is_with_game_master: bool,
    /// Oldest first.
    pub lines: VecDeque<WhisperLine>,
    /// It has a window; otherwise it waits as a letter.
    pub is_open: bool,
    /// Something came since the window was last open.
    pub is_unread: bool,
}

/// Every conversation of the played character.
#[derive(Debug, Default)]
pub struct Whispers {
    /// The ones that became a letter last come first.
    conversations: Vec<Conversation>,
    /// The names that once spoke as a game master, in lower case; they stay marked when their conversation was closed.
    game_master_names: HashSet<String>,
}

impl Whispers {
    fn position(&self, name: &str) -> Option<usize> {
        self.conversations.iter().position(|conversation| conversation.partner_name.eq_ignore_ascii_case(name))
    }

    /// The conversation with `name`; the case of the letters does not matter, as for the server.
    pub fn conversation(&self, name: &str) -> Option<&Conversation> {
        self.position(name).map(|position| &self.conversations[position])
    }

    fn conversation_with(&mut self, name: &str) -> &mut Conversation {
        let position = self.position(name).unwrap_or_else(|| {
            let is_with_game_master = self.game_master_names.contains(&name.to_ascii_lowercase());
            self.conversations.insert(0, Conversation { partner_name: name.to_owned(), is_with_game_master, lines: VecDeque::new(), is_open: false, is_unread: false });
            0
        });
        &mut self.conversations[position]
    }

    /// The conversations without a window, the newest letter first.
    pub fn letters(&self) -> impl Iterator<Item = &Conversation> {
        self.conversations.iter().filter(|conversation| !conversation.is_open)
    }

    /// Something came from `name`, or about the whisper to it. Returns whether a letter came for it that was not there
    /// before.
    pub fn receive(&mut self, name: &str, line: WhisperLine) -> bool {
        let is_new = self.position(name).is_none();
        if line.voice == Voice::GameMaster {
            self.game_master_names.insert(name.to_ascii_lowercase());
        }
        let is_system_line = line.voice == Voice::System;
        let conversation = self.conversation_with(name);
        // Who speaks writes its own name right; a refusal repeats what the player typed.
        if !is_system_line {
            conversation.partner_name = name.to_owned();
        }
        conversation.is_with_game_master |= line.voice == Voice::GameMaster;
        conversation.is_unread |= !conversation.is_open;
        conversation.append(line);
        is_new
    }

    /// Adds a line to the conversation with `name` that the player itself caused: it is no news.
    pub fn add_line(&mut self, name: &str, line: WhisperLine) {
        self.conversation_with(name).append(line);
    }

    /// The conversation with `name` has a window from now on; it begins with that if there was none.
    pub fn open(&mut self, name: &str) -> &Conversation {
        let conversation = self.conversation_with(name);
        (conversation.is_open, conversation.is_unread) = (true, false);
        conversation
    }

    /// The window of the conversation with `name` becomes a letter; its lines stay.
    pub fn minimize(&mut self, name: &str) {
        if let Some(position) = self.position(name) {
            let mut conversation = self.conversations.remove(position);
            conversation.is_open = false;
            self.conversations.insert(0, conversation);
        }
    }

    /// The conversation with `name` is over: its lines are forgotten.
    pub fn close(&mut self, name: &str) {
        self.conversations.retain(|conversation| !conversation.partner_name.eq_ignore_ascii_case(name));
    }

    /// Forgets everything (another character is played).
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

impl Conversation {
    fn append(&mut self, line: WhisperLine) {
        if self.lines.len() == MAXIMUM_LINE_COUNT {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/whispers.rs"]
mod tests;
