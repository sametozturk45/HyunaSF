//! Unit tests of `src/client/app/src/game/screens/count_dialog.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::TextEditKey;

use super::*;
use crate::interface_theme::ThemeLibrary;

fn classic_dialog() -> (InterfaceHost, CountDialog) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("classic"), InterfaceTexts::default());
    let dialog = CountDialog::open(&mut host).unwrap();
    (host, dialog)
}

fn text(host: &InterfaceHost, dialog: &CountDialog, id: &str) -> String {
    host.desktop.view(dialog.handle).unwrap().text(id).unwrap_or_default().to_owned()
}

/// Replaces what the input holds with `typed`, as the keyboard would.
fn retype(host: &mut InterfaceHost, typed: &str) {
    for _ in 0..MAXIMUM_DIGITS {
        host.desktop.edit_key_pressed(TextEditKey::Backspace);
    }
    host.desktop.text_typed(typed);
}

fn answers(host: &mut InterfaceHost, dialog: &CountDialog) -> Vec<CountAnswer> {
    host.desktop.take_events().iter().filter_map(|event| dialog.handle_event(host, event)).collect()
}

fn click(host: &mut InterfaceHost, dialog: &CountDialog, button_id: &str) -> Option<CountAnswer> {
    let button = host.desktop.view(dialog.handle).unwrap().structure().find(button_id).unwrap();
    dialog.handle_event(host, &InterfaceEvent::ButtonClicked { screen: dialog.handle, button })
}

#[test]
fn it_opens_with_one_in_its_input_which_has_the_keyboard() {
    let (mut host, mut dialog) = classic_dialog();
    assert!(!dialog.is_shown(&host) && !host.desktop.holds_keyboard());
    dialog.ask(&mut host, "Eşya No".to_owned(), 20);
    assert!(dialog.is_shown(&host) && host.desktop.holds_keyboard());
    assert_eq!((text(&host, &dialog, TITLE_ID), text(&host, &dialog, COUNT_ID), text(&host, &dialog, LIMIT_ID)), ("Eşya No".to_owned(), "1".to_owned(), " / 20".to_owned()));
    // Typing goes after the 1; only digits are taken, six at most.
    host.desktop.text_typed("2a");
    assert_eq!(text(&host, &dialog, COUNT_ID), "12");
    host.desktop.text_typed("3456789");
    assert_eq!(text(&host, &dialog, COUNT_ID), "123456");
    // Asked again, it starts anew.
    dialog.ask(&mut host, "Eşya No".to_owned(), 5);
    assert_eq!((text(&host, &dialog, COUNT_ID), text(&host, &dialog, LIMIT_ID)), ("1".to_owned(), " / 5".to_owned()));
}

#[test]
fn the_enter_key_and_the_accept_button_answer_with_the_count_held_to_the_limit() {
    let (mut host, mut dialog) = classic_dialog();
    for (typed, answer) in [("7", CountAnswer::Count(7)), ("20", CountAnswer::Count(20)), ("999", CountAnswer::Count(20)), ("0", CountAnswer::Cancel), ("", CountAnswer::Cancel)] {
        dialog.ask(&mut host, String::new(), 20);
        retype(&mut host, typed);
        assert!(host.desktop.enter_pressed());
        assert_eq!(answers(&mut host, &dialog), [answer], "typed {typed:?}");
        assert!(!dialog.is_shown(&host) && !host.desktop.holds_keyboard(), "an answer closes the window");
    }
    dialog.ask(&mut host, String::new(), 20);
    retype(&mut host, "3");
    assert_eq!(click(&mut host, &dialog, ACCEPT_ID), Some(CountAnswer::Count(3)));
}

#[test]
fn the_cancel_button_and_the_escape_key_answer_with_nothing() {
    let (mut host, mut dialog) = classic_dialog();
    dialog.ask(&mut host, String::new(), 20);
    assert_eq!(click(&mut host, &dialog, CANCEL_ID), Some(CountAnswer::Cancel));
    assert!(!dialog.is_shown(&host));
    dialog.ask(&mut host, String::new(), 20);
    assert!(host.desktop.escape_pressed());
    assert_eq!(answers(&mut host, &dialog), [CountAnswer::Cancel]);
    assert!(!host.desktop.holds_keyboard());
}
