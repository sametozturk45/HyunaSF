//! The translated texts of the interface: key -> text, read from `locale/<language>/locale_interface.txt` (the
//! old client's `uiScriptLocale`) and `locale/<language>/locale_game.txt` (its `localeInfo`). Theme files name
//! these texts by key (`"@INVENTORY_TITLE"`).
//!
//! One text per line: key, a tab, the text; anything after a further tab (the game file marks format strings
//! there) is not part of the text.

use std::collections::HashMap;

use anyhow::{Context, Result};

use super::code_page::{CodePage, TextEncoding};
use crate::client_pack::PackCollection;

/// The files of a language folder that hold interface texts. Where two files have the same key the earlier file
/// keeps it.
const TEXT_FILE_NAMES: [&str; 2] = ["locale_interface.txt", "locale_game.txt"];

/// Something to put into a format text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextArgument<'text> {
    Integer(i64),
    Text(&'text str),
    /// A number with places after the point; a `%.2f` place says how many are shown.
    Decimal(f64),
}

impl std::fmt::Display for TextArgument<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Integer(number) => number.fmt(formatter),
            Self::Text(text) => text.fmt(formatter),
            Self::Decimal(number) => number.fmt(formatter),
        }
    }
}

/// Fills the places of a format text of the old client (Python's `%` formatting) with `arguments`, in order:
/// `%d`, `%i`, `%s` and `%.2f` (any one digit count) take the next argument, `%%` is a percent sign. The
/// translators left plain percent signs in some texts (`%10 hasar`); those, and places there is no argument for,
/// stay as they are written.
pub fn format_text(template: &str, arguments: &[TextArgument<'_>]) -> String {
    let (mut formatted, mut arguments) = (String::with_capacity(template.len() + 8), arguments.iter());
    let mut characters = template.chars().peekable();
    while let Some(character) = characters.next() {
        match (character, characters.peek()) {
            ('%', Some('%')) => {
                characters.next();
                formatted.push('%');
            }
            ('%', Some('d' | 'i' | 's')) => match arguments.next() {
                Some(argument) => {
                    characters.next();
                    formatted.push_str(&argument.to_string());
                }
                None => formatted.push('%'),
            },
            ('%', Some('.')) => {
                // `%.2f`: the point, one digit, `f`.
                let mut ahead = characters.clone();
                let places = (ahead.next(), ahead.next().and_then(|digit| digit.to_digit(10)), ahead.next());
                match (places, arguments.clone().next()) {
                    ((_, Some(places), Some('f')), Some(argument)) => {
                        arguments.next();
                        characters = ahead;
                        let number = match argument {
                            TextArgument::Decimal(number) => *number,
                            TextArgument::Integer(number) => *number as f64,
                            TextArgument::Text(text) => text.parse().unwrap_or(0.0),
                        };
                        formatted.push_str(&format!("{number:.*}", places as usize));
                    }
                    _ => formatted.push('%'),
                }
            }
            _ => formatted.push(character),
        }
    }
    formatted
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InterfaceTexts {
    texts: HashMap<String, String>,
}

impl InterfaceTexts {
    /// Adds the texts of one file; keys the table already has keep their text.
    pub fn add_file(&mut self, file_content: &[u8], code_page: CodePage) {
        let content = TextEncoding::detect_in_lines(file_content, code_page).decode(file_content);
        for line in content.lines() {
            let mut fields = line.split('\t');
            if let (Some(key), Some(text)) = (fields.next().map(str::trim).filter(|key| !key.is_empty()), fields.next()) {
                self.texts.entry(key.to_owned()).or_insert_with(|| text.trim_end().to_owned());
            }
        }
    }

    /// Reads the texts of `language` (the locale folder: `tr`, `en`, ...) from the packs.
    pub fn from_packs(packs: &PackCollection, language: &str) -> Result<Self> {
        let mut texts = Self::default();
        for file_name in TEXT_FILE_NAMES {
            let path = format!("locale/{language}/{file_name}");
            texts.add_file(&packs.read(&path).with_context(|| format!("'{path}' okunamadı"))?, CodePage::for_language_code(language));
        }
        Ok(texts)
    }

    /// The text of `key` with `arguments` in the places its format marks (`%d`, `%s`; `%%` is a percent sign):
    /// `TOOLTIP_ITEM_ATT_POWER` with 12 and 18 is `Saldırı değeri 12 - 18`. `None` when no file has the key.
    pub fn format(&self, key: &str, arguments: &[TextArgument<'_>]) -> Option<String> {
        self.get(key).map(|template| format_text(template, arguments))
    }

    /// The text of `key`, when a file has it.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.texts.get(key).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.texts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/interface_texts.rs"]
mod tests;
