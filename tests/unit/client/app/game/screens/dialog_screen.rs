//! Unit tests of `src/client/app/src/game/screens/dialog_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, PaintContent};

use super::*;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([32.0, 32.0])
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };

fn classic_host() -> InterfaceHost {
    InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("classic"), InterfaceTexts::default())
}

fn clicked(host: &InterfaceHost, dialog: &DialogScreen, button_id: &str) -> InterfaceEvent {
    InterfaceEvent::ButtonClicked { screen: dialog.handle, button: host.desktop.view(dialog.handle).unwrap().structure().find(button_id).unwrap() }
}

/// The texts the dialog draws.
fn drawn_texts(host: &mut InterfaceHost, dialog: &DialogScreen) -> Vec<String> {
    host.desktop.layout(SURFACE, &RoughSizes);
    let commands = host.desktop.view(dialog.handle).unwrap().paint(&RoughSizes);
    commands.into_iter().filter_map(|command| if let PaintContent::Text { text, .. } = command.content { Some(text) } else { None }).collect()
}

#[test]
fn a_dialog_is_hidden_until_it_asks_and_shows_its_message() {
    let mut host = classic_host();
    let mut dialog = DialogScreen::open(&mut host, &ITEM_QUESTION).unwrap();
    assert!(!dialog.is_shown(&host));
    dialog.ask(&mut host, "Kılıç atmak istiyor musun?".to_owned());
    assert!(dialog.is_shown(&host));
    assert!(drawn_texts(&mut host, &dialog).contains(&"Kılıç atmak istiyor musun?".to_owned()));
    // Another theme's look, read anew, says the same.
    host.reload_theme().unwrap();
    dialog.refresh(&mut host);
    assert!(drawn_texts(&mut host, &dialog).contains(&"Kılıç atmak istiyor musun?".to_owned()));
}

#[test]
fn a_click_on_a_button_gives_its_answer_and_hides_the_dialog() {
    for (button_id, answer) in [("accept", DialogAnswer::Accept), ("destroy", DialogAnswer::Destroy), ("cancel", DialogAnswer::Cancel)] {
        let mut host = classic_host();
        let mut dialog = DialogScreen::open(&mut host, &ITEM_QUESTION).unwrap();
        dialog.ask(&mut host, "?".to_owned());
        let event = clicked(&host, &dialog, button_id);
        assert_eq!(dialog.handle_event(&mut host, &event), Some(answer));
        assert!(!dialog.is_shown(&host));
    }
}

#[test]
fn the_escape_key_refuses_and_other_screens_events_are_not_answers() {
    let mut host = classic_host();
    let mut question = DialogScreen::open(&mut host, &ITEM_QUESTION).unwrap();
    let mut popup = DialogScreen::open(&mut host, &POPUP).unwrap();
    question.ask(&mut host, "?".to_owned());
    popup.ask(&mut host, "!".to_owned());
    // The popup was asked last: it is in front and the Escape key hides it, not the question.
    assert!(host.desktop.escape_pressed());
    let events = host.desktop.take_events();
    assert_eq!(events.iter().filter_map(|event| question.handle_event(&mut host, event)).count(), 0);
    assert_eq!(events.iter().filter_map(|event| popup.handle_event(&mut host, event)).collect::<Vec<_>>(), [DialogAnswer::Cancel]);
    assert!(question.is_shown(&host) && !popup.is_shown(&host));
    let popup_button = clicked(&host, &popup, "accept");
    assert_eq!(question.handle_event(&mut host, &popup_button), None);
    assert!(question.is_shown(&host));
}

#[test]
fn a_dialog_opens_where_its_theme_puts_it_however_far_it_was_dragged() {
    let mut host = classic_host();
    let mut dialog = DialogScreen::open(&mut host, &POPUP).unwrap();
    dialog.ask(&mut host, "!".to_owned());
    host.desktop.view_mut(dialog.handle).unwrap().set_offset([120.0, -40.0]);
    dialog.ask(&mut host, "!!".to_owned());
    assert_eq!(host.desktop.view(dialog.handle).unwrap().offset(), [0.0, 0.0]);
    // In the middle of the surface, like the old client's `SetCenterPosition` (which halves the odd height down).
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(dialog.handle).unwrap();
    let rectangle = view.rectangle(view.structure().find("popup-dialog").unwrap());
    assert_eq!((rectangle.left, rectangle.top, rectangle.width, rectangle.height), (500.0, 348.0, 280.0, 105.0));
}
