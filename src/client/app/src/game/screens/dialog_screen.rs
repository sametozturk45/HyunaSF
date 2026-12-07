//! The small windows that say something and wait for an answer: a question with its buttons ("do you want to
//! throw this away?"), a notice with a single button. They are the old client's `uiCommon.QuestionDialog*` and
//! `PopupDialog`.
//!
//! One screen logic serves all of them: a [`DialogKind`] names the theme files and which button means which
//! answer. Whoever asks keeps what the question was about; the dialog only shows the message and reports the
//! answer.

use anyhow::Result;
use hyunasf_ui::{InterfaceEvent, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// The text that carries the dialog's message.
const MESSAGE_ID: &str = "message";

/// What the user answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAnswer {
    Accept,
    /// The third button of the item question: throw the item away for good.
    Destroy,
    /// The refusing button, the Escape key, or the dialog taken back by whoever asked.
    Cancel,
}

/// One sort of dialog: its theme files and what its buttons mean.
#[derive(Debug, PartialEq, Eq)]
pub struct DialogKind {
    /// Name of the screen's theme files.
    pub screen_name: &'static str,
    /// The id of every button and the answer a click on it gives.
    answer_buttons: &'static [(&'static str, DialogAnswer)],
}

/// "Do you want to drop this item?": drop it, destroy it, or keep it (`uiCommon.QuestionDialogItem`).
pub const ITEM_QUESTION: DialogKind = DialogKind { screen_name: "item-question", answer_buttons: &[("accept", DialogAnswer::Accept), ("destroy", DialogAnswer::Destroy), ("cancel", DialogAnswer::Cancel)] };
/// A question answered with yes or no (`uiCommon.QuestionDialog`).
pub const QUESTION: DialogKind = DialogKind { screen_name: "question", answer_buttons: &[("accept", DialogAnswer::Accept), ("cancel", DialogAnswer::Cancel)] };
/// A notice with a single button (`uiCommon.PopupDialog`).
pub const POPUP: DialogKind = DialogKind { screen_name: "popup", answer_buttons: &[("accept", DialogAnswer::Accept)] };
/// Every sort of dialog the game opens.
pub const DIALOG_KINDS: [&DialogKind; 3] = [&ITEM_QUESTION, &QUESTION, &POPUP];

pub struct DialogScreen {
    handle: ScreenHandle,
    kind: &'static DialogKind,
    /// What the dialog says, as last asked.
    message: String,
}

impl DialogScreen {
    /// What a theme has to give a dialog of this kind.
    pub fn contract(kind: &DialogKind) -> ScreenContract {
        ScreenContract { screen_name: kind.screen_name, required_ids: std::iter::once(MESSAGE_ID).chain(kind.answer_buttons.iter().map(|(id, _)| *id)).collect() }
    }

    /// Reads the dialog from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost, kind: &'static DialogKind) -> Result<Self> {
        let contract = Self::contract(kind);
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        Ok(Self { handle, kind, message: String::new() })
    }

    /// What the dialog says, as last asked.
    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// Shows the dialog with `message`, in front of everything and where its theme puts it (the old client
    /// centers a dialog every time it opens, wherever the user dragged it the last time).
    pub fn ask(&mut self, host: &mut InterfaceHost, message: String) {
        self.message = message;
        self.refresh(host);
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_offset([0.0, 0.0]);
        }
        // A dialog that is already open comes to the front again only by being shown anew.
        host.desktop.set_shown(self.handle, false);
        host.desktop.set_shown(self.handle, true);
    }

    /// Hides the dialog without an answer.
    pub fn close(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, false);
    }

    /// The answer the user gave with `event`, if it is one: a click on one of the dialog's buttons, or the
    /// Escape key (which refuses). The dialog is hidden by then. Events of other screens are ignored.
    pub fn handle_event(&self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<DialogAnswer> {
        match event {
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => {
                let id = host.desktop.view(self.handle)?.id_of(*button)?;
                let answer = self.kind.answer_buttons.iter().find(|(button_id, _)| *button_id == id).map(|(_, answer)| *answer)?;
                self.close(host);
                Some(answer)
            }
            InterfaceEvent::ScreenHidden { screen } if *screen == self.handle => Some(DialogAnswer::Cancel),
            _ => None,
        }
    }
}

impl ThemedScreen for DialogScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_text(MESSAGE_ID, self.message.clone());
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/dialog_screen.rs"]
mod tests;
