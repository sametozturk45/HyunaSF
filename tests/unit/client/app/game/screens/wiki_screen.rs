//! Unit tests of `src/client/app/src/game/screens/wiki_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, PaintContent};

use super::*;
use crate::interface_theme::ThemeLibrary;

/// Sizes without a renderer.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([16.0, 16.0])
    }
}

/// Every text the window draws.
fn drawn_texts(host: &mut InterfaceHost, screen: &WikiScreen) -> Vec<String> {
    host.desktop.layout(InterfaceSurface { viewport_size: [1600.0, 900.0], scale: 1.0 }, &RoughSizes);
    let commands = host.desktop.view(screen.handle).unwrap().paint(&RoughSizes);
    commands.into_iter().filter_map(|command| if let PaintContent::Text { text, .. } = command.content { Some(text) } else { None }).collect()
}

#[test]
fn the_window_starts_hidden_and_lists_every_shortcut_under_its_heading() {
    let library = ThemeLibrary::discover().unwrap();
    for theme_name in ["classic", "modern"] {
        let mut host = InterfaceHost::new(library.theme_directory(theme_name), InterfaceTexts::default());
        let screen = WikiScreen::open(&mut host).unwrap();
        assert!(!screen.is_shown(&host), "{theme_name}");
        screen.toggle(&mut host);
        assert!(screen.is_shown(&host), "{theme_name}");
        let texts = drawn_texts(&mut host, &screen);
        for expected in ["Kısayol Tuşları", "Canavara sol tık (basılı tut) ya da Boşluk", "Saldır", "Enter", "Sohbet"] {
            assert!(texts.iter().any(|text| text == expected), "{theme_name}: {expected} in {texts:?}");
        }
        screen.toggle(&mut host);
        assert!(!screen.is_shown(&host), "{theme_name}");
    }
}

#[test]
fn the_rows_survive_a_change_of_theme() {
    let library = ThemeLibrary::discover().unwrap();
    let mut host = InterfaceHost::new(library.theme_directory("classic"), InterfaceTexts::default());
    let screen = WikiScreen::open(&mut host).unwrap();
    screen.toggle(&mut host);
    host.set_theme_directory(library.theme_directory("modern")).unwrap();
    screen.refresh(&mut host);
    assert!(screen.is_shown(&host));
    assert!(drawn_texts(&mut host, &screen).iter().any(|text| text == "Özel envanter"));
}
