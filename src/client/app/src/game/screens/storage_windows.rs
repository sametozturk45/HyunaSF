//! The windows of the account's storages together: the safebox, the mall and the two for their password
//! (`interfacemodule.py`: `AskSafeboxPassword`, `OpenSafeboxWindow`, `CommandCloseSafebox` and the same of the mall).
//!
//! What has to happen outside comes back as a [`StorageOrder`].

use anyhow::Result;
use glam::Vec2;
use hyunasf_client::events::ItemPlace;
use hyunasf_client::storage::{StorageKind, StorageNotice, StorageRequest};
use hyunasf_ui::{CellAddress, InterfaceEvent};

use super::ThemedScreen;
use super::inventory_screen::InventoryItem;
use super::storage_password_dialog::{PasswordChange, StoragePasswordChangeDialog, StoragePasswordDialog};
use super::storage_screen::{StorageScreen, StorageWish};
use crate::game::shop::has_walked_away;
use crate::game::storage::{MALL_TAKES_NOTHING_TEXT, StorageCommand, StoredItem, closing_line, opening_line, wrong_password_text};
use crate::interface_host::InterfaceHost;

const KINDS: [StorageKind; 2] = [StorageKind::Safebox, StorageKind::Mall];

/// What has to happen outside the windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageOrder {
    /// The server is told this in the chat.
    Say(String),
    Ask(StorageRequest),
    /// The chat tells the player this.
    Tell(String),
    /// A popup tells the player this.
    Warn(String),
}

pub struct StorageWindows {
    /// In the order of [`KINDS`].
    screens: [StorageScreen; 2],
    /// Where the character stood when each storage opened (`USE_SAFEBOX_LIMIT_RANGE`).
    opened_at: [Option<Vec2>; 2],
    password_dialog: StoragePasswordDialog,
    password_change_dialog: StoragePasswordChangeDialog,
}

fn index_of(kind: StorageKind) -> usize {
    match kind {
        StorageKind::Safebox => 0,
        StorageKind::Mall => 1,
    }
}

