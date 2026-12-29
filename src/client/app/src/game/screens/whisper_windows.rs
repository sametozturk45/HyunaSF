//! Every window and letter of the played character's whispers, tied to its conversations ([`Whispers`]): what a click, a
//! typed line and an arrived whisper change (`interfacemodule.py`, the part under `### Whisper ###`).
//!
//! Each open conversation has a window of its own ([`WhisperScreen`]). Windows are read from the theme as they are needed
//! and used again once their conversation is closed or put away.
//!
//! What has to happen outside comes back as a [`WhisperRequest`].

use anyhow::Result;
use hyunasf_assets::formats::interface_texts::TextArgument;
use hyunasf_client::whisper::{WhisperKind, WhisperNotice};
use hyunasf_ui::InterfaceEvent;

use super::ThemedScreen;
use super::whisper_letters_screen::WhisperLettersScreen;
use super::whisper_screen::{WhisperScreen, WhisperWindowRequest, WindowUse};
use crate::game::whispers::{Voice, WhisperLine, WhisperPace, Whispers, is_possible_name};
use crate::interface_host::InterfaceHost;

/// Each new window opens this much further right and down than the last one, and after this many starts over
/// (`windowOpenPosition`).
const WINDOW_STEP: f32 = 30.0;
const WINDOW_STEP_COUNT: usize = 5;
/// The interface texts of the refusals and of the news of a whisper.
const NOT_IN_GAME_KEY: &str = "CANNOT_WHISPER_NOT_LOGON";
const REFUSED_BY_PARTNER_KEY: &str = "CANNOT_WHISPER_DEST_REFUSE";
const REFUSED_BY_ONESELF_KEY: &str = "CANNOT_WHISPER_SELF_REFUSE";
const RECEIVED_KEY: &str = "RECEIVE_MESSAGE";
/// The line in the window of a player who types faster than the server lets it. The old client has none: it is thrown
/// out.
const TOO_FAST_LINE: &str = "Çok hızlı yazıyorsun; birkaç saniye bekleyip yeniden gönder.";

/// What has to happen outside the windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhisperRequest {
    /// The server is asked to bring `text` to the player `name`.
    Send { name: String, text: String },
    /// The chat tells the player this.
    Announce { text: String },
}

pub struct WhisperWindows {
    whispers: Whispers,
    /// Never empty: the first one is read when the game starts, so that a mistake in the theme shows early.
    windows: Vec<WhisperScreen>,
    letters: WhisperLettersScreen,
    windows_opened: usize,
    pace: WhisperPace,
    /// The name of the played character.
    own_name: String,
}

/// The interface text `key` about the player `name`; the key itself when the client's texts lack it.
fn text_about(host: &InterfaceHost, key: &str, name: &str) -> String {
    host.texts().format(key, &[TextArgument::Text(name)]).unwrap_or_else(|| format!("{key} ({name})"))
}

