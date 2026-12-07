//! The question before an item is used on another one for good: setting a stone into an item, taking the stones
//! out of one (`uiinventory.py` `AttachMetinToItem`, `DetachMetinFromItem`).
//!
//! The old client shows the stone and the item in a window of its own before a stone is set; here both
//! questions use the plain yes / no window with that window's text.

use anyhow::Result;
use hyunasf_ui::InterfaceEvent;

use super::ThemedScreen;
use super::dialog_screen::{DialogAnswer, DialogScreen, QUESTION};
use super::inventory_screen::InventoryAction;
use super::item_drop_question::QuestionedItem;
use crate::interface_host::InterfaceHost;

/// What the user is asked to agree to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemUseQuestionKind {
    /// Setting a stone into an item.
    SetStone,
    /// Taking every stone out of an item.
    RemoveStones,
}

impl ItemUseQuestionKind {
    fn text_key(self) -> &'static str {
        match self {
            Self::SetStone => "ATTACH_METIN_INFO",
            Self::RemoveStones => "REFINE_DO_YOU_SEPARATE_METIN",
        }
    }
}

/// The two items of a question, as they were when it was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestionedItemPair {
    /// The item that is used.
    pub used: QuestionedItem,
    /// The item it is used on.
    pub target: QuestionedItem,
}

pub struct ItemUseQuestion {
    dialog: DialogScreen,
    /// The items the open question is about; `None` while nothing is asked.
    questioned_items: Option<QuestionedItemPair>,
}

impl ItemUseQuestion {
    /// Reads the question's dialog from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        Ok(Self { dialog: DialogScreen::open(host, &QUESTION)?, questioned_items: None })
    }

    /// The items the open question is about.
    pub fn questioned_items(&self) -> Option<QuestionedItemPair> {
        self.questioned_items
    }

    /// Asks the user whether `items.used` is to be used on `items.target`. A question still open is replaced.
    pub fn ask(&mut self, host: &mut InterfaceHost, kind: ItemUseQuestionKind, items: QuestionedItemPair) {
        let message = host.texts().get(kind.text_key()).unwrap_or(kind.text_key()).to_owned();
        self.questioned_items = Some(items);
        self.dialog.ask(host, message);
    }

    /// Takes the question back: one of the items is no longer what it was.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.questioned_items = None;
        self.dialog.close(host);
    }

    /// What the server has to be asked for when the user gives `answer` to the open question; the question is
    /// over either way.
    pub fn answer(&mut self, host: &mut InterfaceHost, answer: DialogAnswer) -> Option<InventoryAction> {
        let items = self.questioned_items.take()?;
        self.dialog.close(host);
        (answer == DialogAnswer::Accept).then_some(InventoryAction::UseItemOnItem { from: items.used.cell, to: items.target.cell })
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what the server has to be
    /// asked for, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<InventoryAction> {
        let answer = self.dialog.handle_event(host, event)?;
        self.answer(host, answer)
    }
}

impl ThemedScreen for ItemUseQuestion {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.dialog.refresh(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/item_use_question.rs"]
mod tests;
