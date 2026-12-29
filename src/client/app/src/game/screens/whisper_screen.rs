//! One window of a whispered conversation (`uiwhisper.py` `WhisperDialog`): who it is with, its lines, and the input for
//! the next one. A window can also be opened without anybody: it asks for a name first.
//!
//! The window decides nothing by itself: what the player does in it comes back as a [`WhisperWindowRequest`]
//! (`whisper_windows.rs` acts on it).
//!
//! What a theme has to give it:
//!
//! * [`WINDOW_ID`], the outermost part. How large it is is the logic's (the player drags [`GRIP_ID`]) as long as the theme
//!   writes no `width` / `height`; it has [`UNADDRESSED_CLASS`] while it asks for a name and [`GAME_MASTER_CLASS`] when the
//!   talk is with a game master;
//! * the text [`PARTNER_ID`] with the other's name and the input [`ADDRESS_ID`] for a name, of which one is shown;
//! * the list [`LINES_ID`] with the row template [`LINE_TEMPLATE`]; every row brings its color. A line is as long as a
//!   whisper: the template should break it (`text-wrap: wrap`);
//! * the input [`INPUT_ID`], the button [`SEND_ID`] and the button [`CLOSE_ID`], which ends the conversation.
//!
//! It may also have the button [`ACCEPT_ID`] (takes the typed name, as the Enter key does), the button [`MINIMIZE_ID`]
//! (the Escape key does the same), the scroll bar [`SCROLL_BAR`], the part [`GRIP_ID`] with the style `drag: part`, and the
//! part [`GAME_MASTER_MARK_ID`], shown when the talk is with a game master.

use anyhow::Result;
use hyunasf_ui::{InputRule, InterfaceEvent, ListRow, ScreenHandle, ScreenRole, ScrollBarParts};

use super::ThemedScreen;
use crate::game::whispers::{Conversation, MAXIMUM_NAME_LENGTH, WhisperLine, typed_length_limit};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "whisper";
pub const WINDOW_ID: &str = "whisper-window";
pub const PARTNER_ID: &str = "partner-name";
pub const ADDRESS_ID: &str = "address-input";
pub const ACCEPT_ID: &str = "address-accept";
pub const LINES_ID: &str = "whisper-lines";
/// The first class of the list's row template.
pub const LINE_TEMPLATE: &str = "line";
pub const INPUT_ID: &str = "whisper-input";
pub const SEND_ID: &str = "whisper-send";
pub const MINIMIZE_ID: &str = "minimize-button";
/// Not `close`: that id would hide the window without saying which of its two ways out was meant.
pub const CLOSE_ID: &str = "close-button";
pub const GRIP_ID: &str = "whisper-grip";
pub const GAME_MASTER_MARK_ID: &str = "game-master-mark";
pub const UNADDRESSED_CLASS: &str = "unaddressed";
pub const GAME_MASTER_CLASS: &str = "game-master";
/// The scroll bar of [`LINES_ID`].
pub const SCROLL_BAR: ScrollBarParts<'static> = ScrollBarParts { bar: "whisper-scroll-bar", handle: "whisper-scroll-bar-handle", up_button: Some("whisper-scroll-bar-up"), down_button: Some("whisper-scroll-bar-down") };
/// How large the window starts, and how small and large the player may drag it, in theme pixels.
const STARTING_SIZE: [f32; 2] = [280.0, 200.0];
const LEAST_SIZE: [f32; 2] = [280.0, 170.0];
const GREATEST_SIZE: [f32; 2] = [800.0, 600.0];

/// Whom a window is for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum WindowUse {
    /// The window is hidden; the next conversation can have it.
    #[default]
    Free,
    /// It asks for a name.
    Unaddressed,
    Talk { partner_name: String },
}

/// What the player asks for with a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhisperWindowRequest {
    /// The typed name (as it was typed, without blanks around it).
    Address { name: String },
    /// Send the typed text; it stays in the input until [`WhisperScreen::clear_input`].
    Say { text: String },
    /// Put the window away and keep the talk.
    Minimize,
    /// End the talk.
    Close,
}

