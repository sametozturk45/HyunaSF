//! The little window that asks for a number: how many of a stack (`uiPickETC.PickETCDialog`), how much money.
//!
//! It opens above the pointer with 1 in its input (with nothing in it when it asks for money), which has the keyboard. The Enter key and the accept button
//! answer with the number typed, at most the limit it was opened with; the cancel button, the close button and
//! the Escape key answer with nothing. Whoever asks keeps what the number is for.

use anyhow::Result;
use hyunasf_ui::{InputRule, InterfaceEvent, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "item-count";
const TITLE_ID: &str = "title";
/// The input the number is typed into.
const COUNT_ID: &str = "count";
/// The text beside the input that says how many there are at most.
const LIMIT_ID: &str = "count-limit";
const ACCEPT_ID: &str = "accept";
const CANCEL_ID: &str = "cancel";
/// The most digits a count has (`input_limit` of the old window).
const MAXIMUM_DIGITS: usize = 6;
/// The most digits an amount of money has: those of the largest number there is an answer for.
const MAXIMUM_AMOUNT_DIGITS: usize = 10;
/// What the input holds when the window opens.
const FIRST_COUNT_TEXT: &str = "1";

/// How the user answered the count window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountAnswer {
    /// This many: at least one, at most the limit.
    Count(u32),
    /// The window was closed, or what was typed is no count.
    Cancel,
}

pub struct CountDialog {
    handle: ScreenHandle,
    title: String,
    /// The most that can be answered, as last asked.
    limit: u32,
    maximum_digits: usize,
}

impl CountDialog {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![COUNT_ID, LIMIT_ID, ACCEPT_ID, CANCEL_ID] }
    }

    /// Reads the window from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let dialog = Self { handle, title: String::new(), limit: 0, maximum_digits: MAXIMUM_DIGITS };
        dialog.refresh(host);
        Ok(dialog)
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// Asks for a number from 1 to `limit` under the heading `title`.
    pub fn ask(&mut self, host: &mut InterfaceHost, title: String, limit: u32) {
        self.ask_with(host, title, limit, MAXIMUM_DIGITS, FIRST_COUNT_TEXT);
    }

    /// Asks for an amount of money from 1 to `limit`. The input starts empty: an Enter too many gives nothing away.
    pub fn ask_amount(&mut self, host: &mut InterfaceHost, title: String, limit: u32) {
        self.ask_with(host, title, limit, MAXIMUM_AMOUNT_DIGITS, "");
    }

    fn ask_with(&mut self, host: &mut InterfaceHost, title: String, limit: u32, maximum_digits: usize, first_text: &str) {
        (self.title, self.limit, self.maximum_digits) = (title, limit, maximum_digits);
        self.refresh(host);
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_text(COUNT_ID, first_text);
        }
        host.desktop.show_at_pointer(self.handle);
        host.desktop.focus_input(self.handle, COUNT_ID);
    }

    /// Hides the window without an answer.
    pub fn close(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, false);
    }

    /// The number in the input, held to the limit; `None` for no number and for zero.
    fn typed_count(&self, host: &InterfaceHost) -> Option<u32> {
        // Ten digits can be more than the limit's type holds.
        let typed: u64 = host.desktop.view(self.handle)?.text(COUNT_ID)?.parse().ok()?;
        u32::try_from(typed.min(u64::from(self.limit))).ok().filter(|count| *count > 0)
    }

    /// The answer the user gave with `event`, if it is one; the window is hidden by then. Events of other
    /// screens are ignored.
    pub fn handle_event(&self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<CountAnswer> {
        let is_accepted = match event {
            InterfaceEvent::InputAccepted { screen, .. } if *screen == self.handle => true,
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => match host.desktop.view(self.handle)?.id_of(*button)? {
                ACCEPT_ID => true,
                CANCEL_ID => false,
                _ => return None,
            },
            InterfaceEvent::ScreenHidden { screen } if *screen == self.handle => false,
            _ => return None,
        };
        let answer = if is_accepted { self.typed_count(host).map_or(CountAnswer::Cancel, CountAnswer::Count) } else { CountAnswer::Cancel };
        self.close(host);
        Some(answer)
    }
}

impl ThemedScreen for CountDialog {
    fn refresh(&self, host: &mut InterfaceHost) {
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_input_rule(COUNT_ID, InputRule { maximum_length: self.maximum_digits, digits_only: true, ..InputRule::default() });
            view.set_text(TITLE_ID, self.title.clone());
            view.set_text(LIMIT_ID, format!(" / {}", self.limit));
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/count_dialog.rs"]
mod tests;
