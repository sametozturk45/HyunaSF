//! Puts the names of the preferred language onto the catalog records. Pure: the names come from
//! `hyunasf_tools::localization` (the client's own tables), the records keep the server's name as the last fallback.
//!
//! Fallback chain of a displayed name: preferred language, English, the server's name file, the internal name.

use hyunasf_tools::localization::{LanguageCode, LocalizedNames, NameKind};

use super::query::fold_for_search;
use super::records::{ItemRecord, MobRecord};

/// The displayed name and the searchable names of one record.
fn localized(names: &LocalizedNames, kind: NameKind, language: LanguageCode, vnum: u32, server_name: &str) -> (Option<String>, String) {
    let display = names.display_name(kind, language, vnum).map(str::to_string);
    let mut searchable = fold_for_search(server_name);
    let mut seen: Vec<&str> = Vec::new();
    for (_, name) in names.translations(kind, vnum) {
        if !seen.contains(&name) {
            seen.push(name);
            searchable.push('\n');
            searchable.push_str(&fold_for_search(name));
        }
    }
    (display, searchable)
}

pub fn localize_items(items: &mut [ItemRecord], names: &LocalizedNames, language: LanguageCode) {
    for item in items {
        let (display, searchable) = localized(names, NameKind::Item, language, item.vnum, &item.server_name);
        item.has_display_name |= display.is_some();
        item.name = display.unwrap_or_else(|| item.server_name.clone());
        item.search_names = searchable;
    }
}

pub fn localize_mobs(mobs: &mut [MobRecord], names: &LocalizedNames, language: LanguageCode) {
    for mob in mobs {
        let (display, searchable) = localized(names, NameKind::Mob, language, mob.vnum, &mob.server_name);
        mob.has_display_name |= display.is_some();
        mob.name = display.unwrap_or_else(|| mob.server_name.clone());
        mob.search_names = searchable;
    }
}

/// The short label shown like a flag next to a language ("TR", "EN").
pub fn language_tag(language: LanguageCode) -> String {
    language.code().to_uppercase()
}

/// "Türkçe", "İngilizce (English)": the language's Turkish name, with its own name when that differs.
pub fn language_label(language: LanguageCode) -> String {
    if language.display_name() == language.native_name() { language.display_name().to_string() } else { format!("{} ({})", language.display_name(), language.native_name()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_translations_the_server_name_stays() {
        let names = LocalizedNames::from_languages(Vec::new());
        let mut items = vec![ItemRecord { vnum: 19, vnum_end: 19, name: "Sword+9".to_string(), server_name: "Sword+9".to_string(), ..ItemRecord::default() }];
        localize_items(&mut items, &names, LanguageCode::Tr);
        assert_eq!(items[0].name, "Sword+9");
        assert_eq!(items[0].search_names, "sword+9");
        let mut mobs = vec![MobRecord { vnum: 101, name: "Wild Dog".to_string(), server_name: "Wild Dog".to_string(), ..MobRecord::default() }];
        localize_mobs(&mut mobs, &names, LanguageCode::Tr);
        assert_eq!((mobs[0].name.as_str(), mobs[0].has_display_name), ("Wild Dog", false));
    }

    #[test]
    fn language_labels() {
        assert_eq!(language_tag(LanguageCode::Tr), "TR");
        assert_eq!(language_label(LanguageCode::Tr), "Türkçe");
        assert_eq!(language_label(LanguageCode::De), "Almanca (Deutsch)");
    }
}