pub struct WhisperScreen {
    handle: ScreenHandle,
    window_use: WindowUse,
    is_with_game_master: bool,
    rows: Vec<ListRow>,
    /// What stands in the two inputs, as of the last look at them.
    typed_text: String,
    typed_name: String,
    /// How large the player made the window, in theme pixels.
    size: [f32; 2],
}

fn line_row(line: &WhisperLine) -> ListRow {
    let [red, green, blue] = line.voice.color();
    ListRow::new(LINE_TEMPLATE).with_text(LINE_TEMPLATE, line.text.clone()).with_text_color(LINE_TEMPLATE, [red, green, blue, u8::MAX])
}

impl WhisperScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![WINDOW_ID, PARTNER_ID, ADDRESS_ID, LINES_ID, INPUT_ID, SEND_ID, CLOSE_ID] }
    }

    /// Reads a window from the theme in use; it starts hidden and free.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        Ok(Self { handle, window_use: WindowUse::Free, is_with_game_master: false, rows: Vec::new(), typed_text: String::new(), typed_name: String::new(), size: STARTING_SIZE })
    }

    pub fn window_use(&self) -> &WindowUse {
        &self.window_use
    }

    pub fn partner_name(&self) -> Option<&str> {
        if let WindowUse::Talk { partner_name } = &self.window_use { Some(partner_name) } else { None }
    }

    /// Shows the free window at `offset` from where the theme puts it, asking for a name.
    pub fn show_unaddressed(&mut self, host: &mut InterfaceHost, offset: [f32; 2]) {
        self.window_use = WindowUse::Unaddressed;
        self.start(host, offset);
        self.take_keyboard(host);
    }

    /// Shows the free window at `offset` from where the theme puts it, with `conversation` in it.
    pub fn show_conversation(&mut self, host: &mut InterfaceHost, conversation: &Conversation, offset: [f32; 2]) {
        self.take_conversation(conversation);
        self.start(host, offset);
    }

    fn start(&mut self, host: &mut InterfaceHost, offset: [f32; 2]) {
        self.size = STARTING_SIZE;
        self.typed_text.clear();
        self.typed_name.clear();
        self.refresh(host);
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_offset(offset);
            view.scroll_list_to_end(LINES_ID);
        }
        host.desktop.set_shown(self.handle, true);
    }

    fn take_conversation(&mut self, conversation: &Conversation) {
        self.window_use = WindowUse::Talk { partner_name: conversation.partner_name.clone() };
        self.is_with_game_master = conversation.is_with_game_master;
        self.rows = conversation.lines.iter().map(line_row).collect();
    }

    /// Writes `conversation` into the window as it is now: a new line came, or the window that asked for a name got one.
    pub fn show_changes(&mut self, host: &mut InterfaceHost, conversation: &Conversation) {
        self.remember_typed(host);
        self.take_conversation(conversation);
        self.refresh(host);
    }

    /// Brings the window in front of the others.
    pub fn raise(&self, host: &mut InterfaceHost) {
        // A window that is already shown comes to the front only by being shown anew.
        host.desktop.set_shown(self.handle, false);
        host.desktop.set_shown(self.handle, true);
    }

    /// What the player types goes into the window: into the name while it asks for one, else into the next line.
    pub fn take_keyboard(&self, host: &mut InterfaceHost) {
        host.desktop.focus_input(self.handle, if self.window_use == WindowUse::Unaddressed { ADDRESS_ID } else { INPUT_ID });
    }

    /// Hides the window; the next conversation can have it.
    pub fn free(&mut self, host: &mut InterfaceHost) {
        (self.window_use, self.is_with_game_master) = (WindowUse::Free, false);
        self.rows.clear();
        self.typed_text.clear();
        self.typed_name.clear();
        host.desktop.set_shown(self.handle, false);
        self.refresh(host);
    }

    /// Empties the input of the next line: what stood there was sent.
    pub fn clear_input(&mut self, host: &mut InterfaceHost) {
        self.typed_text.clear();
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_text(INPUT_ID, "");
            view.scroll_list_to_end(LINES_ID);
        }
    }

    /// Keeps what the player typed so far: the parts it stands in go when the theme changes.
    pub fn remember_typed(&mut self, host: &InterfaceHost) {
        let Some(view) = host.desktop.view(self.handle).filter(|_| self.window_use != WindowUse::Free) else { return };
        for (id, typed) in [(INPUT_ID, &mut self.typed_text), (ADDRESS_ID, &mut self.typed_name)] {
            let shown = view.text(id).unwrap_or_default();
            if typed != shown {
                shown.clone_into(typed);
            }
        }
    }

    /// Acts on what the user did with the window's parts; events of other screens are ignored.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<WhisperWindowRequest> {
        if event.screen() != self.handle || self.window_use == WindowUse::Free {
            return None;
        }
        self.remember_typed(host);
        let view = host.desktop.view(self.handle)?;
        let address = || WhisperWindowRequest::Address { name: self.typed_name.trim().to_owned() };
        let say = || (self.partner_name().is_some() && !self.typed_text.trim().is_empty()).then(|| WhisperWindowRequest::Say { text: self.typed_text.clone() });
        match event {
            InterfaceEvent::ButtonClicked { button, .. } => match view.id_of(*button)? {
                SEND_ID => say(),
                ACCEPT_ID => Some(address()),
                MINIMIZE_ID => Some(WhisperWindowRequest::Minimize),
                CLOSE_ID => Some(WhisperWindowRequest::Close),
                _ => None,
            },
            InterfaceEvent::InputAccepted { input, .. } => match view.id_of(*input)? {
                INPUT_ID => say(),
                ADDRESS_ID => Some(address()),
                _ => None,
            },
            InterfaceEvent::ScreenHidden { .. } => Some(WhisperWindowRequest::Minimize),
            InterfaceEvent::PartDragged { part, distance, .. } if view.id_of(*part) == Some(GRIP_ID) => {
                for (axis, distance) in distance.iter().enumerate() {
                    self.size[axis] = (self.size[axis] + distance).clamp(LEAST_SIZE[axis], GREATEST_SIZE[axis]);
                }
                self.write_size(host);
                None
            }
            _ => None,
        }
    }

    fn write_size(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_content_size(WINDOW_ID, Some(self.size));
        view.set_input_rule(INPUT_ID, InputRule { maximum_length: typed_length_limit(self.size[0]), ..InputRule::default() });
    }
}

impl ThemedScreen for WhisperScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.write_size(host);
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let is_unaddressed = self.window_use == WindowUse::Unaddressed;
        view.bind_scroll_bar(LINES_ID, SCROLL_BAR);
        view.anchor_list_to_end(LINES_ID);
        view.set_input_rule(ADDRESS_ID, InputRule { maximum_length: MAXIMUM_NAME_LENGTH, ..InputRule::default() });
        view.set_class(WINDOW_ID, UNADDRESSED_CLASS, is_unaddressed);
        view.set_class(WINDOW_ID, GAME_MASTER_CLASS, self.is_with_game_master);
        view.set_hidden(GAME_MASTER_MARK_ID, !self.is_with_game_master);
        view.set_hidden(PARTNER_ID, is_unaddressed);
        view.set_hidden(ADDRESS_ID, !is_unaddressed);
        view.set_hidden(ACCEPT_ID, !is_unaddressed);
        view.set_text(PARTNER_ID, self.partner_name().unwrap_or_default());
        view.set_text(ADDRESS_ID, self.typed_name.clone());
        view.set_text(INPUT_ID, self.typed_text.clone());
        view.set_list_rows(LINES_ID, self.rows.clone());
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/whisper_screen.rs"]
mod tests;
