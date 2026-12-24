//! The question before a dragon stone is worn or taken off (`uidragonsoul.py` `__OpenQuestionDialog`). A yes moves the
//! stone; the server does the rest.

use anyhow::Result;
use hyunasf_client::events::ItemPlace;
use hyunasf_ui::InterfaceEvent;

use super::ThemedScreen;
use super::dialog_screen::{DialogAnswer, DialogScreen, QUESTION};
use crate::interface_host::InterfaceHost;

/// What the user is asked to agree to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoneQuestionKind {
    Wear,
    TakeOff,
}

impl StoneQuestionKind {
    /// The two lines of the question.
    fn text_keys(self) -> [&'static str; 2] {
        match self {
            Self::Wear => ["DRAGON_SOUL_EQUIP_WARNING1", "DRAGON_SOUL_EQUIP_WARNING2"],
            Self::TakeOff => ["DRAGON_SOUL_UNEQUIP_WARNING1", "DRAGON_SOUL_UNEQUIP_WARNING2"],
        }
    }
}

/// The stone a question is about, as it was when it was asked, and where it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoneMove {
    pub vnum: u32,
    pub from: ItemPlace,
    pub to: ItemPlace,
}

pub struct DragonSoulQuestion {
    dialog: DialogScreen,
    /// What the open question is about; `None` while nothing is asked.
    asked_move: Option<StoneMove>,
}

impl DragonSoulQuestion {
    /// Reads the question's dialog from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        Ok(Self { dialog: DialogScreen::open(host, &QUESTION)?, asked_move: None })
    }

    pub fn asked_move(&self) -> Option<StoneMove> {
        self.asked_move
    }

    /// Asks the user whether the stone is to go there. A question still open is replaced.
    pub fn ask(&mut self, host: &mut InterfaceHost, kind: StoneQuestionKind, stone_move: StoneMove) {
        let message = kind.text_keys().map(|key| host.texts().get(key).unwrap_or(key)).join("\n");
        self.asked_move = Some(stone_move);
        self.dialog.ask(host, message);
    }

    /// Takes the question back: the stone is no longer where it was.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.asked_move = None;
        self.dialog.close(host);
    }

    /// Acts on something the user did; events of other screens are ignored. Returns the move the user agreed to.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<StoneMove> {
        let answer = self.dialog.handle_event(host, event)?;
        self.asked_move.take().filter(|_| answer == DialogAnswer::Accept)
    }
}

impl ThemedScreen for DragonSoulQuestion {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.dialog.refresh(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/dragon_soul_question.rs"]
mod tests;
