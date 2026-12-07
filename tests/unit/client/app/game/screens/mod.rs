//! Unit tests of `src/client/app/src/game/screens/mod.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::interface_theme::{ThemeLibrary, load_checked_screen_view};

#[test]
fn every_theme_of_the_repository_keeps_every_screen_contract() {
    let library = ThemeLibrary::discover().unwrap();
    let theme_names = library.theme_names();
    assert!(theme_names.iter().any(|name| name == "classic"), "the classic theme is there: {theme_names:?}");
    let broken: Vec<String> = theme_names
        .iter()
        .flat_map(|theme_name| screen_contracts().into_iter().map(move |contract| (theme_name, contract)))
        .filter_map(|(theme_name, contract)| load_checked_screen_view(&library.theme_directory(theme_name), contract.screen_name, &contract.required_ids).err().map(|error| format!("{error:#}")))
        .collect();
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}
