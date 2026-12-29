//! The storages of the account, the safebox and the mall (`PythonSafeBox.cpp`, `uisafebox.py`): what lies in an open one,
//! the chat lines that open and close them, and which passwords can be asked for. Knows nothing of windows and packets.
//!
//! The server keeps the storages: an item put in, taken out or moved shows only once the server says so.

use hyunasf_assets::formats::interface_texts::{InterfaceTexts, TextArgument};
use hyunasf_client::events::ItemProperties;
use hyunasf_client::storage::StorageKind;

/// Columns of a storage, and rows of one page of it (`SAFEBOX_SLOT_X_COUNT`, `SAFEBOX_SLOT_Y_COUNT`).
const COLUMN_COUNT: u8 = 5;
const PAGE_ROW_COUNT: u8 = 9;
/// Cells of one page (`SAFEBOX_PAGE_SIZE`).
pub const PAGE_CELL_COUNT: u16 = COLUMN_COUNT as u16 * PAGE_ROW_COUNT as u16;
/// The most pages a storage has.
pub const PAGE_COUNT: usize = 3;
/// The longest password (`SAFEBOX_PASSWORD_MAX_LEN`).
pub const MAXIMUM_PASSWORD_LENGTH: usize = 6;

/// What the player is told: a wrong password, two different new ones, a new one that is empty or has other characters than
/// letters and digits, and that nothing can be put into the mall.
const WRONG_PASSWORD_KEY: &str = "SAFEBOX_ERROR";
const DIFFERENT_PASSWORDS_KEY: &str = "SAFEBOX_WRONG_PASSWORD";
const SHORT_PASSWORD_KEY: &str = "SAFEBOX_UNAVILABLE_PASSWORD_02";
const ODD_PASSWORD_KEY: &str = "SAFEBOX_UNAVILABLE_PASSWORD_05";
/// The old client says "there is no room" (`MALL_CANNOT_INSERT`), which is not the reason.
pub const MALL_TAKES_NOTHING_TEXT: &str = "Nesne Marketi Deposu'na eşya konmaz.";

/// The line that asks the server to open the storage; it asks back for the password when there is one.
///
/// The old client's button asks for the mall with `/click_mall`, after which the password is always asked for.
pub fn opening_line(kind: StorageKind) -> &'static str {
    match kind {
        StorageKind::Safebox => "/safebox_open",
        StorageKind::Mall => "/mall_open",
    }
}

/// The line that tells the server that the player closed the storage.
pub fn closing_line(kind: StorageKind) -> &'static str {
    match kind {
        StorageKind::Safebox => "/safebox_close",
        StorageKind::Mall => "/mall_close",
    }
}

/// The line that opens the storage with a password; `None` for a text that is no password.
pub fn password_line(kind: StorageKind, password: &str) -> Option<String> {
    let command = match kind {
        StorageKind::Safebox => "/safebox_password",
        StorageKind::Mall => "/mall_password",
    };
    is_possible_password(password).then(|| format!("{command} {password}"))
}

/// Whether `text` can be a password at all: the server reads it as one word of a command.
fn is_possible_password(text: &str) -> bool {
    (1..=MAXIMUM_PASSWORD_LENGTH).contains(&text.chars().count()) && !text.contains(char::is_whitespace)
}

/// Why a password is not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordRefusal {
    /// What was typed as the old password cannot be one.
    WrongOld,
    /// The new password was not typed the same way twice.
    Different,
    TooShort,
    /// Letters (without the Turkish ones) and digits only.
    OddCharacters,
}

impl PasswordRefusal {
    pub fn text(self, texts: &InterfaceTexts) -> String {
        let key = match self {
            Self::WrongOld => WRONG_PASSWORD_KEY,
            Self::Different => DIFFERENT_PASSWORDS_KEY,
            Self::TooShort => return texts.format(SHORT_PASSWORD_KEY, &[TextArgument::Integer(1)]).unwrap_or_else(|| SHORT_PASSWORD_KEY.to_owned()),
            Self::OddCharacters => ODD_PASSWORD_KEY,
        };
        texts.get(key).unwrap_or(key).to_owned()
    }
}

/// The line that gives the account another password, or why it cannot be asked for. Both storages have the same one.
///
/// The old client checks only that the new password was typed the same way twice; its texts name the other two rules.
pub fn password_change_line(old: &str, new: &str, new_again: &str) -> Result<String, PasswordRefusal> {
    if !is_possible_password(old) {
        Err(PasswordRefusal::WrongOld)
    } else if new != new_again {
        Err(PasswordRefusal::Different)
    } else if new.is_empty() {
        Err(PasswordRefusal::TooShort)
    } else if !is_possible_password(new) || !new.chars().all(|character| character.is_ascii_alphanumeric()) {
        Err(PasswordRefusal::OddCharacters)
    } else {
        Ok(format!("/safebox_change_password {old} {new}"))
    }
}

/// What the player is told about a wrong password.
pub fn wrong_password_text(texts: &InterfaceTexts) -> String {
    texts.get(WRONG_PASSWORD_KEY).unwrap_or(WRONG_PASSWORD_KEY).to_owned()
}

/// What the server has the client do about a storage with a command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageCommand {
    AskForPassword(StorageKind),
    Close(StorageKind),
}

impl StorageCommand {
    /// Reads a command line of the server; `None` for one that is not about a storage.
    pub fn parse(line: &str) -> Option<Self> {
        Some(match line.trim() {
            "ShowMeSafeboxPassword" => Self::AskForPassword(StorageKind::Safebox),
            "ShowMeMallPassword" => Self::AskForPassword(StorageKind::Mall),
            "CloseSafebox" => Self::Close(StorageKind::Safebox),
            "CloseMall" => Self::Close(StorageKind::Mall),
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredItem {
    /// The storage's cell its top lies in, counted row by row over all pages.
    pub cell: u8,
    pub vnum: u32,
    pub properties: ItemProperties,
}

/// What lies in an open storage.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Storage {
    rows: u8,
    items: Vec<StoredItem>,
}

impl Storage {
    pub fn with_rows(rows: u8) -> Self {
        Self { rows, items: Vec::new() }
    }

    pub fn page_count(&self) -> usize {
        usize::from(self.rows / PAGE_ROW_COUNT).clamp(1, PAGE_COUNT)
    }

    pub fn cell_count(&self) -> u16 {
        u16::from(self.rows) * u16::from(COLUMN_COUNT)
    }

    pub fn items(&self) -> &[StoredItem] {
        &self.items
    }

    /// This item lies in its cell now, in place of what the client knew there.
    pub fn place(&mut self, item: StoredItem) {
        self.remove(item.cell);
        self.items.push(item);
    }

    pub fn remove(&mut self, cell: u8) {
        self.items.retain(|item| item.cell != cell);
    }

    pub fn has_item(&self, cell: u8) -> bool {
        self.items.iter().any(|item| item.cell == cell)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/storage.rs"]
mod tests;
