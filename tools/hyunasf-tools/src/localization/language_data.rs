//! Everything the client knows about one language, built from the bytes of its files (pure; reading the files from
//! the packs is [`super::LocalizedNames::load`]).
//!
//! Names come from the binary tables ([`crate::formats::client_proto`]), descriptions from `itemdesc.txt`
//! ([`crate::formats::item_description`]). The binary tables cut a name at 24 bytes; when a name fills the field and
//! `itemdesc.txt` spells a longer name that starts with it, the longer spelling is used.

use std::collections::HashMap;

use super::language::LanguageCode;
use super::name_table::{NameTable, NameTableBuilder};
use crate::formats::client_proto::{ClientItemTable, ClientMobTable, ClientProtoError, NAME_FIELD_SIZE};
use crate::formats::code_page::TextEncoding;
use crate::formats::item_description::ItemDescriptionTable;
use crate::formats::tiny_encryption::Key;

/// The raw files of one language; a file the packs do not hold is `None`.
#[derive(Debug, Clone, Default)]
pub struct LanguageFiles {
    pub item_table: Option<Vec<u8>>,
    pub mob_table: Option<Vec<u8>>,
    pub item_descriptions: Option<Vec<u8>>,
}

/// The tooltip text of an item in one language.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DescriptionText {
    pub description: String,
    pub summary: String,
}

#[derive(Debug, Clone)]
pub struct LanguageData {
    pub language: LanguageCode,
    pub item_names: NameTable,
    pub mob_names: NameTable,
    descriptions: HashMap<u32, DescriptionText>,
    /// The encoding the names were decoded with.
    pub encoding: TextEncoding,
    /// What could not be read (a missing or broken file); the rest of the language still works.
    pub problems: Vec<String>,
}

/// A name that fills the whole field was probably cut off there.
const LONGEST_STORED_NAME: usize = NAME_FIELD_SIZE - 1;

/// The name to show: `stored`, or `spelled_out` when `stored` looks cut off and `spelled_out` continues it.
fn complete_name<'name>(stored: &'name str, stored_byte_length: usize, spelled_out: Option<&'name str>) -> &'name str {
    match spelled_out {
        Some(longer) if stored_byte_length >= LONGEST_STORED_NAME && longer.len() > stored.len() && longer.starts_with(stored.trim_end_matches('\u{FFFD}')) => longer,
        _ => stored,
    }
}

impl LanguageData {
    /// Builds the language from its files. Never fails as a whole: unreadable parts are listed in `problems`.
    pub fn build(language: LanguageCode, files: &LanguageFiles, item_key: &Key, mob_key: &Key) -> Self {
        let mut problems = Vec::new();
        let code_page = language.code_page();
        let describe = |file: &str, error: ClientProtoError| format!("{file}: {error}");

        let item_table = match files.item_table.as_deref().map(|bytes| ClientItemTable::decode(bytes, item_key)) {
            Some(Ok(table)) => Some(table),
            Some(Err(error)) => {
                problems.push(describe("item_proto", error));
                None
            }
            None => {
                problems.push("item_proto paketlerde yok".to_string());
                None
            }
        };
        let mob_table = match files.mob_table.as_deref().map(|bytes| ClientMobTable::decode(bytes, mob_key)) {
            Some(Ok(table)) => Some(table),
            Some(Err(error)) => {
                problems.push(describe("mob_proto", error));
                None
            }
            None => {
                problems.push("mob_proto paketlerde yok".to_string());
                None
            }
        };
        let encoding = match &item_table {
            Some(table) => TextEncoding::detect(table.records().map(|record| record.name_bytes()), code_page),
            None => TextEncoding::CodePage(code_page),
        };

        let description_table = files.item_descriptions.as_deref().map(|bytes| ItemDescriptionTable::parse(&TextEncoding::detect_in_lines(bytes, code_page).decode(bytes)));
        if description_table.is_none() {
            problems.push("itemdesc.txt paketlerde yok".to_string());
        }

        let mut item_names = NameTableBuilder::default();
        if let Some(table) = &item_table {
            for record in table.records() {
                let stored = encoding.decode(record.name_bytes());
                let spelled_out = description_table.as_ref().and_then(|descriptions| descriptions.get(record.vnum())).map(|description| description.name.as_str());
                item_names.push(record.vnum(), record.last_vnum(), complete_name(&stored, record.name_bytes().len(), spelled_out));
            }
        }
        let mut mob_names = NameTableBuilder::default();
        if let Some(table) = &mob_table {
            for record in table.records() {
                mob_names.push(record.vnum(), record.vnum(), &encoding.decode(record.name_bytes()));
            }
        }
        let descriptions = description_table
            .iter()
            .flat_map(|table| table.iter())
            .filter(|(_, description)| !description.description.is_empty() || !description.summary.is_empty())
            .map(|(vnum, description)| (vnum, DescriptionText { description: description.description.clone(), summary: description.summary.clone() }))
            .collect();
        Self { language, item_names: item_names.finish(), mob_names: mob_names.finish(), descriptions, encoding, problems }
    }

