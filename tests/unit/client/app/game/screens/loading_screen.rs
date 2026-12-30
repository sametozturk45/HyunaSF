//! Unit tests of `src/client/app/src/game/screens/loading_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::interface_theme::ThemeLibrary;

fn opened(theme_name: &str) -> (InterfaceHost, LoadingScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let screen = LoadingScreen::open(&mut host).unwrap();
    (host, screen)
}

fn text(host: &InterfaceHost, screen: &LoadingScreen, id: &str) -> String {
    host.desktop.view(screen.handle).unwrap().text(id).unwrap_or_default().to_owned()
}

#[test]
fn the_screen_says_where_the_way_leads_and_how_far_it_is() {
    for theme_name in ["classic", "modern"] {
        let (mut host, mut screen) = opened(theme_name);
        assert!(!host.desktop.is_shown(screen.handle), "nobody is on the way yet");
        screen.begin(&mut host, "Hero".into(), 0);
        assert_eq!((text(&host, &screen, PERCENT_ID).as_str(), text(&host, &screen, MAP_NAME_ID).as_str()), ("%0", ""));
        screen.set_map_name(&mut host, "Yongan".into());
        screen.set_progress(&mut host, LoadingProgress::Loading(0.625));
        assert_eq!((text(&host, &screen, PERCENT_ID).as_str(), text(&host, &screen, MAP_NAME_ID).as_str()), ("%62", "Yongan"));
        // The next way starts at its beginning.
        screen.begin(&mut host, "Hero".into(), 1);
        assert_eq!((text(&host, &screen, PERCENT_ID).as_str(), text(&host, &screen, MAP_NAME_ID).as_str()), ("%0", ""));
    }
}

#[test]
fn every_way_has_another_picture_and_only_one() {
    let (mut host, mut screen) = opened("modern");
    for roll in 0..5 {
        screen.begin(&mut host, "Hero".into(), roll);
        let view = host.desktop.view(screen.handle).unwrap();
        let classes = &view.structure().element(view.structure().find(BACKGROUND_ID).unwrap()).classes;
        assert_eq!(classes.iter().filter(|class| class.starts_with("picture-")).collect::<Vec<_>>(), [PICTURE_CLASSES[roll % 4]]);
    }
}

#[test]
fn another_theme_shows_the_same_way() {
    let (mut host, mut screen) = opened("modern");
    screen.begin(&mut host, "Hero".into(), 2);
    screen.set_progress(&mut host, LoadingProgress::Loading(0.5));
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("classic")).unwrap();
    screen.refresh(&mut host);
    assert_eq!(text(&host, &screen, PERCENT_ID), "%50");
}
