//! The chat (`uichat.py` `ChatWindow`): over the world the newest lines, which fade away; while the player types a window
//! with every line kept, the input line and the button that says whom the line is for.
//!
//! What a theme has to give it:
//!
//! * the list [`RECENT_LIST_ID`], shown while nobody types and there are new lines; it is as tall as its rows unless the
//!   theme says otherwise, and the pointer should pass through it (`pointer: none`);
//! * the part [`TYPING_PANEL_ID`], shown while the player types, with the list [`LINES_LIST_ID`], the input
//!   [`INPUT_ID`], the button [`MODE_BUTTON_ID`] and the text [`MODE_NAME_ID`] with the mode's name in it.
//!
//! Both lists have the row template [`LINE_TEMPLATE`]; every row brings its color. A theme may also have the button
//! [`SEND_BUTTON_ID`], the button [`WHISPER_BUTTON_ID`], the scroll bar [`SCROLL_BAR`], and the part [`GRIP_ID`] with the style `drag: part`: dragging it up
//! makes [`LINES_LIST_ID`] taller, whose height is the logic's as long as the theme does not write one.
//!
//! Not here yet: the window of old lines (`ChatLogWindow`), the language and empire filters and the
//! automatic shout.

use anyhow::Result;
use hyunasf_ui::{InputRule, InterfaceEvent, ListRow, ScreenHandle, ScreenRole, ScrollBarParts};

use super::ThemedScreen;
use crate::game::chat_history::ChatHistory;
use crate::game::chat_window::{ChatMode, MAXIMUM_TYPED_LENGTH, SECONDS_BETWEEN_SHOUTS, TypedLine, line_color, recent_lines};
use crate::game::world_state::ChatLine;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "chat";
/// The newest lines over the world, and every line while the player types.
pub const RECENT_LIST_ID: &str = "recent-lines";
pub const LINES_LIST_ID: &str = "chat-lines";
/// The first class of the row template of both lists.
pub const LINE_TEMPLATE: &str = "line";
/// Everything that is there only while the player types.
pub const TYPING_PANEL_ID: &str = "typing-panel";
pub const INPUT_ID: &str = "chat-input";
pub const MODE_BUTTON_ID: &str = "chat-mode";
pub const MODE_NAME_ID: &str = "chat-mode-name";
pub const SEND_BUTTON_ID: &str = "chat-send";
/// Opens the window for a whisper to somebody.
pub const WHISPER_BUTTON_ID: &str = "chat-whisper";
pub const GRIP_ID: &str = "chat-grip";
/// The scroll bar of [`LINES_LIST_ID`].
pub const SCROLL_BAR: ScrollBarParts<'static> = ScrollBarParts { bar: "chat-scroll-bar", handle: "chat-scroll-bar-handle", up_button: Some("chat-scroll-bar-up"), down_button: Some("chat-scroll-bar-down") };
/// How tall the list of every line starts, and how small and tall the player may drag it, in theme pixels.
const STARTING_LINES_HEIGHT: f32 = 100.0;
const LEAST_LINES_HEIGHT: f32 = 30.0;
const GREATEST_LINES_HEIGHT: f32 = 500.0;

/// What the player asks for with the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatRequest {
    Say { mode: ChatMode, text: String },
    /// Whisper to the player `name` (`/w name text`), or open the window for it when there is no text; an empty name asks
    /// for the window that asks for one (the button [`WHISPER_BUTTON_ID`]).
    Whisper { name: String, text: Option<String> },
    /// The player shouted again before the pause was over: nothing is sent, the player is told.
    RefuseShout,
}

fn line_row(line: &ChatLine, opacity: u8) -> ListRow {
    let [red, green, blue] = line_color(line.kind);
    ListRow::new(LINE_TEMPLATE).with_text(LINE_TEMPLATE, line.text.clone()).with_text_color(LINE_TEMPLATE, [red, green, blue, opacity])
}

pub struct ChatScreen {
    handle: ScreenHandle,
    is_typing: bool,
    mode: ChatMode,
    /// What stands in the input line, as of the last look at it.
    typed_text: String,
    history: ChatHistory,
    last_shout_at: Option<f64>,
    /// How tall the player made the list of every line, in theme pixels.
    lines_height: f32,
    /// The rows of both lists, and which chat ([`Self::show_lines`]) the ones of every line were made from.
    line_rows: Vec<ListRow>,
    lines_revision: Option<u64>,
    recent_rows: Vec<ListRow>,
}

