//! The question a carried item put down on the world raises: throw it onto the ground, destroy it, or keep it
//! (`game.py` `__DropItem`, `RequestDropItem`, `RequestDestroyItem`).
//!
//! The question remembers which item it was asked about and turns the user's answer into what the server has to
//! be asked for. Nothing leaves the inventory before the user has answered.

use anyhow::Result;
use hyunasf_assets::formats::interface_texts::TextArgument;
use hyunasf_ui::InterfaceEvent;

use super::ThemedScreen;
use super::dialog_screen::{DialogAnswer, DialogScreen, ITEM_QUESTION};
use super::inventory_screen::InventoryAction;
use crate::interface_host::InterfaceHost;

/// The question for a single item (`%s`: its name) and for a stack (`%s %d`: its name and how many).
const SINGLE_ITEM_QUESTION_KEY: &str = "HOW_MANY_ITEM_DO_YOU_DROP1";
const ITEM_STACK_QUESTION_KEY: &str = "HOW_MANY_ITEM_DO_YOU_DROP2";

/// The item a question is about, as it was when the question was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestionedItem {
    /// Its cell of the inventory window.
    pub cell: u16,
    pub vnum: u32,
    /// How many the stack holds.
    pub count: u16,
}

pub struct ItemDropQuestion {
    dialog: DialogScreen,
    /// The item the open question is about; `None` while nothing is asked.
    questioned_item: Option<QuestionedItem>,
    /// How many of it would be dropped: the whole stack, or the part of it the user carried.
    dropped_count: u16,
}

impl ItemDropQuestion {
    /// Reads the question's dialog from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        Ok(Self { dialog: DialogScreen::open(host, &ITEM_QUESTION)?, questioned_item: None, dropped_count: 0 })
    }

    /// The item the open question is about.
    pub fn questioned_item(&self) -> Option<QuestionedItem> {
        self.questioned_item
    }

    /// Asks the user what to do with `item`, which is called `item_name`: with `count` of it when the user
    /// carried a part of the stack, else with all of it. A question still open is replaced.
    pub fn ask(&mut self, host: &mut InterfaceHost, item: QuestionedItem, count: Option<u16>, item_name: &str) {
        let dropped_count = count.map_or(item.count, |count| count.min(item.count));
        let (key, arguments) = if dropped_count > 1 { (ITEM_STACK_QUESTION_KEY, vec![TextArgument::Text(item_name), TextArgument::Integer(i64::from(dropped_count))]) } else { (SINGLE_ITEM_QUESTION_KEY, vec![TextArgument::Text(item_name)]) };
        // Without the translation the name alone still says what the buttons are about.
        let message = host.texts().format(key, &arguments).unwrap_or_else(|| item_name.to_owned());
        (self.questioned_item, self.dropped_count) = (Some(item), dropped_count);
        self.dialog.ask(host, message);
    }

    /// Takes the question back: the item it was about is no longer what it was.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.questioned_item = None;
        self.dialog.close(host);
    }

    /// What the server has to be asked for when the user gives `answer` to the open question; the question is
    /// over either way.
    pub fn answer(&mut self, host: &mut InterfaceHost, answer: DialogAnswer) -> Option<InventoryAction> {
        let item = self.questioned_item.take()?;
        self.dialog.close(host);
        match answer {
            DialogAnswer::Accept => Some(InventoryAction::DropItem { cell: item.cell, count: self.dropped_count }),
            DialogAnswer::Destroy => Some(InventoryAction::DestroyItem { cell: item.cell }),
            DialogAnswer::Cancel => None,
        }
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what the server has to be
    /// asked for, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<InventoryAction> {
        let answer = self.dialog.handle_event(host, event)?;
        self.answer(host, answer)
    }
}

impl ThemedScreen for ItemDropQuestion {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.dialog.refresh(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/item_drop_question.rs"]
mod tests;
