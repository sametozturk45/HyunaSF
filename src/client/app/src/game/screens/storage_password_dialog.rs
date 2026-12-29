//! The two windows for the password of the account's storages: the one that asks for it before a storage opens
//! (`uisafebox.py` `PasswordDialog`) and the one that changes it (`ChangePasswordDialog`).
//!
//! What is typed is drawn as stars and forgotten as soon as a window closes. Both answer with the chat line for the server.

use anyhow::Result;
use hyunasf_client::storage::StorageKind;
use hyunasf_ui::{InputRule, InterfaceEvent, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::game::storage::{MAXIMUM_PASSWORD_LENGTH, PasswordRefusal, password_change_line, password_line};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Names of the two screens' theme files.
pub const PASSWORD_SCREEN_NAME: &str = "storage-password";
pub const CHANGE_SCREEN_NAME: &str = "storage-password-change";
const ACCEPT_ID: &str = "accept";
const CANCEL_ID: &str = "cancel";
/// The input of the window that asks for the password, and the text that says what for. A theme may leave the text out.
const PASSWORD_ID: &str = "password";
const DESCRIPTION_ID: &str = "description";
/// The inputs of the window that changes the password, in the order the Enter key goes through them.
const OLD_PASSWORD_ID: &str = "old-password";
const NEW_PASSWORD_ID: &str = "new-password";
const NEW_PASSWORD_AGAIN_ID: &str = "new-password-again";
const CHANGE_INPUT_IDS: [&str; 3] = [OLD_PASSWORD_ID, NEW_PASSWORD_ID, NEW_PASSWORD_AGAIN_ID];
/// The two halves of the sentence that says what the password is for.
const SAFEBOX_DESCRIPTION_KEYS: [&str; 2] = ["PASSWORD_DESC_1", "PASSWORD_DESC_2"];
const MALL_DESCRIPTION_KEYS: [&str; 2] = ["MALL_PASSWORD_DESC1", "MALL_PASSWORD_DESC2"];

const PASSWORD_RULE: InputRule = InputRule { maximum_length: MAXIMUM_PASSWORD_LENGTH, digits_only: false, is_secret: true };

/// Shows a window where its theme puts it, in front of everything and with empty inputs; the first one has the keyboard.
fn show_empty(host: &mut InterfaceHost, handle: ScreenHandle, input_ids: &[&str]) {
    if let Some(view) = host.desktop.view_mut(handle) {
        view.set_offset([0.0, 0.0]);
        input_ids.iter().for_each(|id| view.set_text(id, ""));
    }
    host.desktop.set_shown(handle, false);
    host.desktop.set_shown(handle, true);
    if let Some(first) = input_ids.first() {
        host.desktop.focus_input(handle, first);
    }
}

/// Hides a window and forgets what was typed.
fn hide_emptied(host: &mut InterfaceHost, handle: ScreenHandle, input_ids: &[&str]) {
    if let Some(view) = host.desktop.view_mut(handle) {
        input_ids.iter().for_each(|id| view.set_text(id, ""));
    }
    host.desktop.set_shown(handle, false);
}

fn typed(host: &InterfaceHost, handle: ScreenHandle, id: &str) -> String {
    host.desktop.view(handle).and_then(|view| view.text(id)).unwrap_or_default().to_owned()
}

pub struct StoragePasswordDialog {
    handle: ScreenHandle,
    /// The storage the password is asked for; `None` while nothing is asked.
    asked_kind: Option<StorageKind>,
}

impl StoragePasswordDialog {
    /// What a theme has to give this window.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: PASSWORD_SCREEN_NAME, required_ids: vec![PASSWORD_ID, ACCEPT_ID, CANCEL_ID] }
    }

    /// Reads the window from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let dialog = Self { handle, asked_kind: None };
        dialog.refresh(host);
        Ok(dialog)
    }

    pub fn asked_kind(&self) -> Option<StorageKind> {
        self.asked_kind
    }

    /// Asks for the password of the storage `kind`. A question still open is replaced.
    pub fn ask(&mut self, host: &mut InterfaceHost, kind: StorageKind) {
        self.asked_kind = Some(kind);
        self.refresh(host);
        show_empty(host, self.handle, &[PASSWORD_ID]);
    }

    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.asked_kind = None;
        hide_emptied(host, self.handle, &[PASSWORD_ID]);
    }

    /// Acts on something the user did; events of other screens are ignored. Returns the line that opens the storage, if
    /// the user entered a password. With nothing entered the window goes on asking.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<String> {
        let is_accepted = match event {
            InterfaceEvent::InputAccepted { screen, .. } if *screen == self.handle => true,
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => match host.desktop.view(self.handle)?.id_of(*button)? {
                ACCEPT_ID => true,
                CANCEL_ID => false,
                _ => return None,
            },
            InterfaceEvent::ScreenHidden { screen } if *screen == self.handle => false,
            _ => return None,
        };
        let line = self.asked_kind.filter(|_| is_accepted).and_then(|kind| password_line(kind, &typed(host, self.handle, PASSWORD_ID)));
        if is_accepted && line.is_none() {
            show_empty(host, self.handle, &[PASSWORD_ID]);
        } else {
            self.withdraw(host);
        }
        line
    }
}

