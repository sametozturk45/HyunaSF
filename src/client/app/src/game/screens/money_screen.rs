//! The money panel in the bottom right corner: the character's won and yang, each in its own box.
//!
//! The old client has no such panel: its extended inventory shows a combined money bar. This one is the user's
//! design (2026-12-02): apart from the inventory, with boxes wide enough for 999.999 won and 999.999.999.999 yang.

use anyhow::Result;
use hyunasf_ui::{ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "money";
/// The texts that show the character's yang and won.
const MONEY_ID: &str = "money";
const CHEQUE_ID: &str = "cheque";
/// What separates groups of three digits in an amount (the Turkish way of writing numbers).
const DIGIT_GROUP_SEPARATOR: char = '.';
const DIGIT_GROUP_LENGTH: usize = 3;

/// `amount` with its digits in groups of three: 1250000 is written `1.250.000`.
pub fn grouped_amount(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / DIGIT_GROUP_LENGTH + 1);
    if amount < 0 {
        grouped.push('-');
    }
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(DIGIT_GROUP_LENGTH) {
            grouped.push(DIGIT_GROUP_SEPARATOR);
        }
        grouped.push(digit);
    }
    grouped
}

pub struct MoneyScreen {
    handle: ScreenHandle,
    /// How much yang and won the character has, as last told.
    gold: i64,
    cheque: i64,
}

impl MoneyScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![MONEY_ID, CHEQUE_ID] }
    }

    /// Reads the screen from the theme in use; it starts hidden. It is a fixture: it does not come to the front
    /// and the Escape key does not close it.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, gold: 0, cheque: 0 };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    pub fn set_shown(&self, host: &mut InterfaceHost, is_shown: bool) {
        host.desktop.set_shown(self.handle, is_shown);
    }

    /// Shows how much yang and won the character has.
    pub fn set_money(&mut self, host: &mut InterfaceHost, gold: i64, cheque: i64) {
        if (self.gold, self.cheque) != (gold, cheque) {
            (self.gold, self.cheque) = (gold, cheque);
            self.refresh(host);
        }
    }
}

impl ThemedScreen for MoneyScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_text(MONEY_ID, grouped_amount(self.gold));
            view.set_text(CHEQUE_ID, grouped_amount(self.cheque));
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/money_screen.rs"]
mod tests;
