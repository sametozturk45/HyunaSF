//! The question before a costume is broken for the wardrobe: it is gone for good then.

use anyhow::Result;
use hyunasf_ui::InterfaceEvent;

use super::ThemedScreen;
use super::dialog_screen::{DialogAnswer, DialogScreen, QUESTION};
use super::item_drop_question::QuestionedItem;
use crate::game::wardrobe::break_question;
use crate::interface_host::InterfaceHost;

pub struct WardrobeQuestion {
    dialog: DialogScreen,
    /// The costume the open question is about; `None` while nothing is asked.
    asked_costume: Option<QuestionedItem>,
}

impl WardrobeQuestion {
    /// Reads the question's dialog from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        Ok(Self { dialog: DialogScreen::open(host, &QUESTION)?, asked_costume: None })
    }

    pub fn asked_costume(&self) -> Option<QuestionedItem> {
        self.asked_costume
    }

    /// Asks whether the costume is to be broken. A question still open is replaced.
    pub fn ask(&mut self, host: &mut InterfaceHost, costume: QuestionedItem, name: &str) {
        self.asked_costume = Some(costume);
        self.dialog.ask(host, break_question(name));
    }

    /// Takes the question back: the costume is no longer where it was, or the character left.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.asked_costume = None;
        self.dialog.close(host);
    }

    /// Acts on something the user did; events of other screens are ignored. Returns the costume the user agreed to break.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<QuestionedItem> {
        let answer = self.dialog.handle_event(host, event)?;
        self.answer(host, answer)
    }

    /// Ends the question with the user's answer.
    fn answer(&mut self, host: &mut InterfaceHost, answer: DialogAnswer) -> Option<QuestionedItem> {
        self.dialog.close(host);
        self.asked_costume.take().filter(|_| answer == DialogAnswer::Accept)
    }

    /// What the open question says, for runs without a window.
    pub fn message(&self) -> Option<&str> {
        self.asked_costume.map(|_| self.dialog.message())
    }
}

impl ThemedScreen for WardrobeQuestion {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.dialog.refresh(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/wardrobe_question.rs"]
mod tests;
