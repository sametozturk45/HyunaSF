//! The texts the server names by number: `[LS;429]` stands for line 429 of
//! `locale/<language>/locale_string.txt` ("You have attached the Spirit Stone successfully."), `[LC;1407]` for
//! line 1407 of `locale_quest.txt` (what quests say). The server sends the number so that every client reads the
//! line in its own language (the old client's `CPythonLocale::FormatString`).
//!
//! One text per line: its number, a tab, the text. A mark may carry what fills the text's places after the
//! number, separated by `;`: `[LS;24;Kılıç;3]`; such a field may itself be a mark (`[LS;24;[IN;27001];3]`).
//! Names written by number (`[IN;27001]`: an item, `[MN;101]`: a monster) are marks of the same shape whose
//! tables the caller has: [`replace_marks`].

use std::collections::HashMap;

use anyhow::{Context, Result};

use super::code_page::{CodePage, TextEncoding};
use super::interface_texts::{TextArgument, format_text};
use crate::client_pack::PackCollection;

/// The files of a language folder that hold the server's texts and the quests' texts.
const TEXT_FILE_NAME: &str = "locale_string.txt";
const QUEST_TEXT_FILE_NAME: &str = "locale_quest.txt";
/// How a numbered text is marked: `[LS;` number `]` for a server text, `[LC;` number `]` for a quest text.
const MARK_START: &str = "[LS;";
const QUEST_MARK_START: &str = "[LC;";
const MARK_OPEN: char = '[';
const MARK_END: char = ']';
const MARK_FIELD_SEPARATOR: char = ';';

/// `line` with every mark that begins with `mark_start` (`[LS;`) replaced by what `text_of` makes of the fields
/// between the mark's start and its `]`. A mark `text_of` knows nothing for stays as it is, so that the gap is
/// seen; so does a mark that never ends. The last mark of the line is replaced first and a mark's fields may
/// hold one other pair of brackets, so that a mark can stand inside another (`ReplaceLocaleString`).
pub fn replace_marks(line: &str, mark_start: &str, text_of: &dyn Fn(&str) -> Option<String>) -> String {
    let mut line = line.to_owned();
    // Marks are looked for before this place only: what was replaced, or could not be, is not looked at again.
    let mut search_end = line.len();
    while let Some(start) = line[..search_end].rfind(mark_start) {
        search_end = start;
        let fields_start = start + mark_start.len();
        let Some(mut end) = line[fields_start..].find(MARK_END).map(|position| fields_start + position) else { continue };
        // Brackets inside the fields: the mark ends at the `]` after theirs.
        if line[fields_start..end].contains(MARK_OPEN) {
            let Some(outer_end) = line[end + MARK_END.len_utf8()..].find(MARK_END).map(|position| end + MARK_END.len_utf8() + position) else { continue };
            end = outer_end;
        }
        if let Some(text) = text_of(&line[fields_start..end]) {
            line.replace_range(start..end + MARK_END.len_utf8(), &text);
        }
    }
    line
}

/// The number a mark's fields begin with (`27001` of `[IN;27001]`).
pub fn mark_number(fields: &str) -> Option<u32> {
    fields.split(MARK_FIELD_SEPARATOR).next()?.trim().parse().ok()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerTexts {
    texts: HashMap<u32, String>,
    /// What quests say (`[LC;number]`).
    quest_texts: HashMap<u32, String>,
}

/// Adds the numbered lines of `file_content` to `texts`; numbers the table already has keep their text.
fn add_numbered_lines(texts: &mut HashMap<u32, String>, file_content: &[u8], code_page: CodePage) {
    let content = TextEncoding::detect_in_lines(file_content, code_page).decode(file_content);
    for line in content.lines() {
        if let Some((number, text)) = line.split_once('\t')
            && let Ok(number) = number.trim().parse()
        {
            texts.entry(number).or_insert_with(|| text.trim_end().to_owned());
        }
    }
}

/// The text `fields` of a mark stand for in `texts`, its places filled; `None` for a number the table lacks.
fn text_of_fields(texts: &HashMap<u32, String>, fields: &str) -> Option<String> {
    let mut fields = fields.split(MARK_FIELD_SEPARATOR);
    let template = texts.get(&fields.next()?.trim().parse().ok()?)?;
    let arguments: Vec<TextArgument<'_>> = fields.map(TextArgument::Text).collect();
    Some(format_text(template, &arguments))
}

impl ServerTexts {
    /// Adds the server texts of one file (`locale_string.txt`); numbers the table already has keep their text.
    pub fn add_file(&mut self, file_content: &[u8], code_page: CodePage) {
        add_numbered_lines(&mut self.texts, file_content, code_page);
    }

    /// Adds the quest texts of one file (`locale_quest.txt`); numbers the table already has keep their text.
    pub fn add_quest_file(&mut self, file_content: &[u8], code_page: CodePage) {
        add_numbered_lines(&mut self.quest_texts, file_content, code_page);
    }

    /// Reads the texts of `language` (the locale folder: `tr`, `en`, ...) from the packs.
    pub fn from_packs(packs: &PackCollection, language: &str) -> Result<Self> {
        let mut texts = Self::default();
        let path = format!("locale/{language}/{TEXT_FILE_NAME}");
        texts.add_file(&packs.read(&path).with_context(|| format!("'{path}' okunamadı"))?, CodePage::for_language_code(language));
        let quest_path = format!("locale/{language}/{QUEST_TEXT_FILE_NAME}");
        texts.add_quest_file(&packs.read(&quest_path).with_context(|| format!("'{quest_path}' okunamadı"))?, CodePage::for_language_code(language));
        Ok(texts)
    }

    /// How many server texts the table has.
    pub fn len(&self) -> usize {
        self.texts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    /// How many quest texts the table has.
    pub fn quest_text_count(&self) -> usize {
        self.quest_texts.len()
    }

    /// `line` with every numbered text written out, the server's first, then the quests' (the order of the old
    /// client). A number the tables do not have stays as the server sent it, so that the gap is seen.
    pub fn translate(&self, line: &str) -> String {
        let with_server_texts = replace_marks(line, MARK_START, &|fields| text_of_fields(&self.texts, fields));
        replace_marks(&with_server_texts, QUEST_MARK_START, &|fields| text_of_fields(&self.quest_texts, fields))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/server_texts.rs"]
mod tests;
