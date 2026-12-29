//! Unit tests of `src/client/app/src/game/screens/whisper_screen.rs`; compiled into that module as its `tests` child.
//! What the windows do with their conversations is tested in `whisper_windows.rs`.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface};

use super::*;
use crate::game::whispers::Whispers;
use crate::interface_theme::ThemeLibrary;

struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([16.0, 16.0])
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 2.0 };

fn window(theme_name: &str) -> (InterfaceHost, WhisperScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let mut window = WhisperScreen::open(&mut host).unwrap();
    window.show_conversation(&mut host, Whispers::default().open("Cabbar"), [0.0, 0.0]);
    (host, window)
}

fn size_of(host: &mut InterfaceHost, window: &WhisperScreen, id: &str) -> [f32; 2] {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(window.handle).unwrap();
    let rectangle = view.rectangle(view.structure().find(id).unwrap());
    [rectangle.width, rectangle.height]
}

#[test]
fn the_grip_makes_the_window_larger_and_its_lines_with_it() {
    for theme_name in ["classic", "modern"] {
        let (mut host, mut window) = window(theme_name);
        assert_eq!(size_of(&mut host, &window, WINDOW_ID), [560.0, 400.0], "{theme_name}");
        let lines_before = size_of(&mut host, &window, LINES_ID);
        let grip = host.desktop.view(window.handle).unwrap().structure().find(GRIP_ID).unwrap();
        let screen = window.handle;
        let mut drag = |distance: [f32; 2]| {
            window.handle_event(&mut host, &InterfaceEvent::PartDragged { screen, part: grip, distance });
            (size_of(&mut host, &window, WINDOW_ID), size_of(&mut host, &window, LINES_ID))
        };
        let (window_size, lines_size) = drag([50.0, 30.0]);
        assert_eq!(window_size, [660.0, 460.0], "{theme_name}");
        assert_eq!(lines_size, [lines_before[0] + 100.0, lines_before[1] + 60.0], "{theme_name}");
        assert_eq!(drag([-900.0, -900.0]).0, LEAST_SIZE.map(|side| side * 2.0), "{theme_name}");
    }
}

#[test]
fn as_many_letters_can_be_typed_as_the_window_holds() {
    let (mut host, mut window) = window("modern");
    window.take_keyboard(&mut host);
    host.desktop.text_typed(&"a".repeat(300));
    window.remember_typed(&host);
    assert_eq!(window.typed_text.len(), typed_length_limit(STARTING_SIZE[0]));
}

#[test]
fn a_hidden_window_answers_nothing() {
    let (mut host, mut window) = window("modern");
    let close_button = host.desktop.view(window.handle).unwrap().structure().find(CLOSE_ID).unwrap();
    let click = InterfaceEvent::ButtonClicked { screen: window.handle, button: close_button };
    assert_eq!(window.handle_event(&mut host, &click), Some(WhisperWindowRequest::Close));
    window.free(&mut host);
    assert_eq!(window.handle_event(&mut host, &click), None);
}
