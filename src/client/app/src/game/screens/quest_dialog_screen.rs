//! The window a quest talks to the player in (`uiquest.py` `QuestDialog`): the lines of a page, and under them
//! what the player can answer with.
//!
//! What it shows comes whole from a [`DialoguePage`]; this logic only puts the page into the parts of the theme
//! and turns what the user does into an answer ([`DialogueAnswer`]). Every answer closes the window; when the
//! talk goes on the server sends the next page, which opens it again.
//!
//! What a theme has to give it:
//!
//! * the list [`DIALOGUE_LIST_ID`] with the row templates [`LINE_TEMPLATE`] (a line of the page; the row has the
//!   class [`CENTERED_CLASS`] when the line stands in the middle, and its own text color when the quest colored
//!   it) and [`CHOICE_TEMPLATE`] (a button with a [`CHOICE_TITLE_CLASS`] text: an entry of a choice);
//! * the buttons [`NEXT_ID`], [`DONE_ID`] and [`CANCEL_ID`], of which the page's one is shown;
//! * the input [`INPUT_ID`], shown while the page asks for a text (inside [`INPUT_SLOT_ID`], when the theme has
//!   that part around it).
//!
//! It may also have the scroll bar [`SCROLL_BAR`] for pages longer than the list.
//!
//! Different from the old window: the entries of a choice are rows of the list after the lines (a long choice is
//! scrolled, not paged eight at a time), and the button stands where the theme puts it, not right under the
//! last line.

use anyhow::Result;
use hyunasf_ui::{InputRule, InterfaceEvent, ListRow, ScreenHandle, ScreenRole, ScrollBarParts};

use super::ThemedScreen;
use crate::game::quest_dialogue::{DialogueAnswer, DialogueButton, DialoguePage, DialogueReply, MAXIMUM_INPUT_LENGTH, PLAIN_LINE_COLOR};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "quest-dialog";
/// The list the lines and the entries of a choice stand in.
pub const DIALOGUE_LIST_ID: &str = "dialogue";
/// The first classes of the list's row templates.
pub const LINE_TEMPLATE: &str = "line";
pub const CHOICE_TEMPLATE: &str = "choice";
/// The class of the text of a choice row.
pub const CHOICE_TITLE_CLASS: &str = "title";
/// On the row of a line that stands in the middle of the window.
pub const CENTERED_CLASS: &str = "centered";
/// The buttons under the text; the page says which one it has.
pub const NEXT_ID: &str = "next";
pub const DONE_ID: &str = "done";
pub const CANCEL_ID: &str = "cancel";
const BUTTON_IDS: [(&str, DialogueButton); 3] = [(NEXT_ID, DialogueButton::Next), (DONE_ID, DialogueButton::Done), (CANCEL_ID, DialogueButton::Cancel)];
/// The input for the text a page asks for, and the part a theme may put around it.
pub const INPUT_ID: &str = "answer-input";
pub const INPUT_SLOT_ID: &str = "answer-input-slot";
/// The scroll bar of the list.
pub const SCROLL_BAR: ScrollBarParts<'static> = ScrollBarParts { bar: "dialogue-scroll-bar", handle: "dialogue-scroll-bar-handle", up_button: Some("dialogue-scroll-bar-up"), down_button: Some("dialogue-scroll-bar-down") };

/// The rows of the list for `page`: its lines, then the entries of its choice.
fn rows(page: &DialoguePage) -> Vec<ListRow> {
    let lines = page.lines.iter().map(|line| {
        let row = ListRow::new(LINE_TEMPLATE).with_text(LINE_TEMPLATE, line.text.clone()).with_class(CENTERED_CLASS, line.is_centered);
        // A line nobody colored has the color the theme gives its lines.
        if line.color == PLAIN_LINE_COLOR { row } else { row.with_text_color(LINE_TEMPLATE, [line.color[0], line.color[1], line.color[2], u8::MAX]) }
    });
    let choices = page.choices.iter().map(|choice| ListRow::new(CHOICE_TEMPLATE).with_text(CHOICE_TITLE_CLASS, choice.clone()));
    lines.chain(choices).collect()
}

