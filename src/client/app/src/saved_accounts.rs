//! The accounts the player saved on the login screen: six places, each with an account name and its password (the old
//! client keeps them in the Windows registry, `intrologin.py` `set_reg`).
//!
//! They live in a file of their own beside the settings (`~/.config/hyunasf/accounts.conf`), so that the settings can be
//! shown to others. **The passwords are in it as they are typed**, as in the old client: the client has to send them, so
//! any key to unlock them would lie next to them. What protects them is that only the player's user may read the file.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::file_replacement::{FileReaders, replace_file};
use crate::game::network::Credentials;

/// How many accounts can be saved.
pub const ACCOUNT_PLACE_COUNT: usize = 6;
/// Between the fields of a line. No name and no password has one: inputs take no control characters.
const FIELD_SEPARATOR: char = '\t';
const COMMENT_MARK: char = '#';

/// The saved accounts by their places.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SavedAccounts {
    places: [Option<Credentials>; ACCOUNT_PLACE_COUNT],
}

impl SavedAccounts {
    /// Reads the lines of an accounts file: place (from 1), account name, password. A line that is none is skipped.
    pub fn parse(text: &str) -> Self {
        let mut accounts = Self::default();
        for line in text.lines().filter(|line| !line.starts_with(COMMENT_MARK)) {
            let mut fields = line.splitn(3, FIELD_SEPARATOR);
            if let (Some(place), Some(login), Some(password)) = (fields.next(), fields.next(), fields.next())
                && let Some(place) = place.parse::<usize>().ok().and_then(|place| place.checked_sub(1))
                && !login.is_empty()
            {
                accounts.set(place, Some(Credentials { login: login.to_owned(), password: password.to_owned() }));
            }
        }
        accounts
    }

    /// The accounts as the lines [`Self::parse`] reads back.
    fn to_text(&self) -> String {
        let mut text = format!("{COMMENT_MARK} HyunaSF saved accounts, with their passwords. Do not show this file to anybody.\n");
        for (place, account) in self.places.iter().enumerate() {
            if let Some(Credentials { login, password }) = account {
                text.push_str(&format!("{}{FIELD_SEPARATOR}{login}{FIELD_SEPARATOR}{password}\n", place + 1));
            }
        }
        text
    }

    /// The account at a place (counted from 0).
    pub fn at(&self, place: usize) -> Option<&Credentials> {
        self.places.get(place)?.as_ref()
    }

    /// Puts an account into a place or empties it; a place there is not stays that way.
    pub fn set(&mut self, place: usize, account: Option<Credentials>) {
        if let Some(kept) = self.places.get_mut(place) {
            *kept = account;
        }
    }

    /// The account names by place.
    pub fn logins(&self) -> impl Iterator<Item = Option<&str>> {
        self.places.iter().map(|account| account.as_ref().map(|account| account.login.as_str()))
    }
}

/// Where the accounts are kept on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountsFile {
    path: PathBuf,
}

impl AccountsFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The accounts in the file; a file that is not there yet holds none.
    pub fn load(&self) -> Result<SavedAccounts> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => Ok(SavedAccounts::parse(&text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(SavedAccounts::default()),
            Err(error) => Err(error).with_context(|| format!("kayıtlı hesaplar okunamadı: {}", self.path.display())),
        }
    }

    /// Writes `accounts` in place of what the file held, readable by the player's user alone.
    pub fn save(&self, accounts: &SavedAccounts) -> Result<()> {
        replace_file(&self.path, &accounts.to_text(), FileReaders::OwnerOnly).with_context(|| format!("hesaplar kaydedilemedi: {}", self.path.display()))
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/saved_accounts.rs"]
mod tests;