impl ThemedScreen for StoragePasswordDialog {
    fn refresh(&self, host: &mut InterfaceHost) {
        let keys = if self.asked_kind == Some(StorageKind::Mall) { MALL_DESCRIPTION_KEYS } else { SAFEBOX_DESCRIPTION_KEYS };
        let description = keys.map(|key| host.texts().get(key).unwrap_or(key)).join(" ");
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_input_rule(PASSWORD_ID, PASSWORD_RULE);
            view.set_text(DESCRIPTION_ID, description);
        }
    }
}

/// How the user ended the window that changes the password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordChange {
    /// The server is asked with this chat line.
    Ask { line: String },
    /// The player is told why nothing is changed; the window stays open.
    Refused(PasswordRefusal),
}

pub struct StoragePasswordChangeDialog {
    handle: ScreenHandle,
}

impl StoragePasswordChangeDialog {
    /// What a theme has to give this window.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: CHANGE_SCREEN_NAME, required_ids: CHANGE_INPUT_IDS.into_iter().chain([ACCEPT_ID, CANCEL_ID]).collect() }
    }

    /// Reads the window from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let dialog = Self { handle };
        dialog.refresh(host);
        Ok(dialog)
    }

    pub fn ask(&self, host: &mut InterfaceHost) {
        show_empty(host, self.handle, &CHANGE_INPUT_IDS);
    }

    pub fn withdraw(&self, host: &mut InterfaceHost) {
        hide_emptied(host, self.handle, &CHANGE_INPUT_IDS);
    }

    /// Acts on something the user did; events of other screens are ignored. The Enter key goes on to the next input and
    /// accepts in the last one.
    pub fn handle_event(&self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<PasswordChange> {
        match event {
            InterfaceEvent::InputAccepted { screen, input } if *screen == self.handle => {
                let id = host.desktop.view(self.handle)?.id_of(*input)?;
                let next_id = CHANGE_INPUT_IDS.iter().skip_while(|input_id| **input_id != id).nth(1).copied();
                if let Some(next_id) = next_id {
                    host.desktop.focus_input(self.handle, next_id);
                    return None;
                }
            }
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => match host.desktop.view(self.handle)?.id_of(*button)? {
                ACCEPT_ID => {}
                CANCEL_ID => {
                    self.withdraw(host);
                    return None;
                }
                _ => return None,
            },
            InterfaceEvent::ScreenHidden { screen } if *screen == self.handle => {
                self.withdraw(host);
                return None;
            }
            _ => return None,
        }
        let [old, new, new_again] = CHANGE_INPUT_IDS.map(|id| typed(host, self.handle, id));
        Some(match password_change_line(&old, &new, &new_again) {
            Ok(line) => {
                self.withdraw(host);
                PasswordChange::Ask { line }
            }
            Err(refusal) => {
                // What was wrong is typed anew.
                let (wrong_ids, first_id): (&[&str], &str) = if refusal == PasswordRefusal::WrongOld { (&[OLD_PASSWORD_ID], OLD_PASSWORD_ID) } else { (&[NEW_PASSWORD_ID, NEW_PASSWORD_AGAIN_ID], NEW_PASSWORD_ID) };
                if let Some(view) = host.desktop.view_mut(self.handle) {
                    wrong_ids.iter().for_each(|id| view.set_text(id, ""));
                }
                host.desktop.focus_input(self.handle, first_id);
                PasswordChange::Refused(refusal)
            }
        })
    }
}

impl ThemedScreen for StoragePasswordChangeDialog {
    fn refresh(&self, host: &mut InterfaceHost) {
        if let Some(view) = host.desktop.view_mut(self.handle) {
            for id in CHANGE_INPUT_IDS {
                view.set_input_rule(id, PASSWORD_RULE);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/storage_password_dialog.rs"]
mod tests;
