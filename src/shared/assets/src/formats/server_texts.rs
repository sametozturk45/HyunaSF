//! The texts the server names by number in its chat lines: `[LS;429]` stands for line 429 of
//! `locale/<language>/locale_string.txt` ("You have attached the Spirit Stone successfully."). The server sends
//! the number so that every client reads the line in its own language.
//!
//! One text per line: its number, a tab, the text. A mark may carry what fills the text's places after the
//! number, separated by `;`: `[LS;24;Kılıç;3]`.

use std::collections::HashMap;

use anyhow::{Context, Result};

use super::code_page::{CodePage, TextEncoding};
use super::interface_texts::{TextArgument, format_text};
use crate::client_pack::PackCollection;

/// The file of a language folder that holds the server's texts.
const TEXT_FILE_NAME: &str = "locale_string.txt";
/// How a numbered text is marked in a chat line: `[LS;` number `]`.
const MARK_START: &str = "[LS;";
const MARK_END: char = ']';
const MARK_FIELD_SEPARATOR: char = ';';

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerTexts {
    texts: HashMap<u32, String>,
}

impl ServerTexts {
    /// Adds the texts of one file; numbers the table already has keep their text.
    pub fn add_file(&mut self, file_content: &[u8], code_page: CodePage) {
        let content = TextEncoding::detect_in_lines(file_content, code_page).decode(file_content);
        for line in content.lines() {
            if let Some((number, text)) = line.split_once('\t')
                && let Ok(number) = number.trim().parse()
            {
                self.texts.entry(number).or_insert_with(|| text.trim_end().to_owned());
            }
        }
    }

    /// Reads the texts of `language` (the locale folder: `tr`, `en`, ...) from the packs.
    pub fn from_packs(packs: &PackCollection, language: &str) -> Result<Self> {
        let mut texts = Self::default();
        let path = format!("locale/{language}/{TEXT_FILE_NAME}");
        texts.add_file(&packs.read(&path).with_context(|| format!("'{path}' okunamadı"))?, CodePage::for_language_code(language));
        Ok(texts)
    }

    pub fn len(&self) -> usize {
        self.texts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    /// The text of what stands between `[LS;` and `]`, its places filled; `None` for a number the table lacks.
    fn text_of_mark(&self, fields: &str) -> Option<String> {
        let mut fields = fields.split(MARK_FIELD_SEPARATOR);
        let template = self.texts.get(&fields.next()?.trim().parse().ok()?)?;
        let arguments: Vec<TextArgument<'_>> = fields.map(TextArgument::Text).collect();
        Some(format_text(template, &arguments))
    }

    /// `line` with every numbered text written out. A number the table does not have stays as the server sent
    /// it, so that the gap is seen.
    pub fn translate(&self, line: &str) -> String {
        let (mut translated, mut rest) = (String::with_capacity(line.len()), line);
        while let Some(start) = rest.find(MARK_START) {
            let after_start = &rest[start + MARK_START.len()..];
            let Some(end) = after_start.find(MARK_END) else { break };
            translated.push_str(&rest[..start]);
            match self.text_of_mark(&after_start[..end]) {
                Some(text) => translated.push_str(&text),
                None => translated.push_str(&rest[start..start + MARK_START.len() + end + MARK_END.len_utf8()]),
            }
            rest = &after_start[end + MARK_END.len_utf8()..];
        }
        translated.push_str(rest);
        translated
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/server_texts.rs"]
mod tests;
