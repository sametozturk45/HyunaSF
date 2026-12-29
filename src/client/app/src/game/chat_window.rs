//! What the chat window shows and what a typed line means (pure): the ways of talking and their marks, the colors of
//! the lines, and how the newest lines fade while nobody types.
//!
//! This is the old client's `uichat.py` (`ChatLine`, `ChatInputSet`, `ChatWindow`), its colors (`colorinfo.py`) and the
//! line timing of `PythonChat.cpp`; `screens/chat_screen.rs` puts it into the parts of a theme.
//!
//! Different from the old client: a line that five newer ones pushed out fades like one that got old, but where it
//! stands in the list (the old client's do, too); the shade behind the lines changes its height at once instead of
//! gliding, and the uppermost lines of the open window are not dimmed.

use hyunasf_protocol::generated::constants::{CHAT_TYPE_BIG_NOTICE, CHAT_TYPE_COMMAND, CHAT_TYPE_GUILD, CHAT_TYPE_INFO, CHAT_TYPE_NOTICE, CHAT_TYPE_PARTY, CHAT_TYPE_SHOUT, CHAT_TYPE_TALKING, CHAT_TYPE_WHISPER};

use super::world_state::ChatLine;

/// Longest line that can be typed, its mark included (`chatLine.SetUserMax`).
pub const MAXIMUM_TYPED_LENGTH: usize = 76;
/// The command that whispers from the chat line. The client keeps it to itself; the old client has none like it.
const WHISPER_COMMAND: &str = "/w";
/// How long the player has to wait between two shouts, in seconds.
pub const SECONDS_BETWEEN_SHOUTS: f64 = 15.0;
/// While nobody types, this many of the newest lines are shown (`c_iMaxLineCount`), each for this many seconds before it
/// begins to fade (`c_fStartDisappearingTime`).
const RECENT_LINE_COUNT: usize = 5;
const SECONDS_BEFORE_FADING: f64 = 5.0;
/// A fading line keeps this share of its opacity every frame of the old client's 60 a second, and is gone at the least
/// opacity (`UpdateViewMode`).
const OPACITY_KEPT_PER_FRAME: f64 = 0.9;
const FRAMES_PER_SECOND: f64 = 60.0;
const LEAST_OPACITY: f64 = 0.1;

/// Whom a typed line is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChatMode {
    /// Those around the character.
    #[default]
    Normal,
    Party,
    Guild,
    /// The whole map.
    Shout,
}

impl ChatMode {
    const ALL: [Self; 4] = [Self::Normal, Self::Party, Self::Guild, Self::Shout];

    /// The mark a line for these listeners starts with; it is not sent.
    pub fn mark(self) -> Option<char> {
        match self {
            Self::Normal => None,
            Self::Party => Some('#'),
            Self::Guild => Some('%'),
            Self::Shout => Some('!'),
        }
    }

    /// What the input line starts with in this mode.
    pub fn starting_text(self) -> String {
        self.mark().map(String::from).unwrap_or_default()
    }

    /// The mode the mode button goes on to.
    pub fn next(self) -> Self {
        match self {
            Self::Normal => Self::Party,
            Self::Party => Self::Guild,
            Self::Guild => Self::Shout,
            Self::Shout => Self::Normal,
        }
    }

    /// The key of the mode's name in the interface texts.
    pub fn name_key(self) -> &'static str {
        match self {
            Self::Normal => "CHAT_NORMAL",
            Self::Party => "CHAT_PARTY",
            Self::Guild => "CHAT_GUILD",
            Self::Shout => "CHAT_SHOUT",
        }
    }

    /// The chat kind the server is told (`CHAT_TYPE_*`).
    pub fn chat_kind(self) -> u8 {
        let kind = match self {
            Self::Normal => CHAT_TYPE_TALKING,
            Self::Party => CHAT_TYPE_PARTY,
            Self::Guild => CHAT_TYPE_GUILD,
            Self::Shout => CHAT_TYPE_SHOUT,
        };
        kind as u8
    }
}

/// What the Enter key does with a typed line (`ChatLine.OnIMEReturn`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedLine {
    /// There is nothing to say (blank, or a mark alone): the window closes.
    Nothing,
    Say { mode: ChatMode, text: String },
    /// `/w name text`: the text is for the player `name` alone; without a text the player wants to talk to it.
    Whisper { name: String, text: Option<String> },
}

impl TypedLine {
    /// Reads what follows [`WHISPER_COMMAND`]; without a name the window that asks for one is meant (an empty name).
    fn read_whisper(arguments: &str) -> Self {
        let (name, text) = arguments.trim().split_once(char::is_whitespace).unwrap_or((arguments.trim(), ""));
        Self::Whisper { name: name.to_owned(), text: Some(text.trim()).filter(|text| !text.is_empty()).map(str::to_owned) }
    }

    /// Reads a typed line. Its first letter decides whom it is for, whatever the mode button says.
    pub fn read(typed: &str) -> Self {
        if let Some(arguments) = typed.strip_prefix(WHISPER_COMMAND).filter(|arguments| arguments.is_empty() || arguments.starts_with(char::is_whitespace)) {
            return Self::read_whisper(arguments);
        }
        let marked = ChatMode::ALL.into_iter().find_map(|mode| Some((mode, typed.strip_prefix(mode.mark()?)?)));
        let (mode, text) = marked.unwrap_or((ChatMode::Normal, typed));
        if text.trim().is_empty() { Self::Nothing } else { Self::Say { mode, text: text.to_owned() } }
    }
}

/// The color of a chat line of the kind `kind` (`CHAT_TYPE_*`): red, green, blue.
pub fn line_color(kind: u8) -> [u8; 3] {
    match u32::from(kind) {
        CHAT_TYPE_INFO => [255, 200, 200],
        CHAT_TYPE_NOTICE => [255, 230, 186],
        CHAT_TYPE_PARTY => [0, 255, 228],
        CHAT_TYPE_GUILD => [253, 255, 124],
        CHAT_TYPE_COMMAND | CHAT_TYPE_SHOUT | CHAT_TYPE_BIG_NOTICE => [167, 255, 212],
        CHAT_TYPE_WHISPER => [74, 225, 74],
        _ => [255, 255, 255],
    }
}

/// How opaque a line is that has been fading for `seconds`; `None` once it is gone.
fn fading_opacity(seconds: f64) -> Option<f64> {
    let opacity = OPACITY_KEPT_PER_FRAME.powf(seconds.max(0.0) * FRAMES_PER_SECOND);
    (opacity > LEAST_OPACITY).then_some(opacity)
}

/// The lines shown over the world at `now` while nobody types, newest first, each with its opacity (0 to 255).
/// `newest_first` gives the chat's lines from the newest back.
pub fn recent_lines<'lines>(newest_first: impl Iterator<Item = &'lines ChatLine> + Clone, now: f64) -> Vec<(&'lines ChatLine, u8)> {
    // A line starts to fade when it is old, or when the line that many places after it arrived.
    let pushed_out_at = std::iter::repeat_n(f64::INFINITY, RECENT_LINE_COUNT).chain(newest_first.clone().map(|line| line.received_at));
    newest_first.zip(pushed_out_at).map_while(|(line, pushed_out_at)| {
        let fades_from = (line.received_at + SECONDS_BEFORE_FADING).min(pushed_out_at);
        // Every older line has been fading for longer: the first one that is gone ends the list.
        fading_opacity(now - fades_from).map(|opacity| (line, (opacity * f64::from(u8::MAX)).round() as u8))
    }).collect()
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/chat_window.rs"]
mod tests;
