//! Item and mob names (and item descriptions) in every language the client ships.
//!
//! * [`language`]: the 17 language codes with their names and code pages.
//! * [`name_table`]: a compact `vnum -> name` table.
//! * [`language_data`]: one language built from the bytes of its files (pure).
//! * this module: reading the files of every language from the client packs (`locale/<code>/item_proto`,
//!   `mob_proto`, `itemdesc.txt`; the `_gf` variant of a table when the plain one is missing) and the lookups with the
//!   fallback chain "preferred language, then English".

pub mod language;
pub mod language_data;
pub mod name_table;

pub use language::LanguageCode;
pub use language_data::{DescriptionText, LanguageData, LanguageFiles};

use crate::client_pack::PackCollection;
use crate::client_pack::keys::{ITEM_PROTO_KEY, MOB_PROTO_KEY};

/// Which table of an item / mob a lookup is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameKind {
    Item,
    Mob,
}

/// The names of every language. Languages whose files are missing are simply empty.
#[derive(Debug, Clone)]
pub struct LocalizedNames {
    /// One entry per [`LanguageCode::ALL`] position.
    languages: Vec<LanguageData>,
}

/// Reads the first of `paths` the packs hold.
fn read_first(packs: &PackCollection, paths: &[String]) -> Option<Vec<u8>> {
    paths.iter().find_map(|path| packs.read(path).ok())
}

fn read_language_files(packs: &PackCollection, language: LanguageCode) -> LanguageFiles {
    let directory = format!("locale/{}", language.code());
    LanguageFiles {
        item_table: read_first(packs, &[format!("{directory}/item_proto"), format!("{directory}/item_proto_gf")]),
        mob_table: read_first(packs, &[format!("{directory}/mob_proto"), format!("{directory}/mob_proto_gf")]),
        item_descriptions: read_first(packs, &[format!("{directory}/itemdesc.txt")]),
    }
}

impl LocalizedNames {
    /// Builds the lookup from already built languages (missing ones are filled in empty).
    pub fn from_languages(mut built: Vec<LanguageData>) -> Self {
        let languages = LanguageCode::ALL
            .into_iter()
            .map(|language| match built.iter().position(|data| data.language == language) {
                Some(position) => built.swap_remove(position),
                None => LanguageData::build(language, &LanguageFiles::default(), &ITEM_PROTO_KEY, &MOB_PROTO_KEY),
            })
            .collect();
        Self { languages }
    }

    /// Reads every language from the packs, the languages in parallel. Never fails: see [`LanguageData::problems`].
    pub fn load(packs: &PackCollection) -> Self {
        let languages = std::thread::scope(|scope| {
            let workers: Vec<_> = LanguageCode::ALL
                .into_iter()
                .map(|language| scope.spawn(move || LanguageData::build(language, &read_language_files(packs, language), &ITEM_PROTO_KEY, &MOB_PROTO_KEY)))
                .collect();
            workers.into_iter().filter_map(|worker| worker.join().ok()).collect()
        });
        Self::from_languages(languages)
    }

    pub fn language(&self, language: LanguageCode) -> &LanguageData {
        &self.languages[language.index()]
    }

    /// The languages that have at least one name.
    pub fn available_languages(&self) -> Vec<LanguageCode> {
        self.languages.iter().filter(|data| !data.is_empty()).map(|data| data.language).collect()
    }

    /// The name in exactly `language`.
    pub fn name(&self, kind: NameKind, language: LanguageCode, vnum: u32) -> Option<&str> {
        let data = self.language(language);
        match kind {
            NameKind::Item => data.item_names.get(vnum),
            NameKind::Mob => data.mob_names.get(vnum),
        }
    }

    /// The name to show: in `preferred`, otherwise in English ([`LanguageCode::FALLBACK`]). `None` means the caller
    /// shows the server's own name.
    pub fn display_name(&self, kind: NameKind, preferred: LanguageCode, vnum: u32) -> Option<&str> {
        self.name(kind, preferred, vnum).or_else(|| self.name(kind, LanguageCode::FALLBACK, vnum))
    }

    /// The name in every language that has one, in [`LanguageCode::ALL`] order.
    pub fn translations(&self, kind: NameKind, vnum: u32) -> Vec<(LanguageCode, &str)> {
        LanguageCode::ALL.into_iter().filter_map(|language| Some((language, self.name(kind, language, vnum)?))).collect()
    }

    /// The item's tooltip text in `preferred`, otherwise in English.
    pub fn item_description(&self, preferred: LanguageCode, vnum: u32) -> Option<&DescriptionText> {
        self.language(preferred).item_description(vnum).or_else(|| self.language(LanguageCode::FALLBACK).item_description(vnum))
    }
}
