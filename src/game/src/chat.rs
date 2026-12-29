//! Chat messages and the chat commands that leave the game (original `CInputMain::Chat`, `interpret_command`,
//! `do_cmd`, `timed_event`).
//!
//! Pure logic only: what a text means and what a countdown does. The connection performs the effects.
//!
//! What players say is passed on as the bytes they sent, like the original did: the old client writes Turkish
//! letters in windows-1254, and decoding them as UTF-8 here turned every such letter into a replacement character
//! for everybody (fixed 2026-12-18). Only commands are read as text.

use hyunasf_protocol::generated::game_to_client::Chat;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::{FixedCString, WireCodec};

/// Chat kinds (original `CHAT_TYPE_*`, the `kind` byte of the chat packets).
pub const CHAT_TYPE_TALKING: u8 = 0;
pub const CHAT_TYPE_INFO: u8 = 1;
pub const CHAT_TYPE_NOTICE: u8 = 2;
pub const CHAT_TYPE_PARTY: u8 = 3;
pub const CHAT_TYPE_COMMAND: u8 = 5;
pub const CHAT_TYPE_BIG_NOTICE: u8 = 8;

/// Seconds between the command and the actual exit (original `do_cmd`: 3 seconds, 10 while fighting).
pub const EXIT_DELAY_SECONDS: u8 = 3;

/// Locale strings the client expands itself (`[LS;<id>;<argument>]`); the original sent exactly these.
const LOCALE_EXIT_CANCELLED: &str = "[LS;511]";
const LOCALE_LOGGING_OUT: &str = "[LS;512]";
const LOCALE_QUITTING: &str = "[LS;513]";
const LOCALE_RETURNING_TO_SELECT: &str = "[LS;515]";

/// The ways to leave the game by chat command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCommand {
    /// `/logout`: back to the login screen.
    Logout,
    /// `/quit`: close the client.
    Quit,
    /// `/phase_select`: back to the character selection.
    PhaseSelect,
}

impl ExitCommand {
    /// Parses the text after the slash (original command table: `logout`, `quit`, `phase_select`).
    pub fn parse(command_line: &str) -> Option<Self> {
        match command_line.split_whitespace().next()? {
            "logout" => Some(Self::Logout),
            "quit" => Some(Self::Quit),
            "phase_select" => Some(Self::PhaseSelect),
            _ => None,
        }
    }

    /// The information line shown when the countdown starts.
    pub fn announcement(self) -> &'static str {
        match self {
            Self::Logout => LOCALE_LOGGING_OUT,
            Self::Quit => LOCALE_QUITTING,
            Self::PhaseSelect => LOCALE_RETURNING_TO_SELECT,
        }
    }
}

/// What the player typed, interpreted.
#[derive(Debug, PartialEq, Eq)]
pub enum ChatInput {
    /// A line starting with `/` that is a known exit command.
    Exit(ExitCommand),
    /// A line starting with `/` that no command handles (yet).
    UnknownCommand(String),
    /// Something to say aloud, as the bytes the client sent.
    Speech(Vec<u8>),
}

/// Interprets the text of a chat packet (the bytes after the fixed part, usually ending in a zero byte).
pub fn interpret_chat_text(raw: &[u8]) -> ChatInput {
    let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len());
    let text = &raw[..end];
    // The original treated a lone slash as ordinary speech (`buflen > 1`).
    match text.strip_prefix(b"/").filter(|command| !command.is_empty()) {
        Some(command) => {
            let command = String::from_utf8_lossy(command);
            ExitCommand::parse(&command).map_or_else(|| ChatInput::UnknownCommand(command.into_owned()), ChatInput::Exit)
        }
        None => ChatInput::Speech(text.to_vec()),
    }
}

/// Builds a `GC_CHAT` packet: the fixed part followed by the text (no terminator, like the original).
pub fn chat_packet(kind: u8, speaker_vid: u32, empire: u8, text: &str) -> Vec<u8> {
    chat_packet_bytes(kind, speaker_vid, empire, text.as_bytes())
}

/// [`chat_packet`] for a text that is passed on as bytes (what players said, names from the database).
pub fn chat_packet_bytes(kind: u8, speaker_vid: u32, empire: u8, text: &[u8]) -> Vec<u8> {
    let total_size = (<Chat as WireCodec>::WIRE_SIZE + text.len()) as u16;
    let fixed = Chat { header: game_to_client::CHAT, size: total_size, kind, id: speaker_vid, empire, can_format: false, country: FixedCString::default() };
    let mut packet = fixed.to_wire_bytes();
    packet.extend_from_slice(text);
    packet
}

/// The line other players read for ordinary speech (original: `"%s : %s"`), name and message as bytes.
pub fn speech_line(speaker_name: &[u8], message: &[u8]) -> Vec<u8> {
    [speaker_name, b" : ", message].concat()
}

/// What one second of the exit countdown means.
#[derive(Debug, PartialEq, Eq)]
pub enum CountdownStep {
    /// Tell the player how many seconds are left (original `[LS;510;<n>]`).
    Remaining(u8),
    /// The time is up: perform the exit.
    Finished,
}

/// The countdown that delays an exit command (original `timed_event`): it announces 3, 2, 1 and then fires.
#[derive(Debug)]
pub struct ExitCountdown {
    pub command: ExitCommand,
    seconds_left: u8,
}

impl ExitCountdown {
    pub fn start(command: ExitCommand) -> Self {
        Self { command, seconds_left: EXIT_DELAY_SECONDS }
    }

    /// Advances by one second.
    pub fn tick(&mut self) -> CountdownStep {
        if self.seconds_left == 0 {
            return CountdownStep::Finished;
        }
        let remaining = self.seconds_left;
        self.seconds_left -= 1;
        CountdownStep::Remaining(remaining)
    }
}

/// The information line of a countdown second.
pub fn remaining_seconds_line(seconds: u8) -> String {
    format!("[LS;510;{seconds}]")
}

/// Shown when a second exit command arrives during a countdown: the first one is cancelled.
pub fn exit_cancelled_line() -> &'static str {
    LOCALE_EXIT_CANCELLED
}

#[cfg(test)]
#[path = "../../../tests/unit/game/chat.rs"]
mod tests;
