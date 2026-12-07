//! Taking a part of a stack: a click on a stack with the split key held asks how many, and that many are then
//! carried at the pointer (`uiinventory.py` `SelectItemSlot` / `OnPickItem`).

use anyhow::Result;
use hyunasf_ui::{CellAddress, InterfaceEvent};

use super::ThemedScreen;
use super::count_dialog::{CountAnswer, CountDialog};
use super::item_drop_question::QuestionedItem;
use crate::interface_host::InterfaceHost;

/// The heading of the count window while it asks for a part of a stack.
const TITLE_KEY: &str = "PICK_ITEM_TITLE";

/// A part of a stack the user chose to carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackPart {
    /// The cell of the slot part the stack lies in.
    pub from: CellAddress,
    /// How many of the stack; `None` for all of it.
    pub count: Option<u32>,
}

pub struct ItemSplitQuestion {
    dialog: CountDialog,
    /// The stack the open question is about and where the user clicked it; `None` while nothing is asked.
    asked_stack: Option<(CellAddress, QuestionedItem)>,
}

impl ItemSplitQuestion {
    /// Reads the count window from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        Ok(Self { dialog: CountDialog::open(host)?, asked_stack: None })
    }

    /// The stack the open question is about.
    pub fn asked_item(&self) -> Option<QuestionedItem> {
        self.asked_stack.map(|(_, item)| item)
    }

    /// Asks how many of the stack `item`, which the user clicked at `from`, are to be carried. A question still
    /// open is replaced.
    pub fn ask(&mut self, host: &mut InterfaceHost, from: CellAddress, item: QuestionedItem) {
        let title = host.texts().get(TITLE_KEY).unwrap_or(TITLE_KEY).to_owned();
        self.asked_stack = Some((from, item));
        self.dialog.ask(host, title, u32::from(item.count));
    }

    /// Takes the question back: the stack it was about is no longer what it was.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.asked_stack = None;
        self.dialog.close(host);
    }

    /// The part of the asked stack `answer` chooses; the question is over either way.
    pub fn answer(&mut self, host: &mut InterfaceHost, answer: CountAnswer) -> Option<StackPart> {
        let (from, item) = self.asked_stack.take()?;
        self.dialog.close(host);
        match answer {
            CountAnswer::Count(count) => Some(StackPart { from, count: Some(count).filter(|count| *count < u32::from(item.count)) }),
            CountAnswer::Cancel => None,
        }
    }

    /// Acts on something the user did; events of other screens are ignored. Returns the part of the stack that
    /// is to be carried now, if the user chose one.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<StackPart> {
        let answer = self.dialog.handle_event(host, event)?;
        self.answer(host, answer)
    }
}

impl ThemedScreen for ItemSplitQuestion {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.dialog.refresh(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/item_split_question.rs"]
mod tests;
