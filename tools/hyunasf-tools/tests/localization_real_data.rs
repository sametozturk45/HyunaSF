//! The localisation tables against the real client packs. Skipped silently when the packs are not there.

use hyunasf_tools::client_pack::PackCollection;
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::localization::{LanguageCode, LocalizedNames, NameKind};

fn load() -> Option<LocalizedNames> {
    let directory = DataPaths::built_in().client_pack_directory();
    if !directory.join("Index").is_file() {
        return None;
    }
    Some(LocalizedNames::load(&PackCollection::open(&directory).ok()?))
}

#[test]
fn every_language_has_names_in_its_own_script() {
    let Some(names) = load() else { return };
    assert_eq!(names.available_languages().len(), LanguageCode::ALL.len());
    for language in LanguageCode::ALL {
        let data = names.language(language);
        println!("{} {} items {} mobs {} descriptions {} {:?}", language.code(), data.item_names.len(), data.mob_names.len(), data.description_count(), data.encoding.label(), data.problems);
        assert!(data.item_names.len() > 5_000, "{language}");
        assert!(data.mob_names.len() > 1_000, "{language}");
        // No name decodes to a replacement character.
        assert!(data.item_names.iter().all(|record| !record.name.contains('\u{FFFD}')), "{language}");
    }
    // Sword+9 and the wild dog in Turkish, with the Turkish letters intact.
    assert_eq!(names.name(NameKind::Item, LanguageCode::Tr, 19), Some("Kılıç+9"));
    assert_eq!(names.name(NameKind::Mob, LanguageCode::Tr, 101), Some("Yabani Köpek"));
    assert!(names.name(NameKind::Item, LanguageCode::Ru, 19).is_some_and(|name| name.chars().any(|character| ('а'..='я').contains(&character))));
    assert!(names.name(NameKind::Item, LanguageCode::Gr, 19).is_some_and(|name| name.chars().any(|character| ('α'..='ω').contains(&character))));
    assert_eq!(names.translations(NameKind::Item, 19).len(), LanguageCode::ALL.len());
    assert!(names.language(LanguageCode::Tr).description_count() > 1_000);
    for vnum in [19, 27001, 50300, 71084, 11299, 30190] {
        println!("{vnum}: {:?} {:?}", names.name(NameKind::Item, LanguageCode::Tr, vnum), names.item_description(LanguageCode::Tr, vnum));
    }
}