    pub fn item_description(&self, vnum: u32) -> Option<&DescriptionText> {
        self.descriptions.get(&vnum)
    }

    pub fn description_count(&self) -> usize {
        self.descriptions.len()
    }

    /// True when the language has no names at all (its tables are missing or unreadable).
    pub fn is_empty(&self) -> bool {
        self.item_names.is_empty() && self.mob_names.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::client_proto::test_support::{TEST_KEY, item_proto_file, item_record, mob_proto_file, mob_record};
    use crate::formats::compressed_object::MAGIC;

    #[test]
    fn names_are_decoded_in_the_language_code_page_and_cut_names_are_completed() {
        // "Kılıç+9" in windows-1254, and a name that fills the 24 byte field.
        let records = [item_record(19, 0, b"sword", b"K\xFDl\xFD\xE7+9", 156), item_record(50, 0, b"long", b"Aaaaaaaaaaaaaaaaaaaaaaaa", 156), item_record(110_000, 99, b"stone", b"Ta\xFE", 156)];
        let files = LanguageFiles {
            item_table: Some(item_proto_file(&records, 156, &TEST_KEY, MAGIC)),
            mob_table: Some(mob_proto_file(&[mob_record(101, b"dog", b"Yabani K\xF6pek", 255)], &TEST_KEY, MAGIC)),
            item_descriptions: Some(b"50\tAaaaaaaaaaaaaaaaaaaaaaaa Bbb\tUzun bir e\xFEya.\r\n19\tBa\xFEka ad\t\r\n".to_vec()),
        };
        let data = LanguageData::build(LanguageCode::Tr, &files, &TEST_KEY, &TEST_KEY);
        assert!(data.problems.is_empty(), "{:?}", data.problems);
        assert_eq!(data.item_names.get(19), Some("Kılıç+9"));
        assert_eq!(data.item_names.get(50), Some("Aaaaaaaaaaaaaaaaaaaaaaaa Bbb"));
        assert_eq!(data.item_names.get(110_042), Some("Taş"));
        assert_eq!(data.mob_names.get(101), Some("Yabani Köpek"));
        assert_eq!(data.item_description(50).map(|text| text.description.as_str()), Some("Uzun bir eşya."));
        assert_eq!(data.item_description(19), None);
        assert_eq!(data.description_count(), 1);
    }

    #[test]
    fn missing_and_broken_files_are_problems_not_failures() {
        let files = LanguageFiles { item_table: Some(vec![1, 2, 3]), mob_table: None, item_descriptions: None };
        let data = LanguageData::build(LanguageCode::En, &files, &TEST_KEY, &TEST_KEY);
        assert!(data.is_empty());
        assert_eq!(data.problems.len(), 3);
    }
}
