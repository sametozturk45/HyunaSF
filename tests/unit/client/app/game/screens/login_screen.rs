//! Unit tests of `src/client/app/src/game/screens/login_screen.rs`; compiled into that module as its `tests` child.

use std::time::Duration;

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ElementId, ScreenView};

use super::*;
use crate::interface_theme::ThemeLibrary;

const THEMES: [&str; 2] = ["classic", "modern"];

fn opened(theme_name: &str) -> (InterfaceHost, LoginScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let mut screen = LoginScreen::open(&mut host, "Test".into(), vec!["First".into(), "Second".into(), "Third".into()], 0).unwrap();
    screen.show_saved_accounts(&mut host, [Some("hero"), None].into_iter());
    (host, screen)
}

fn click(host: &InterfaceHost, screen: &LoginScreen, id: &str) -> InterfaceEvent {
    InterfaceEvent::ButtonClicked { screen: screen.handle, button: host.desktop.view(screen.handle).unwrap().structure().find(id).unwrap() }
}

/// Every part of the screen, parents before their children.
fn parts_of(view: &ScreenView) -> Vec<ElementId> {
    let mut parts = view.structure().roots().to_vec();
    let mut next = 0;
    while next < parts.len() {
        parts.extend(&view.structure().element(parts[next]).children);
        next += 1;
    }
    parts
}

/// A click on the button with `class` in a row of a list; the row itself when it is that button.
fn click_in_row(host: &InterfaceHost, screen: &LoginScreen, list_id: &str, row_number: usize, class: &str) -> InterfaceEvent {
    let view = host.desktop.view(screen.handle).unwrap();
    let is_it = |button: &ElementId| view.list_row_of(*button) == Some((list_id, row_number)) && view.structure().element(*button).kind == "button" && view.is_inside_class(*button, class);
    let button = parts_of(view).into_iter().find(is_it).unwrap_or_else(|| panic!("no .{class} in row {row_number} of {list_id}"));
    InterfaceEvent::ButtonClicked { screen: screen.handle, button }
}

fn enter(host: &mut InterfaceHost) -> InterfaceEvent {
    assert!(host.desktop.enter_pressed(), "an input has the keyboard");
    host.desktop.take_events().pop().unwrap()
}

fn credentials(login: &str, password: &str) -> Credentials {
    Credentials { login: login.into(), password: password.into() }
}

#[test]
fn the_enter_key_goes_from_the_account_to_the_password_and_then_logs_in() {
    for theme_name in THEMES {
        let (mut host, mut screen) = opened(theme_name);
        host.desktop.text_typed("hero");
        let entered = enter(&mut host);
        assert_eq!(screen.handle_event(&mut host, &entered), None);
        host.desktop.text_typed("a password longer than allowed");
        let entered = enter(&mut host);
        assert_eq!(screen.handle_event(&mut host, &entered), Some(LoginRequest::LogIn(credentials("hero", "a password longe"))), "{theme_name}");
    }
}

#[test]
fn what_is_missing_is_told_and_gets_the_keyboard() {
    let (mut host, mut screen) = opened("modern");
    let login_click = click(&host, &screen, LOGIN_BUTTON_ID);
    assert_eq!(screen.handle_event(&mut host, &login_click), None);
    assert_eq!(screen.notice, Notice { text: NO_ACCOUNT_TYPED_KEY.into(), is_problem: true });
    host.desktop.text_typed("hero");
    assert_eq!(screen.handle_event(&mut host, &login_click), None);
    assert_eq!(screen.notice.text, NO_PASSWORD_TYPED_KEY);
    host.desktop.text_typed("secret");
    assert_eq!(screen.handle_event(&mut host, &login_click), Some(LoginRequest::LogIn(credentials("hero", "secret"))));
}

#[test]
fn a_saved_account_logs_in_and_is_deleted_and_a_free_place_takes_what_is_typed() {
    for theme_name in THEMES {
        let (mut host, mut screen) = opened(theme_name);
        let [use_click, delete_click, save_click] = [(0, USE_CLASS), (0, DELETE_CLASS), (1, SAVE_CLASS)].map(|(row, class)| click_in_row(&host, &screen, SAVED_ACCOUNTS_ID, row, class));
        assert_eq!(screen.handle_event(&mut host, &use_click), Some(LoginRequest::LogInWithSaved { place: 0 }));
        assert_eq!(screen.handle_event(&mut host, &delete_click), Some(LoginRequest::DeleteAccount { place: 0 }));
        assert_eq!(screen.handle_event(&mut host, &save_click), None, "nothing is typed");
        assert_eq!(screen.notice.text, NOTHING_TO_SAVE_KEY);
        host.desktop.text_typed("other");
        host.desktop.focus_next_input();
        host.desktop.text_typed("pw");
        assert_eq!(screen.handle_event(&mut host, &save_click), Some(LoginRequest::SaveAccount { place: 1, account: credentials("other", "pw") }));
    }
}