impl StorageWindows {
    /// Reads the windows from the theme in use; none is shown.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let screens = [StorageScreen::open(host, KINDS[0])?, StorageScreen::open(host, KINDS[1])?];
        Ok(Self { screens, opened_at: [None; 2], password_dialog: StoragePasswordDialog::open(host)?, password_change_dialog: StoragePasswordChangeDialog::open(host)? })
    }

    pub fn is_open(&self, kind: StorageKind) -> bool {
        self.screens[index_of(kind)].storage().is_some()
    }

    /// The server said something about a storage while the character stood at `position`.
    pub fn notice(&mut self, host: &mut InterfaceHost, notice: &StorageNotice, position: Vec2) -> Option<StorageOrder> {
        let kind = match notice {
            StorageNotice::Opened { kind, .. } | StorageNotice::ItemPlaced { kind, .. } | StorageNotice::ItemRemoved { kind, .. } => *kind,
            StorageNotice::WrongPassword => return Some(StorageOrder::Warn(wrong_password_text(host.texts()))),
        };
        if matches!(notice, StorageNotice::Opened { .. }) {
            self.opened_at[index_of(kind)] = Some(position);
            self.password_dialog.withdraw(host);
        }
        self.screens[index_of(kind)].apply(host, notice);
        None
    }

    /// The server has the client do something with a command line.
    pub fn obey(&mut self, host: &mut InterfaceHost, command: StorageCommand) {
        match command {
            // The password of a storage that is open already is of no use.
            StorageCommand::AskForPassword(kind) if self.is_open(kind) => {}
            StorageCommand::AskForPassword(kind) => self.password_dialog.ask(host, kind),
            StorageCommand::Close(kind) => self.withdraw(host, kind),
        }
    }

    /// Hides the window of a storage without telling the server.
    fn withdraw(&mut self, host: &mut InterfaceHost, kind: StorageKind) {
        self.opened_at[index_of(kind)] = None;
        self.screens[index_of(kind)].withdraw(host);
        if kind == StorageKind::Safebox {
            self.password_change_dialog.withdraw(host);
        }
    }

    /// Ends the visit to a storage, however the player did it: the server has to be told.
    fn leave(&mut self, host: &mut InterfaceHost, kind: StorageKind) -> StorageOrder {
        self.withdraw(host, kind);
        StorageOrder::Say(closing_line(kind).to_owned())
    }

    /// Opens the storage `kind`, or closes it when it is open (what the mall button of the inventory does).
    pub fn toggle(&mut self, host: &mut InterfaceHost, kind: StorageKind) -> StorageOrder {
        if self.is_open(kind) { self.leave(host, kind) } else { StorageOrder::Say(opening_line(kind).to_owned()) }
    }

    /// Hides every window: the character leaves the place, and the server forgets its storages by itself.
    pub fn forget_everything(&mut self, host: &mut InterfaceHost) {
        KINDS.into_iter().for_each(|kind| self.withdraw(host, kind));
        self.password_dialog.withdraw(host);
    }

    /// The character stands at `position` now: a storage it walked away from closes.
    pub fn character_is_at(&mut self, host: &mut InterfaceHost, position: Vec2) -> Vec<StorageOrder> {
        let left_kinds: Vec<StorageKind> = KINDS.into_iter().filter(|kind| self.opened_at[index_of(*kind)].is_some_and(|opened_at| has_walked_away(opened_at, position))).collect();
        left_kinds.into_iter().map(|kind| self.leave(host, kind)).collect()
    }

    /// Acts on something the user did. `place_at` says which place of the character's own windows lies at an address.
    /// Returns what has to happen for it, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent, place_at: impl Fn(&InterfaceHost, CellAddress) -> Option<ItemPlace>) -> Option<StorageOrder> {
        if let Some(line) = self.password_dialog.handle_event(host, event) {
            return Some(StorageOrder::Say(line));
        }
        match self.password_change_dialog.handle_event(host, event) {
            Some(PasswordChange::Ask { line }) => return Some(StorageOrder::Say(line)),
            Some(PasswordChange::Refused(refusal)) => return Some(StorageOrder::Warn(refusal.text(host.texts()))),
            None => {}
        }
        for kind in KINDS {
            match self.screens[index_of(kind)].handle_event(host, event, &place_at) {
                Some(StorageWish::Ask(request)) => return Some(StorageOrder::Ask(request)),
                Some(StorageWish::RefuseToStore) => return Some(StorageOrder::Tell(MALL_TAKES_NOTHING_TEXT.to_owned())),
                Some(StorageWish::Leave) => return Some(self.leave(host, kind)),
                Some(StorageWish::ChangePassword) => {
                    self.password_change_dialog.ask(host);
                    return None;
                }
                None => {}
            }
        }
        None
    }

    /// Shows what lies in the open storages, each item as `look` makes it look.
    pub fn show_items(&mut self, host: &mut InterfaceHost, look: impl Fn(&InterfaceHost, &[StoredItem]) -> Vec<InventoryItem>) {
        for screen in &mut self.screens {
            let items = screen.storage().map(|storage| look(host, storage.items())).unwrap_or_default();
            screen.set_items(host, items);
        }
    }

    /// The windows in one line, for runs without one.
    pub fn summary(&self) -> String {
        let question = match self.password_dialog.asked_kind() {
            Some(StorageKind::Safebox) => " · soru: depo parolası",
            Some(StorageKind::Mall) => " · soru: nesne market parolası",
            None => "",
        };
        format!("{} · nesne market {}{question}", self.screens[0].summary(), self.screens[1].summary())
    }
}

impl ThemedScreen for StorageWindows {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.screens.iter().for_each(|screen| screen.refresh(host));
        self.password_dialog.refresh(host);
        self.password_change_dialog.refresh(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/storage_windows.rs"]
mod tests;
