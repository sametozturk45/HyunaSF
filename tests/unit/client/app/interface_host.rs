//! Unit tests of `src/client/app/src/interface_host.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::interface_theme::tests::TemporaryThemes;

const CLASSIC_STRUCTURE: &str = "window#inventory { text#title \"@TITLE\" slots#bag }";
const MODERN_STRUCTURE: &str = "window#inventory { panel#card { slots#bag text#title \"@TITLE\" } }";

fn themes_with_classic(test_name: &str) -> TemporaryThemes {
    let themes = TemporaryThemes::new(test_name);
    themes.write("classic", "inventory.ui", CLASSIC_STRUCTURE);
    themes.write("classic", "inventory.css", "#inventory { width: 100; }");
    themes
}

fn host_on_classic(themes: &TemporaryThemes) -> (InterfaceHost, ScreenHandle) {
    let mut host = InterfaceHost::new(themes.library.theme_directory("classic"), InterfaceTexts::default());
    let inventory = host.open_screen("inventory", &["bag", "title"], ScreenRole::Window).unwrap();
    (host, inventory)
}

fn part_kinds(host: &InterfaceHost, screen: ScreenHandle) -> Vec<String> {
    host.desktop.view(screen).unwrap().structure().elements().iter().map(|element| element.kind.clone()).collect()
}

#[test]
fn changing_the_theme_rebuilds_the_looks_and_keeps_the_screens() {
    let themes = themes_with_classic("switch");
    themes.write("modern", "inventory.ui", MODERN_STRUCTURE);
    themes.write("modern", "inventory.css", "#inventory { width: 300; }");
    let (mut host, inventory) = host_on_classic(&themes);
    host.desktop.set_shown(inventory, false);
    host.desktop.view_mut(inventory).unwrap().set_offset([12.0, -7.0]);
    host.problems.push("a picture of the classic theme could not be read".to_owned());

    host.set_theme_directory(themes.library.theme_directory("modern")).unwrap();
    assert_eq!(host.theme_directory(), themes.library.theme_directory("modern"));
    assert_eq!(part_kinds(&host, inventory), ["window", "panel", "slots", "text"]);
    assert_eq!(host.desktop.view(inventory).unwrap().offset(), [12.0, -7.0]);
    assert!(!host.desktop.is_shown(inventory) && host.problems.is_empty());
}

#[test]
fn a_theme_that_breaks_a_contract_or_lacks_a_screen_is_not_taken() {
    let themes = themes_with_classic("refuse");
    themes.write("broken", "inventory.ui", "window#inventory { slots#bag }");
    themes.write("broken", "inventory.css", "");
    let (mut host, inventory) = host_on_classic(&themes);
    let error = host.set_theme_directory(themes.library.theme_directory("broken")).unwrap_err().to_string();
    assert!(error.contains("title"), "{error}");
    assert!(host.set_theme_directory(themes.library.theme_directory("empty")).is_err());
    assert_eq!(host.theme_directory(), themes.library.theme_directory("classic"));
    assert_eq!(part_kinds(&host, inventory), ["window", "text", "slots"]);
    assert!(host.open_screen("inventory", &["money"], ScreenRole::Window).is_err(), "nor is a screen opened without its parts");
}

#[test]
fn edited_theme_files_are_read_anew_only_while_watched_and_a_mistake_keeps_the_old_look() {
    let themes = themes_with_classic("watch");
    let (mut host, inventory) = host_on_classic(&themes);
    themes.write("classic", "inventory.ui", MODERN_STRUCTURE);
    assert!(host.reload_changed_theme().is_none(), "nobody watches yet");
    host.watch_theme_files();
    assert!(host.reload_changed_theme().is_none(), "nothing changed since the watch began");
    assert_eq!(part_kinds(&host, inventory).len(), 3);

    themes.write("classic", "inventory.css", "#inventory { width: 120; height: 80; }");
    assert!(host.reload_changed_theme().is_some_and(|outcome| outcome.is_ok()));
    assert_eq!(part_kinds(&host, inventory).len(), 4, "the structure edited before the watch began comes along");
    assert!(host.reload_changed_theme().is_none());

    // Saved half way through an edit: reported once, the look stays.
    themes.write("classic", "inventory.css", "#inventory { width: }");
    assert!(host.reload_changed_theme().is_some_and(|outcome| outcome.is_err()));
    assert!(host.reload_changed_theme().is_none());
    assert_eq!(part_kinds(&host, inventory).len(), 4);
    themes.write("classic", "inventory.css", "#inventory { width: 140; }");
    assert!(host.reload_changed_theme().is_some_and(|outcome| outcome.is_ok()));
}

#[test]
fn a_theme_without_a_screen_borrows_it_from_the_modern_theme() {
    let themes = themes_with_classic("borrow");
    themes.write("modern", "inventory.ui", MODERN_STRUCTURE);
    themes.write("modern", "inventory.css", "");
    themes.write("old", "common.css", "");
    let (mut host, inventory) = host_on_classic(&themes);
    assert_eq!(host.borrowed_screens().count(), 0);
    host.set_theme_directory(themes.library.theme_directory("old")).unwrap();
    assert_eq!(part_kinds(&host, inventory), ["window", "panel", "slots", "text"]);
    assert_eq!(host.borrowed_screens().collect::<Vec<_>>(), ["inventory"]);
    // A theme that has the screen keeps to its contract; one that is not there lends nothing.
    themes.write("old", "inventory.ui", "window#inventory { slots#bag }");
    themes.write("old", "inventory.css", "");
    assert!(host.reload_theme().is_err());
    assert!(host.set_theme_directory(themes.library.theme_directory("nowhere")).is_err());
}
