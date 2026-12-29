//! Unit tests of `src/client/app/src/game/screens/storage_password_dialog.rs`; compiled into that module as its `tests`
//! child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::interface_theme::ThemeLibrary;

fn host() -> InterfaceHost {
    InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), InterfaceTexts::default())
}

fn button_click(host: &InterfaceHost, screen: ScreenHandle, id: &str) -> InterfaceEvent {
    InterfaceEvent::ButtonClicked { screen, button: host.desktop.view(screen).unwrap().structure().find(id).unwrap() }
}

/// The Enter key in the input that has the keyboard.
fn enter(host: &mut InterfaceHost) -> InterfaceEvent {
    assert!(host.desktop.enter_pressed());
    host.desktop.take_events().pop().unwrap()
}

#[test]
fn the_typed_password_opens_the_storage_it_was_asked_for_and_is_forgotten() {
    let mut host = host();
    let mut dialog = StoragePasswordDialog::open(&mut host).unwrap();
    dialog.ask(&mut host, StorageKind::Mall);
    let nothing_typed = enter(&mut host);
    assert_eq!(dialog.handle_event(&mut host, &nothing_typed), None);
    assert!(host.desktop.is_shown(dialog.handle) && host.desktop.holds_keyboard(), "it goes on asking");
    host.desktop.text_typed("12345678");
    let accepted = enter(&mut host);
    assert_eq!(dialog.handle_event(&mut host, &accepted).as_deref(), Some("/mall_password 123456"));
    assert_eq!((dialog.asked_kind(), typed(&host, dialog.handle, PASSWORD_ID).as_str()), (None, ""));
    assert!(!host.desktop.is_shown(dialog.handle) && !host.desktop.holds_keyboard());
}

#[test]
fn a_refused_question_says_nothing() {
    let mut host = host();
    let mut dialog = StoragePasswordDialog::open(&mut host).unwrap();
    for refusal in [button_click(&host, dialog.handle, CANCEL_ID), InterfaceEvent::ScreenHidden { screen: dialog.handle }] {
        dialog.ask(&mut host, StorageKind::Safebox);
        host.desktop.text_typed("1234");
        assert_eq!(dialog.handle_event(&mut host, &refusal), None);
        assert_eq!((dialog.asked_kind(), typed(&host, dialog.handle, PASSWORD_ID).as_str()), (None, ""));
    }
}

#[test]
fn the_enter_key_goes_through_the_inputs_and_asks_in_the_last_one() {
    let mut host = host();
    let dialog = StoragePasswordChangeDialog::open(&mut host).unwrap();
    dialog.ask(&mut host);
    for password in ["000000", "Kale7"] {
        host.desktop.text_typed(password);
        let entered = enter(&mut host);
        assert_eq!(dialog.handle_event(&mut host, &entered), None);
    }
    host.desktop.text_typed("Kale7");
    let entered = enter(&mut host);
    assert_eq!(dialog.handle_event(&mut host, &entered), Some(PasswordChange::Ask { line: "/safebox_change_password 000000 Kale7".to_owned() }));
    assert!(!host.desktop.is_shown(dialog.handle));
    assert!(CHANGE_INPUT_IDS.iter().all(|id| typed(&host, dialog.handle, id).is_empty()));
}

#[test]
fn a_mistyped_new_password_is_typed_again() {
    let mut host = host();
    let dialog = StoragePasswordChangeDialog::open(&mut host).unwrap();
    dialog.ask(&mut host);
    for password in ["000000", "abc", "abd"] {
        host.desktop.text_typed(password);
        host.desktop.focus_next_input();
    }
    let accepted = button_click(&host, dialog.handle, ACCEPT_ID);
    assert_eq!(dialog.handle_event(&mut host, &accepted), Some(PasswordChange::Refused(PasswordRefusal::Different)));
    assert!(host.desktop.is_shown(dialog.handle));
    host.desktop.text_typed("x");
    assert_eq!(CHANGE_INPUT_IDS.map(|id| typed(&host, dialog.handle, id)), ["000000", "x", ""]);
}
