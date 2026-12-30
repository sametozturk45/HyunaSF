//! Unit tests of `src/client/app/src/game/screens/character_select_screen.rs`; compiled into that module as its `tests`
//! child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::ElementId;

use super::*;
use crate::interface_theme::ThemeLibrary;

const THEMES: [&str; 2] = ["classic", "modern"];

fn character(slot: u8, name: &str) -> CharacterSummary {
    CharacterSummary { slot, name: name.into(), level: 30, race: 2, play_minutes: 125, vitality: 90, strength: 45, ..CharacterSummary::default() }
}

/// An account with characters in the second and the fourth place.
fn opened(theme_name: &str) -> (InterfaceHost, CharacterSelectScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let mut screen = CharacterSelectScreen::open(&mut host).unwrap();
    screen.set_shown(&mut host, true);
    screen.show_characters(&mut host, vec![character(1, "Hero"), character(3, "Second")], 2);
    (host, screen)
}

fn click(host: &mut InterfaceHost, screen: &mut CharacterSelectScreen, id: &str) -> Option<CharacterSelectRequest> {
    let button = host.desktop.view(screen.handle).unwrap().structure().find(id).unwrap();
    screen.handle_event(host, &InterfaceEvent::ButtonClicked { screen: screen.handle, button })
}

fn click_place(host: &mut InterfaceHost, screen: &mut CharacterSelectScreen, place: usize) {
    let view = host.desktop.view(screen.handle).unwrap();
    let mut parts = view.structure().roots().to_vec();
    let mut next = 0;
    while next < parts.len() {
        parts.extend(&view.structure().element(parts[next]).children);
        next += 1;
    }
    let is_row = |part: &ElementId| view.list_row_of(*part) == Some((CHARACTERS_ID, place)) && view.structure().element(*part).kind == "button";
    let button = parts.into_iter().find(is_row).unwrap();
    assert_eq!(screen.handle_event(host, &InterfaceEvent::ButtonClicked { screen: screen.handle, button }), None);
}

fn text(host: &InterfaceHost, screen: &CharacterSelectScreen, id: &str) -> String {
    host.desktop.view(screen.handle).unwrap().text(id).unwrap_or_default().to_owned()
}

#[test]
fn the_first_character_is_chosen_wherever_it_is_and_every_place_has_a_row() {
    for theme_name in THEMES {
        let (mut host, mut screen) = opened(theme_name);
        assert_eq!((text(&host, &screen, NAME_ID).as_str(), text(&host, &screen, LEVEL_ID).as_str()), ("Hero", "30"));
        assert_eq!(text(&host, &screen, PLAY_TIME_ID), "2 saat 5 dakika");
        click_place(&mut host, &mut screen, 3);
        assert_eq!(text(&host, &screen, NAME_ID), "Second");
        click_place(&mut host, &mut screen, 0);
        assert_eq!((text(&host, &screen, NAME_ID).as_str(), text(&host, &screen, LEVEL_ID).as_str()), ("", ""));
        assert_eq!(text(&host, &screen, NOTICE_ID), FREE_PLACE_TEXT);
    }
}

#[test]
fn the_steps_go_around_all_places() {
    let (mut host, mut screen) = opened("modern");
    screen.step_place(&mut host, -2);
    assert_eq!(screen.chosen_character().unwrap().name, "Second");
    screen.step_place(&mut host, 1);
    assert_eq!((screen.chosen_place, screen.chosen_character()), (0, None));
}

#[test]
fn nobody_starts_from_a_free_place_and_a_start_happens_once() {
    let (mut host, mut screen) = opened("modern");
    screen.choose_place(&mut host, 0);
    assert_eq!(click(&mut host, &mut screen, START_BUTTON_ID), None);
    screen.choose_place(&mut host, 1);
    assert_eq!(click(&mut host, &mut screen, START_BUTTON_ID), Some(CharacterSelectRequest::Start));
    assert_eq!(screen.start(&mut host), None);
    // Whoever sets out stays the chosen one.
    screen.choose_place(&mut host, 3);
    assert_eq!(screen.chosen_character().unwrap().name, "Hero");
    assert_eq!(screen.escape_pressed(&mut host), Some(CharacterSelectRequest::Leave));
}

