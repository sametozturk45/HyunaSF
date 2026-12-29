//! A look into a chest of the inventory (`uichestdrop.py`): which chest, what it can give, which page of that is open and how
//! many chests are to be opened at once. Knows nothing of windows and packets.
//!
//! Two differences from the old client: the look ends when the chest is no longer where it was, and the number follows the stack
//! when that grows or shrinks (the script keeps both until the button is pressed).

use hyunasf_client::chest::{CONTENTS_PAGE_CELL_COUNT, ChestContents, ChestItem, OPEN_AT_ONCE_LIMIT};

/// What the player is told instead of seeing an empty window. The old client's sentence is written into its script, in Romanian.
pub const UNKNOWN_CONTENTS_TEXT: &str = "Bu sandığın içeriği tanımlı değil.";

/// A look into the chest in one cell of the inventory window.
#[derive(Debug, Clone, PartialEq)]
pub struct ChestLook {
    /// The cell of the inventory window the chest lies in.
    pub cell: u16,
    pub vnum: u32,
    /// How many of it lie there.
    pub stack: u16,
    /// What the chest can give; `None` until the server has answered.
    contents: Option<Vec<ChestItem>>,
    /// The open page of the contents, counted from 0.
    page: u8,
    /// How far the slider for the number of chests was moved, from 0 to 1.
    share: f32,
}

impl ChestLook {
    pub fn new(cell: u16, vnum: u32, stack: u16) -> Self {
        Self { cell, vnum, stack, contents: None, page: 0, share: 0.0 }
    }

    /// Takes the server's answer; one about another kind of chest (the player has looked into two, one after the other) is
    /// left alone. Returns whether it was taken.
    pub fn take_contents(&mut self, contents: &ChestContents) -> bool {
        let is_about_this = contents.chest_vnum == self.vnum;
        if is_about_this {
            self.contents = Some(contents.items.clone());
            self.page = 0;
        }
        is_about_this
    }

    /// What the chest can give, as far as the server has said it.
    pub fn items(&self) -> &[ChestItem] {
        self.contents.as_deref().unwrap_or_default()
    }

    /// The server has said that nobody knows what is in the chest.
    pub fn is_known_to_be_empty(&self) -> bool {
        self.contents.as_ref().is_some_and(Vec::is_empty)
    }

    pub fn page_count(&self) -> u8 {
        self.items().iter().map(|item| item.page + 1).max().unwrap_or(1)
    }

    pub fn page(&self) -> u8 {
        self.page
    }

    /// Turns to the page after the open one, or before it, if there is one.
    pub fn turn_page(&mut self, is_forward: bool) {
        self.page = if is_forward { (self.page + 1).min(self.page_count() - 1) } else { self.page.saturating_sub(1) };
    }

    pub fn share(&self) -> f32 {
        self.share
    }

    pub fn set_share(&mut self, share: f32) {
        self.share = share.clamp(0.0, 1.0);
    }

    /// How many chests are to be opened: the slider's share of the stack, at least one (`OnChangeOpenAmount`).
    pub fn amount(&self) -> u16 {
        let openable = self.stack.min(OPEN_AT_ONCE_LIMIT);
        ((self.share * f32::from(openable)) as u16).clamp(1, openable.max(1))
    }
}

/// The cell `item` has when the pages of the contents are counted through.
pub fn cell_over_all_pages(item: &ChestItem) -> u16 {
    first_cell_of_page(item.page) + u16::from(item.cell)
}

/// The first cell of the page `page` when the pages are counted through.
pub fn first_cell_of_page(page: u8) -> u16 {
    u16::from(page) * u16::from(CONTENTS_PAGE_CELL_COUNT)
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/chest.rs"]
mod tests;