impl WhisperWindows {
    /// Reads the screens from the theme in use; no window is shown.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let letters = WhisperLettersScreen::open(host)?;
        Ok(Self { whispers: Whispers::default(), windows: vec![WhisperScreen::open(host)?], letters, windows_opened: 0, pace: WhisperPace::default(), own_name: String::new() })
    }

    /// The character `name` is in the game. Its conversations come along from place to place; those of another character
    /// are forgotten.
    pub fn begin_stay(&mut self, host: &mut InterfaceHost, name: &str) {
        if self.own_name != name {
            self.forget_everything(host);
            name.clone_into(&mut self.own_name);
        }
    }

    /// The session is over: nothing of the whispers stays.
    pub fn forget_everything(&mut self, host: &mut InterfaceHost) {
        self.whispers.clear();
        self.own_name.clear();
        for window in &mut self.windows {
            window.free(host);
        }
        self.show_letters(host);
    }

    fn show_letters(&mut self, host: &mut InterfaceHost) {
        self.letters.show_letters(host, self.whispers.letters());
    }

    fn window_of(&mut self, name: &str) -> Option<&mut WhisperScreen> {
        self.windows.iter_mut().find(|window| window.partner_name().is_some_and(|partner_name| partner_name.eq_ignore_ascii_case(name)))
    }

    /// A window nobody uses, read from the theme when all are taken, and how far from its place in the theme it opens.
    /// The first window could be read from the same files; when they broke since, no further window opens.
    fn free_window(&mut self, host: &mut InterfaceHost) -> Option<(usize, [f32; 2])> {
        let position = match self.windows.iter().position(|window| *window.window_use() == WindowUse::Free) {
            Some(position) => position,
            None => {
                self.windows.push(WhisperScreen::open(host).map_err(|error| eprintln!("fısıltı: pencere açılamadı ({error:#})")).ok()?);
                self.windows.len() - 1
            }
        };
        let step = (self.windows_opened % WINDOW_STEP_COUNT) as f32 * WINDOW_STEP;
        self.windows_opened += 1;
        Some((position, [step, step]))
    }

    /// Opens the window of the conversation with `name`, or brings it to the front; the player can type at once.
    pub fn open_conversation(&mut self, host: &mut InterfaceHost, name: &str) {
        if self.window_of(name).is_none() {
            let Some((position, offset)) = self.free_window(host) else { return };
            self.windows[position].show_conversation(host, self.whispers.open(name), offset);
            self.show_letters(host);
        } else if let Some(window) = self.window_of(name) {
            window.raise(host);
        }
        if let Some(window) = self.window_of(name) {
            window.take_keyboard(host);
        }
    }

    /// Opens a window that asks whom to whisper to; there is only one of them.
    pub fn open_unaddressed(&mut self, host: &mut InterfaceHost) {
        if let Some(window) = self.windows.iter().find(|window| *window.window_use() == WindowUse::Unaddressed) {
            window.raise(host);
            window.take_keyboard(host);
        } else if let Some((position, offset)) = self.free_window(host) {
            self.windows[position].show_unaddressed(host, offset);
        }
    }

    /// Writes the conversation with `name` into its window, if it has one, and the letters anew.
    fn show_changes(&mut self, host: &mut InterfaceHost, name: &str) {
        if let Some(conversation) = self.whispers.conversation(name)
            && let Some(window) = self.windows.iter_mut().find(|window| window.partner_name().is_some_and(|partner_name| partner_name.eq_ignore_ascii_case(name)))
        {
            window.show_changes(host, conversation);
        }
        self.show_letters(host);
    }

    /// The server said something about a whisper; `text` is its text, decoded and with everything written out.
    pub fn receive(&mut self, host: &mut InterfaceHost, notice: &WhisperNotice, text: &str) -> Option<WhisperRequest> {
        let name = notice.partner_name.as_str();
        let line = match notice.kind {
            WhisperKind::Message => WhisperLine::said(Voice::Player, name, text),
            WhisperKind::GameMasterMessage => WhisperLine::said(Voice::GameMaster, name, text),
            WhisperKind::SystemMessage => WhisperLine::system(text),
            WhisperKind::NotInGame => WhisperLine::system(text_about(host, NOT_IN_GAME_KEY, name)),
            WhisperKind::RefusedByPartner => WhisperLine::system(text_about(host, REFUSED_BY_PARTNER_KEY, name)),
            WhisperKind::RefusedByOneself => WhisperLine::system(text_about(host, REFUSED_BY_ONESELF_KEY, name)),
        };
        let is_news = line.voice != Voice::System;
        let is_new_letter = self.whispers.receive(name, line);
        self.show_changes(host, name);
        (is_new_letter && is_news).then(|| WhisperRequest::Announce { text: text_about(host, RECEIVED_KEY, name) })
    }

    /// The player says `text` to `name`: the line stands in the window at once, for the server does not send it back.
    /// Returns what the server has to be told.
    fn say(&mut self, host: &mut InterfaceHost, name: &str, text: &str, now: f64) -> Option<WhisperRequest> {
        if !self.pace.allows(now) {
            self.whispers.add_line(name, WhisperLine::system(TOO_FAST_LINE));
            self.show_changes(host, name);
            return None;
        }
        let own_line = WhisperLine::said(Voice::Player, &self.own_name, text);
        self.whispers.add_line(name, own_line);
        self.show_changes(host, name);
        if let Some(window) = self.window_of(name) {
            window.clear_input(host);
        }
        Some(WhisperRequest::Send { name: name.to_owned(), text: text.to_owned() })
    }

    /// Whether the player can whisper to `name` at all: not to itself, and not to somebody who cannot exist. `Err` is what
    /// to do instead.
    fn check_name(&self, host: &InterfaceHost, name: &str) -> Result<(), Option<WhisperRequest>> {
        if name.is_empty() || name.eq_ignore_ascii_case(&self.own_name) {
            Err(None)
        } else if !is_possible_name(name) {
            Err(Some(WhisperRequest::Announce { text: text_about(host, NOT_IN_GAME_KEY, name) }))
        } else {
            Ok(())
        }
    }

    /// The player asked for a whisper to `name` outside the windows (the chat line `/w name text`, the target board): the
    /// window opens and takes the keyboard. A text is said at once; what the player types after it belongs to the same
    /// talk, and left in the chat's input it would be said to everybody.
    pub fn whisper_to(&mut self, host: &mut InterfaceHost, name: &str, text: Option<&str>, now: f64) -> Option<WhisperRequest> {
        if let Err(instead) = self.check_name(host, name) {
            return instead;
        }
        self.open_conversation(host, name);
        self.say(host, name, text?, now)
    }

    /// Acts on what the user did with the windows and letters; events of other screens are ignored.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent, now: f64) -> Option<WhisperRequest> {
        if let Some(name) = self.letters.handle_event(host, event) {
            self.open_conversation(host, &name);
            return None;
        }
        let (position, request) = self.windows.iter_mut().enumerate().find_map(|(position, window)| Some((position, window.handle_event(host, event)?)))?;
        let partner_name = self.windows[position].partner_name().map(str::to_owned);
        match (request, partner_name) {
            (WhisperWindowRequest::Say { text }, Some(name)) => return self.say(host, &name, &text, now),
            (WhisperWindowRequest::Say { .. }, None) => {}
            (WhisperWindowRequest::Address { name }, _) => {
                // A blank name closes the window (`AcceptTarget`).
                if name.is_empty() {
                    self.windows[position].free(host);
                    return None;
                }
                if let Err(instead) = self.check_name(host, &name) {
                    return instead;
                }
                // A conversation that has a window already keeps it.
                if self.window_of(&name).is_some() {
                    self.windows[position].free(host);
                    self.open_conversation(host, &name);
                } else {
                    let conversation = self.whispers.open(&name);
                    self.windows[position].show_changes(host, conversation);
                    self.windows[position].take_keyboard(host);
                    self.show_letters(host);
                }
            }
            (request @ (WhisperWindowRequest::Minimize | WhisperWindowRequest::Close), partner_name) => {
                self.windows[position].free(host);
                if let Some(name) = partner_name {
                    if request == WhisperWindowRequest::Close {
                        self.whispers.close(&name);
                    } else {
                        self.whispers.minimize(&name);
                    }
                    self.show_letters(host);
                }
            }
        }
        None
    }

    /// Lets unread letters blink and keeps what is being typed; called every frame.
    pub fn update(&mut self, host: &mut InterfaceHost, now: f64) {
        self.letters.update(host, now);
        for window in &mut self.windows {
            window.remember_typed(host);
        }
    }

    /// The whispers in one line, for runs without a window.
    pub fn summary(&self) -> String {
        let windows: Vec<String> = self.windows.iter().filter_map(|window| match window.window_use() {
            WindowUse::Free => None,
            WindowUse::Unaddressed => Some("ad soran pencere".to_owned()),
            WindowUse::Talk { partner_name } => {
                let lines = self.whispers.conversation(partner_name).map(|conversation| &conversation.lines);
                Some(format!("{partner_name}: {} satır, son \"{}\"", lines.map_or(0, |lines| lines.len()), lines.and_then(|lines| lines.back()).map_or("", |line| line.text.as_str())))
            }
        }).collect();
        let letters: Vec<String> = self.whispers.letters().map(|conversation| format!("{}{}", conversation.partner_name, if conversation.is_unread { " (okunmadı)" } else { "" })).collect();
        let listed = |names: Vec<String>| if names.is_empty() { "yok".to_owned() } else { names.join(" · ") };
        format!("pencere {} · mektup {}", listed(windows), listed(letters))
    }
}

impl ThemedScreen for WhisperWindows {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.letters.refresh(host);
        for window in &self.windows {
            window.refresh(host);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/whisper_windows.rs"]
mod tests;
