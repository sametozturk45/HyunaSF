//! The letters at the edge of the screen: one for every whispered conversation without a window (`uiwhisper.py`
//! `WhisperButton`, `interfacemodule.py` `__MakeWhisperButton`). A click on one opens its conversation.
//!
//! What a theme has to give it: the list [`LETTERS_ID`] with the row template [`LETTER_TEMPLATE`], a button with a
//! [`NAME_CLASS`] text in it. The newest letter is the first row. A row has the class [`UNREAD_CLASS`] while something
//! came that the player has not seen, and then [`BLINK_CLASS`] every other half second; [`GAME_MASTER_CLASS`] when the talk
//! is with a game master.
//!
//! Different from the old client: the letters stand in one column that is scrolled when they are too many, not in several.

use anyhow::Result;
use hyunasf_ui::{InterfaceEvent, ListRow, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::game::whispers::Conversation;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "whisper-letters";
pub const LETTERS_ID: &str = "whisper-letters";
/// The first class of the list's row template.
pub const LETTER_TEMPLATE: &str = "letter";
/// The class of the text with the other player's name.
pub const NAME_CLASS: &str = "name";
pub const UNREAD_CLASS: &str = "unread";
pub const BLINK_CLASS: &str = "blink";
pub const GAME_MASTER_CLASS: &str = "game-master";
/// An unread letter changes its look this often (`WhisperButton.OnUpdate`).
const BLINK_SECONDS: f64 = 0.5;

struct Letter {
    partner_name: String,
    is_unread: bool,
    is_with_game_master: bool,
}

pub struct WhisperLettersScreen {
    handle: ScreenHandle,
    /// Newest first.
    letters: Vec<Letter>,
    is_blinked_out: bool,
}

impl WhisperLettersScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![LETTERS_ID] }
    }

    /// Reads the screen from the theme in use. It is a fixture, hidden while there are no letters.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        let screen = Self { handle, letters: Vec::new(), is_blinked_out: false };
        screen.refresh(host);
        Ok(screen)
    }

    /// Shows these conversations as letters.
    pub fn show_letters<'talks>(&mut self, host: &mut InterfaceHost, conversations: impl Iterator<Item = &'talks Conversation>) {
        self.letters = conversations.map(|conversation| Letter { partner_name: conversation.partner_name.clone(), is_unread: conversation.is_unread, is_with_game_master: conversation.is_with_game_master }).collect();
        self.refresh(host);
    }

    /// Lets the unread letters blink; called every frame.
    pub fn update(&mut self, host: &mut InterfaceHost, now: f64) {
        let is_blinked_out = (now / BLINK_SECONDS) as i64 % 2 == 1 && self.letters.iter().any(|letter| letter.is_unread);
        if self.is_blinked_out != is_blinked_out {
            self.is_blinked_out = is_blinked_out;
            self.refresh(host);
        }
    }

    /// Whose letter was clicked; events of other screens are ignored.
    pub fn handle_event(&self, host: &InterfaceHost, event: &InterfaceEvent) -> Option<String> {
        let InterfaceEvent::ButtonClicked { screen, button } = event else { return None };
        let view = host.desktop.view((*screen == self.handle).then_some(self.handle)?)?;
        let (_, row_number) = view.list_row_of(*button).filter(|(list_id, _)| *list_id == LETTERS_ID)?;
        self.letters.get(row_number).map(|letter| letter.partner_name.clone())
    }
}

impl ThemedScreen for WhisperLettersScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, !self.letters.is_empty());
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let rows = self.letters.iter().map(|letter| ListRow::new(LETTER_TEMPLATE).with_text(NAME_CLASS, letter.partner_name.clone()).with_class(UNREAD_CLASS, letter.is_unread).with_class(BLINK_CLASS, letter.is_unread && self.is_blinked_out).with_class(GAME_MASTER_CLASS, letter.is_with_game_master));
        view.set_list_rows(LETTERS_ID, rows.collect());
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/whisper_letters_screen.rs"]
mod tests;