#[test]
fn a_character_is_deleted_only_with_a_code() {
    for theme_name in THEMES {
        let (mut host, mut screen) = opened(theme_name);
        click(&mut host, &mut screen, DELETE_BUTTON_ID);
        assert!(host.desktop.holds_keyboard(), "the code can be typed at once");
        assert_eq!(click(&mut host, &mut screen, DELETE_ACCEPT_ID), None);
        assert_eq!(screen.notice, Notice { text: NO_CODE_TEXT.into(), is_problem: true });
        assert_eq!(screen.start(&mut host), None, "the question comes first");

        host.desktop.text_typed("12345678");
        assert!(host.desktop.enter_pressed());
        let entered = host.desktop.take_events().pop().unwrap();
        assert_eq!(screen.handle_event(&mut host, &entered), Some(CharacterSelectRequest::Delete { slot: 1, code: DeletionCode("1234567".into()) }));
        assert!(!host.desktop.holds_keyboard());
        assert_eq!(text(&host, &screen, DELETE_CODE_ID), "", "the code does not stay on the screen");
        assert_eq!(click(&mut host, &mut screen, DELETE_BUTTON_ID), None);
        assert!(!screen.is_deletion_asked, "one deletion at a time");
    }
}

#[test]
fn only_the_server_takes_a_character_away() {
    let (mut host, mut screen) = opened("modern");
    screen.deletion_answered(&mut host, 1, false);
    assert_eq!(screen.chosen_character().unwrap().name, "Hero");
    assert!(screen.notice.is_problem);
    screen.deletion_answered(&mut host, 1, true);
    assert_eq!(screen.chosen_character(), None);
    assert!(!screen.notice.is_problem);
    assert_eq!(text(&host, &screen, NAME_ID), "");
}

#[test]
fn the_escape_key_takes_the_question_back_before_it_leaves() {
    let (mut host, mut screen) = opened("modern");
    click(&mut host, &mut screen, DELETE_BUTTON_ID);
    host.desktop.text_typed("123");
    assert_eq!(screen.escape_pressed(&mut host), None);
    assert!(!host.desktop.holds_keyboard());
    assert_eq!(text(&host, &screen, DELETE_CODE_ID), "");
    assert_eq!(screen.escape_pressed(&mut host), Some(CharacterSelectRequest::Leave));
}

#[test]
fn another_theme_goes_on_with_the_open_question() {
    let (mut host, mut screen) = opened("modern");
    screen.choose_place(&mut host, 3);
    click(&mut host, &mut screen, DELETE_BUTTON_ID);
    host.desktop.text_typed("123");
    screen.remember_typed(&host);
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("classic")).unwrap();
    screen.refresh(&mut host);
    screen.take_keyboard(&mut host);
    assert_eq!((text(&host, &screen, NAME_ID).as_str(), text(&host, &screen, DELETE_CODE_ID).as_str()), ("Second", "123"));
    assert!(host.desktop.holds_keyboard());
}

#[test]
fn men_and_women_of_a_job_share_its_name() {
    assert_eq!([0, 4, 1, 5, 2, 6, 3, 7, 8].map(job_name_key), ["JOB_WARRIOR", "JOB_WARRIOR", "JOB_ASSASSIN", "JOB_ASSASSIN", "JOB_SURA", "JOB_SURA", "JOB_SHAMAN", "JOB_SHAMAN", "JOB_WOLFMAN"]);
}

#[test]
fn the_play_time_leaves_out_what_is_zero() {
    assert_eq!([0, 59, 60, 61].map(play_time_text), ["0 dakika", "59 dakika", "1 saat", "1 saat 1 dakika"]);
}
