//! How much yang, won or gaya is to be laid on the table of a trade. The old client asks for all three in one window
//! (`uipickmoney.py`); here the count window asks for the one that was clicked, so that no theme needs a window more.

use anyhow::Result;
use hyunasf_client::trade::Currency;
use hyunasf_ui::InterfaceEvent;

use super::ThemedScreen;
use super::count_dialog::{CountAnswer, CountDialog};
use crate::game::trade::currency_name;
use crate::interface_host::InterfaceHost;

pub struct TradeMoneyQuestion {
    dialog: CountDialog,
    /// What the open question is about; `None` while nothing is asked.
    asked_currency: Option<Currency>,
}

impl TradeMoneyQuestion {
    /// Reads the count window from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        Ok(Self { dialog: CountDialog::open(host)?, asked_currency: None })
    }

    pub fn asked_currency(&self) -> Option<Currency> {
        self.asked_currency
    }

    /// Asks how much of `currency` is to be laid down, at most `limit`. A question still open is replaced.
    pub fn ask(&mut self, host: &mut InterfaceHost, currency: Currency, limit: u32) {
        let title = currency_name(currency, host.texts()).to_owned();
        self.asked_currency = Some(currency);
        self.dialog.ask_amount(host, title, limit);
    }

    /// Takes the question back: the trade is over.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.asked_currency = None;
        self.dialog.close(host);
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what is to be laid down, if the user
    /// said so.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<(Currency, i64)> {
        let answer = self.dialog.handle_event(host, event)?;
        let currency = self.asked_currency.take()?;
        match answer {
            CountAnswer::Count(amount) => Some((currency, i64::from(amount))),
            CountAnswer::Cancel => None,
        }
    }
}

impl ThemedScreen for TradeMoneyQuestion {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.dialog.refresh(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/trade_money_question.rs"]
mod tests;