#[test]
fn the_key_of_a_free_place_says_that_nothing_is_saved_there() {
    let (mut host, mut screen) = opened("modern");
    assert_eq!(screen.saved_account_key_pressed(&mut host, 0), Some(LoginRequest::LogInWithSaved { place: 0 }));
    assert_eq!(screen.saved_account_key_pressed(&mut host, 1), None);
    assert_eq!(screen.notice.text, NO_SAVED_ACCOUNT_KEY);
}

#[test]
fn channels_are_chosen_with_a_click_and_around_with_the_keys() {
    for theme_name in THEMES {
        let (mut host, mut screen) = opened(theme_name);
        let second = click_in_row(&host, &screen, CHANNELS_ID, 1, CHANNEL_TEMPLATE);
        assert_eq!(screen.handle_event(&mut host, &second), Some(LoginRequest::ChooseChannel { index: 1 }));
        assert_eq!(screen.step_channel(-1), Some(LoginRequest::ChooseChannel { index: 2 }));
        screen.choose_channel(&mut host, 2);
        assert_eq!(screen.step_channel(1), Some(LoginRequest::ChooseChannel { index: 0 }));
    }
}

#[test]
fn while_connecting_only_cancelling_and_leaving_are_taken() {
    let (mut host, mut screen) = opened("modern");
    let clicks = [click(&host, &screen, LOGIN_BUTTON_ID), click_in_row(&host, &screen, CHANNELS_ID, 1, CHANNEL_TEMPLATE), click_in_row(&host, &screen, SAVED_ACCOUNTS_ID, 0, USE_CLASS)];
    assert_eq!(screen.escape_pressed(), None);
    screen.login_began(&mut host);
    for refused in &clicks {
        assert_eq!(screen.handle_event(&mut host, refused), None);
    }
    assert_eq!((screen.step_channel(1), screen.saved_account_key_pressed(&mut host, 0)), (None, None));
    assert_eq!(screen.escape_pressed(), Some(LoginRequest::CancelLogin));
    let (cancel, exit) = (click(&host, &screen, CANCEL_BUTTON_ID), click(&host, &screen, EXIT_BUTTON_ID));
    assert_eq!((screen.handle_event(&mut host, &cancel), screen.handle_event(&mut host, &exit)), (Some(LoginRequest::CancelLogin), Some(LoginRequest::Exit)));
    screen.login_ended(&mut host, Some("no".into()));
    assert!(screen.notice.is_problem && host.desktop.view(screen.handle).unwrap().has_class(NOTICE_ID, PROBLEM_CLASS));
    assert!(screen.handle_event(&mut host, &clicks[1]).is_some());
}

#[test]
fn another_theme_shows_the_same_state() {
    let (mut host, mut screen) = opened("classic");
    host.desktop.text_typed("hero");
    host.desktop.focus_next_input();
    host.desktop.text_typed("secret");
    screen.remember_typed(&host);
    screen.set_channel_state(&mut host, 1, ChannelState::Open { delay: Duration::from_millis(12) });
    screen.set_channel_state(&mut host, 2, ChannelState::Closed);
    screen.choose_channel(&mut host, 1);
    let summary = screen.summary();
    assert!(summary.starts_with("First: Bakılıyor…, *Second: Açık, Third: Kapalı · 1 kayıtlı hesap"), "{summary}");
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("modern")).unwrap();
    screen.refresh(&mut host);
    let view = host.desktop.view(screen.handle).unwrap();
    assert_eq!((view.text(ACCOUNT_ID), view.text(PASSWORD_ID), view.text(SERVER_NAME_ID)), (Some("hero"), Some("secret"), Some("Test")));
    let rows: Vec<_> = parts_of(view).into_iter().filter(|element| view.list_row_of(*element).is_some_and(|(list, _)| list == CHANNELS_ID) && view.is_inside_class(*element, CHOSEN_CLASS) && view.is_inside_class(*element, OPEN_CLASS)).collect();
    assert!(!rows.is_empty(), "the chosen channel is open");
    screen.take_keyboard(&mut host);
    host.desktop.text_typed("!");
    assert_eq!(host.desktop.view(screen.handle).unwrap().text(PASSWORD_ID), Some("secret!"), "the keyboard is where something may be missing");
}