pub struct QuestDialogScreen {
    handle: ScreenHandle,
    /// The page the window shows; `None` while it is closed.
    page: Option<DialoguePage>,
}

impl QuestDialogScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![DIALOGUE_LIST_ID, NEXT_ID, DONE_ID, CANCEL_ID, INPUT_ID] }
    }

    /// Reads the window from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        Ok(Self { handle, page: None })
    }

    /// The page the window shows right now.
    pub fn page(&self) -> Option<&DialoguePage> {
        self.page.as_ref()
    }

    /// Shows `page`, in front of everything and where the theme puts the window, from its first line. A page
    /// that was still open is gone without an answer: the server has moved on.
    pub fn show(&mut self, host: &mut InterfaceHost, page: DialoguePage) {
        let asks_text = page.asks_text;
        self.page = Some(page);
        self.refresh(host);
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_text(INPUT_ID, "");
            view.set_list_scroll(DIALOGUE_LIST_ID, 0.0);
            view.set_offset([0.0, 0.0]);
        }
        // A window that is already open comes to the front again only by being shown anew.
        host.desktop.set_shown(self.handle, false);
        host.desktop.set_shown(self.handle, true);
        if asks_text {
            host.desktop.focus_input(self.handle, INPUT_ID);
        }
    }

    /// Closes the window without an answer (the talk ended some other way: the character left the map).
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.page = None;
        host.desktop.set_shown(self.handle, false);
    }

    /// Answers the open page with `answer` and closes the window. Returns what the server has to be told;
    /// `None` when no page is open.
    pub fn answer(&mut self, host: &mut InterfaceHost, answer: DialogueAnswer) -> Option<Vec<DialogueReply>> {
        let page = self.page.take()?;
        let typed_text = host.desktop.view(self.handle).and_then(|view| view.text(INPUT_ID)).unwrap_or_default().to_owned();
        host.desktop.set_shown(self.handle, false);
        Some(page.replies_to(answer, &typed_text))
    }

    /// Whether the Enter key answers the open page: it presses the button of a page without a choice
    /// (`QuestDialog.OnKeyDown`).
    pub fn takes_enter_key(&self) -> bool {
        self.page.as_ref().is_some_and(|page| page.button.is_some() && page.choices.is_empty())
    }

    /// What the user answered with `event`, if it is an answer; the window is closed by then. Events of other
    /// screens are ignored. Returns what the server has to be told.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<Vec<DialogueReply>> {
        let page = self.page.as_ref()?;
        let answer = match event {
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => {
                let view = host.desktop.view(self.handle)?;
                match view.id_of(*button) {
                    Some(id) if BUTTON_IDS.iter().any(|(button_id, _)| *button_id == id) => DialogueAnswer::Button,
                    // The entries of the choice follow the lines in the list.
                    _ => {
                        let (_, row_number) = view.list_row_of(*button).filter(|(list_id, _)| *list_id == DIALOGUE_LIST_ID)?;
                        DialogueAnswer::Choice(row_number.checked_sub(page.lines.len())?)
                    }
                }
            }
            // The Enter key in the input hands the text in.
            InterfaceEvent::InputAccepted { screen, .. } if *screen == self.handle => DialogueAnswer::Button,
            InterfaceEvent::ScreenHidden { screen } if *screen == self.handle => DialogueAnswer::Close,
            _ => return None,
        };
        self.answer(host, answer)
    }
}

impl ThemedScreen for QuestDialogScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.bind_scroll_bar(DIALOGUE_LIST_ID, SCROLL_BAR);
        view.set_input_rule(INPUT_ID, InputRule { maximum_length: MAXIMUM_INPUT_LENGTH, ..InputRule::default() });
        let (button, asks_text) = self.page.as_ref().map_or((None, false), |page| (page.button, page.asks_text));
        for (id, kind) in BUTTON_IDS {
            view.set_hidden(id, button != Some(kind));
        }
        for id in [INPUT_ID, INPUT_SLOT_ID] {
            view.set_hidden(id, !asks_text);
        }
        view.set_list_rows(DIALOGUE_LIST_ID, self.page.as_ref().map(rows).unwrap_or_default());
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/quest_dialog_screen.rs"]
mod tests;