impl ChatScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![RECENT_LIST_ID, TYPING_PANEL_ID, LINES_LIST_ID, INPUT_ID, MODE_BUTTON_ID, MODE_NAME_ID] }
    }

    /// Reads the screen from the theme in use. It is a fixture: always there, behind the windows; its own keys close the
    /// part for typing.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        let screen = Self { handle, is_typing: false, mode: ChatMode::default(), typed_text: String::new(), history: ChatHistory::default(), last_shout_at: None, lines_height: STARTING_LINES_HEIGHT, line_rows: Vec::new(), lines_revision: None, recent_rows: Vec::new() };
        screen.refresh(host);
        Ok(screen)
    }

    /// Whether the window for typing is open.
    pub fn is_typing(&self) -> bool {
        self.is_typing
    }

    /// The text in the input line.
    pub fn typed_text<'host>(&self, host: &'host InterfaceHost) -> &'host str {
        host.desktop.view(self.handle).and_then(|view| view.text(INPUT_ID)).unwrap_or_default()
    }

    /// Whether what the player types goes into the input line right now.
    pub fn has_keyboard(&self, host: &InterfaceHost) -> bool {
        self.is_typing && host.desktop.view(self.handle).is_some_and(|view| view.focused_input().is_some())
    }

    fn write_typed_text(&mut self, host: &mut InterfaceHost, text: String) {
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_text(INPUT_ID, text.clone());
        }
        self.typed_text = text;
    }

    /// Opens the window for typing, at its newest line and with the mark of the mode in the input.
    pub fn start_typing(&mut self, host: &mut InterfaceHost) {
        self.is_typing = true;
        self.typed_text = self.mode.starting_text();
        self.refresh(host);
        host.desktop.focus_input(self.handle, INPUT_ID);
    }

    /// Closes the window for typing; what stood in the input is dropped.
    pub fn stop_typing(&mut self, host: &mut InterfaceHost) {
        self.is_typing = false;
        self.history.stop_browsing();
        self.typed_text.clear();
        host.desktop.release_keyboard(self.handle);
        self.refresh(host);
    }

    /// The character went elsewhere: the window closes and the sent lines are forgotten.
    pub fn leave_place(&mut self, host: &mut InterfaceHost) {
        self.stop_typing(host);
        self.history.clear();
    }

    /// The up arrow: the line sent before the one in the input.
    pub fn show_older_line(&mut self, host: &mut InterfaceHost) {
        let typed = self.typed_text(host).to_owned();
        if let Some(older) = self.history.older(&typed) {
            self.write_typed_text(host, older);
        }
    }

    /// The down arrow: the line sent after the one in the input.
    pub fn show_newer_line(&mut self, host: &mut InterfaceHost) {
        if let Some(newer) = self.history.newer() {
            self.write_typed_text(host, newer);
        }
    }

    /// Shows the chat's lines. `lines` gives them oldest first and `revision` tells one chat from another; called every
    /// frame, for the lines over the world fade.
    pub fn show_lines<'lines>(&mut self, host: &mut InterfaceHost, lines: impl DoubleEndedIterator<Item = &'lines ChatLine> + Clone, revision: u64, now: f64) {
        if self.is_typing {
            // A press elsewhere takes the keyboard from an input; the chat has it as long as it is open, unless another
            // window asks for something.
            if !host.desktop.holds_keyboard() {
                host.desktop.focus_input(self.handle, INPUT_ID);
            }
            let typed_text = self.typed_text(host);
            if self.typed_text != typed_text {
                self.typed_text = typed_text.to_owned();
            }
            if self.lines_revision != Some(revision) {
                self.lines_revision = Some(revision);
                self.line_rows = lines.map(|line| line_row(line, u8::MAX)).collect();
                if let Some(view) = host.desktop.view_mut(self.handle) {
                    view.set_list_rows(LINES_LIST_ID, self.line_rows.clone());
                }
            }
            return;
        }
        let recent = recent_lines(lines.rev(), now);
        if recent.is_empty() && self.recent_rows.is_empty() {
            return;
        }
        let rows: Vec<ListRow> = recent.into_iter().rev().map(|(line, opacity)| line_row(line, opacity)).collect();
        if rows != self.recent_rows {
            self.recent_rows = rows;
            self.show_recent_rows(host);
        }
    }

    fn show_recent_rows(&self, host: &mut InterfaceHost) {
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_hidden(RECENT_LIST_ID, self.is_typing || self.recent_rows.is_empty());
            view.set_list_rows(RECENT_LIST_ID, self.recent_rows.clone());
        }
    }

    /// Does what the Enter key and the send button do: the line is said and the input starts anew; with nothing to say the
    /// window closes.
    fn accept_line(&mut self, host: &mut InterfaceHost, now: f64) -> Option<ChatRequest> {
        let typed = self.typed_text(host).to_owned();
        let (mode, text) = match TypedLine::read(&typed) {
            TypedLine::Say { mode, text } => (mode, text),
            // The whisper window gets the keyboard.
            TypedLine::Whisper { name, text: None } => {
                self.stop_typing(host);
                return Some(ChatRequest::Whisper { name, text: None });
            }
            TypedLine::Whisper { name, text } => {
                self.history.remember(&typed);
                self.write_typed_text(host, self.mode.starting_text());
                return Some(ChatRequest::Whisper { name, text });
            }
            TypedLine::Nothing => {
                self.stop_typing(host);
                return None;
            }
        };
        self.history.remember(&typed);
        self.write_typed_text(host, self.mode.starting_text());
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.scroll_list_to_end(LINES_LIST_ID);
        }
        if mode == ChatMode::Shout {
            if self.last_shout_at.is_some_and(|last_shout_at| now < last_shout_at + SECONDS_BETWEEN_SHOUTS) {
                return Some(ChatRequest::RefuseShout);
            }
            self.last_shout_at = Some(now);
        }
        Some(ChatRequest::Say { mode, text })
    }

    /// Acts on what the user did with the chat's parts; events of other screens are ignored.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent, now: f64) -> Option<ChatRequest> {
        if event.screen() != self.handle || !self.is_typing {
            return None;
        }
        let id_of = |part| host.desktop.view(self.handle).and_then(|view| view.id_of(part));
        match event {
            InterfaceEvent::InputAccepted { .. } => self.accept_line(host, now),
            InterfaceEvent::ButtonClicked { button, .. } if id_of(*button) == Some(SEND_BUTTON_ID) => self.accept_line(host, now),
            InterfaceEvent::ButtonClicked { button, .. } if id_of(*button) == Some(WHISPER_BUTTON_ID) => {
                self.stop_typing(host);
                Some(ChatRequest::Whisper { name: String::new(), text: None })
            }
            InterfaceEvent::ButtonClicked { button, .. } if id_of(*button) == Some(MODE_BUTTON_ID) => {
                self.mode = self.mode.next();
                self.typed_text = self.mode.starting_text();
                self.refresh(host);
                None
            }
            InterfaceEvent::PartDragged { part, distance: [_, down], .. } if id_of(*part) == Some(GRIP_ID) => {
                self.lines_height = (self.lines_height - down).clamp(LEAST_LINES_HEIGHT, GREATEST_LINES_HEIGHT);
                if let Some(view) = host.desktop.view_mut(self.handle) {
                    view.set_content_height(LINES_LIST_ID, Some(self.lines_height));
                }
                None
            }
            _ => None,
        }
    }

    /// The chat in one line, for runs without a window.
    pub fn summary(&self, host: &InterfaceHost) -> String {
        if self.is_typing {
            let caret = host.desktop.view(self.handle).map_or(0, |view| view.caret());
            format!("yazma açık · satır \"{}\" · imleç {caret} · {} satır listede", self.typed_text(host), self.line_rows.len())
        } else {
            format!("yazma kapalı · {} satır görünüyor", self.recent_rows.len())
        }
    }
}

impl ThemedScreen for ChatScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let mode_name = host.texts().get(self.mode.name_key()).unwrap_or(self.mode.name_key()).to_owned();
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.bind_scroll_bar(LINES_LIST_ID, SCROLL_BAR);
        view.set_input_rule(INPUT_ID, InputRule { maximum_length: MAXIMUM_TYPED_LENGTH, ..InputRule::default() });
        view.anchor_list_to_end(LINES_LIST_ID);
        view.set_content_height(LINES_LIST_ID, Some(self.lines_height));
        view.set_hidden(TYPING_PANEL_ID, !self.is_typing);
        view.set_text(MODE_NAME_ID, mode_name);
        view.set_text(INPUT_ID, self.typed_text.clone());
        view.set_list_rows(LINES_LIST_ID, self.line_rows.clone());
        self.show_recent_rows(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/chat_screen.rs"]
mod tests;
