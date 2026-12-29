//! The words of the quests: the server's key tables (`translate.lua`, `quest/locale.lua`, run in the server's own Lua in
//! the order the server runs them) and the client's numbered texts (`locale/<language>/locale_quest.txt`) they point to.

use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_assets::formats::server_texts::ServerTexts;
use hyunasf_lua::{Lua, Value};

use super::contents::QuestTextSource;
use crate::context::DataPaths;
use crate::formats::latin1::decode_latin1;
use crate::localization::LanguageCode;

/// What the key tables use of `questlib.lua` while they are built (all of it would need the server's functions). The colours are left out (they do not matter
/// here); the names are written as `questlib.lua` writes them.
const LIBRARY_BASICS: &[u8] = b"function color() return '' end
function color256() return '' end
function c_item_name(vnum) return '[ITEM value;' .. vnum .. ']' end
function c_mob_name(vnum) return '[MOB value;' .. vnum .. ']' end
WARRIOR, ASSASSIN, SURA, SHAMAN = 0, 1, 2, 3
special = {}";

pub struct QuestTexts {
    lua: Lua,
    client_texts: ServerTexts,
    /// The sources that could not be read, in words; their texts stay keys or numbers.
    pub problems: Vec<String>,
}

impl QuestTexts {
    /// `scripts`: name and content of the key tables, in running order.
    pub fn new(scripts: &[(&str, Vec<u8>)], client_texts: ServerTexts) -> Self {
        let lua = Lua::new();
        lua.open_standard_library();
        let mut problems = Vec::new();
        for (name, content) in [("questlib.lua", LIBRARY_BASICS)].into_iter().chain(scripts.iter().map(|(name, content)| (*name, content.as_slice()))) {
            if let Err(error) = lua.load(content, name).and_then(|chunk| lua.call(&chunk, Vec::new())) {
                problems.push(format!("{name}: {error}"));
            }
        }
        Self { lua, client_texts, problems }
    }

    /// Reads the tables and the client's texts in `language`, with English where it lacks one. Never fails as a whole.
    pub fn load(paths: &DataPaths, language: LanguageCode) -> Self {
        let mut problems = Vec::new();
        let mut scripts = Vec::new();
        for (name, path) in [("translate.lua", paths.locale_directory().join("translate.lua")), ("locale.lua", paths.quest_directory().join("locale.lua"))] {
            match std::fs::read(&path) {
                Ok(content) => scripts.push((name, content)),
                Err(error) => problems.push(format!("{}: {error}", path.display())),
            }
        }
        let mut client_texts = ServerTexts::default();
        match PackCollection::open(&paths.client_pack_directory()) {
            Ok(packs) => {
                for code in [language.code(), LanguageCode::FALLBACK.code()] {
                    let path = format!("locale/{code}/locale_quest.txt");
                    match packs.read(&path) {
                        Ok(content) => client_texts.add_quest_file(&content, CodePage::for_language_code(code)),
                        Err(error) => problems.push(format!("{path}: {error:#}")),
                    }
                }
            }
            Err(error) => problems.push(format!("client paketleri: {error:#}")),
        }
        let mut texts = Self::new(&scripts, client_texts);
        problems.append(&mut texts.problems);
        texts.problems = problems;
        texts
    }

    /// The text under a key of the tables (`gameforge.a.b`).
    fn value_of(&self, key: &str) -> Option<String> {
        let mut parts = key.split('.');
        let mut value = self.lua.get_global(parts.next()?);
        for part in parts {
            let Value::Table(table) = value else { return None };
            value = table.borrow().get_str(part);
        }
        match &value {
            Value::Str(text) => Some(decode_latin1(text)),
            _ => None,
        }
    }

    /// Lends the texts to `use_texts` in the form the quest reader takes.
    pub fn with_source<Result>(&self, use_texts: impl FnOnce(&QuestTextSource<'_>) -> Result) -> Result {
        use_texts(&QuestTextSource { value_of: &|key| self.value_of(key), translate: &|line| self.client_texts.translate(line) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_lead_to_the_clients_words() {
        let mut client_texts = ServerTexts::default();
        client_texts.add_quest_file(b"7\tHello\n", CodePage::for_language_code("en"));
        let texts = QuestTexts::new(&[("translate.lua", b"gameforge = {}\ngameforge.q = {}\ngameforge.q._1 = \"[LC;7] \"".to_vec()), ("locale.lua", b"locale = { deep = { word = color256(1, 2, 3) .. \"x\" } } nothing()".to_vec())], client_texts);
        assert_eq!(texts.problems.len(), 1, "what ran before the failure stays: {:?}", texts.problems);
        texts.with_source(|source| {
            let value = (source.value_of)("gameforge.q._1").unwrap();
            assert_eq!((source.translate)(&value), "Hello ");
            assert_eq!((source.value_of)("locale.deep.word").as_deref(), Some("x"));
            assert_eq!((source.value_of)("gameforge.q"), None);
            assert_eq!((source.value_of)("gameforge.q._1.more"), None);
        });
    }
}
