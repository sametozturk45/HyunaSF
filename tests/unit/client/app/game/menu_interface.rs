//! Unit tests of `src/client/app/src/game/menu_interface.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::interface_theme::ThemeLibrary;

/// A menu whose channels are at ports nobody listens on, and the accounts file in a folder of its own.
struct Sample {
    menu: MenuInterface,
    directory: PathBuf,
}

impl Sample {
    fn new(test_name: &str) -> Self {
        let directory = std::env::temp_dir().join(format!("hyunasf-menu-{}-{test_name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        Self { menu: Self::menu_in(&directory), directory }
    }

    fn menu_in(directory: &std::path::Path) -> MenuInterface {
        let servers = ServerList::parse("name = Test\nhost = 127.0.0.1\nauth-port = 1\nchannel = 1 2 First\nchannel = 2 3 Second\n").unwrap();
        let mut menu = MenuInterface::open(ThemeLibrary::discover().unwrap().theme_directory("modern"), InterfaceTexts::default(), servers, 0, Some(AccountsFile::new(directory.join("accounts.conf"))));
        // The channels are not what these tests are about.
        menu.next_probe_at = f64::INFINITY;
        menu
    }

    /// The same files after the program was started anew.
    fn restarted(&self) -> MenuInterface {
        Self::menu_in(&self.directory)
    }
}

impl Drop for Sample {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn hero() -> Credentials {
    Credentials { login: "hero".into(), password: "secret".into() }
}

#[test]
fn a_saved_account_is_there_after_a_restart_and_its_key_logs_in() {
    let mut sample = Sample::new("saved");
    assert_eq!(sample.menu.key_pressed(KeyCode::F1), None);
    assert_eq!(sample.menu.act_on(LoginRequest::SaveAccount { place: 0, account: hero() }), None);
    let mut restarted = sample.restarted();
    assert_eq!(restarted.key_pressed(KeyCode::F1), Some(MenuRequest::LogIn(hero())));
    assert_eq!(restarted.key_pressed(KeyCode::F2), None);
}

#[test]
fn an_account_is_deleted_only_after_a_yes() {
    let mut sample = Sample::new("deleted");
    sample.menu.act_on(LoginRequest::SaveAccount { place: 0, account: hero() });
    sample.menu.act_on(LoginRequest::DeleteAccount { place: 0 });
    assert!(sample.menu.delete_question.as_ref().unwrap().is_shown(&sample.menu.host));
    // The Escape key refuses; afterwards a late answer has nothing to be about.
    assert_eq!(sample.menu.key_pressed(KeyCode::Escape), None);
    assert!(sample.menu.update(0.0).is_empty());
    sample.menu.answer_deletion(DialogAnswer::Accept);
    assert_eq!(sample.restarted().accounts.at(0), Some(&hero()));
    sample.menu.act_on(LoginRequest::DeleteAccount { place: 0 });
    sample.menu.answer_deletion(DialogAnswer::Accept);
    assert_eq!(sample.restarted().accounts, SavedAccounts::default());
}

#[test]
fn accounts_that_could_not_be_read_are_not_written_over() {
    let sample = Sample::new("unreadable");
    std::fs::create_dir_all(&sample.directory).unwrap();
    let unreadable = [0xff, 0xfe, b'x'];
    std::fs::write(sample.directory.join("accounts.conf"), unreadable).unwrap();
    let mut menu = sample.restarted();
    menu.act_on(LoginRequest::SaveAccount { place: 0, account: hero() });
    assert_eq!(std::fs::read(sample.directory.join("accounts.conf")).unwrap(), unreadable);
    assert_eq!(menu.key_pressed(KeyCode::F1), Some(MenuRequest::LogIn(hero())), "it is remembered until the program ends");
}

#[test]
fn the_chosen_channel_is_where_a_login_goes() {
    let mut sample = Sample::new("channel");
    assert_eq!((sample.menu.chosen_channel_number(), sample.menu.chosen_address().unwrap().channel_port), (Some(1), 2));
    assert_eq!(sample.menu.key_pressed(KeyCode::ArrowDown), Some(MenuRequest::RememberChannel));
    assert_eq!((sample.menu.chosen_channel_number(), sample.menu.chosen_address().unwrap().channel_port), (Some(2), 3));
}

#[test]
fn the_escape_key_cancels_a_login_and_leaves_the_screen_alone() {
    let mut sample = Sample::new("escape");
    assert_eq!(sample.menu.key_pressed(KeyCode::Escape), None);
    sample.menu.login_began();
    assert_eq!(sample.menu.key_pressed(KeyCode::Escape), Some(MenuRequest::CancelLogin));
    sample.menu.login_ended(None);
    assert_eq!(sample.menu.key_pressed(KeyCode::Escape), None);
}

fn account_of(names: &[&str]) -> SelectPhaseInfo {
    SelectPhaseInfo { empire: 1, characters: names.iter().zip(0..).map(|(name, slot)| CharacterSummary { slot, name: (*name).into(), level: 1, ..CharacterSummary::default() }).collect() }
}

#[test]
fn the_chosen_character_is_seen_setting_out_before_it_plays() {
    let mut sample = Sample::new("set-out");
    sample.menu.show_characters(account_of(&["Hero", "Second"]));
    sample.menu.key_pressed(KeyCode::Digit2);
    assert_eq!(sample.menu.previewed_character().map(|(character, is_setting_out)| (character.name.as_str(), is_setting_out)), Some(("Second", false)));
    assert_eq!(sample.menu.key_pressed(KeyCode::Enter), None);
    assert_eq!(sample.menu.previewed_character().map(|(_, is_setting_out)| is_setting_out), Some(true));
    assert_eq!(sample.menu.update(10.0), []);
    assert_eq!(sample.menu.update(10.9), []);
    assert_eq!(sample.menu.update(11.0), [MenuRequest::Play { slot: 1, name: "Second".into() }]);
}

#[test]
fn a_digit_of_the_deletion_code_chooses_nobody() {
    let mut sample = Sample::new("code-digits");
    sample.menu.show_characters(account_of(&["Hero", "Second"]));
    let button = sample.menu.host.desktop.shown_screens().find_map(|(screen, view)| Some((screen, view.structure().find("delete-button")?))).unwrap();
    let clicked = hyunasf_ui::InterfaceEvent::ButtonClicked { screen: button.0, button: button.1 };
    sample.menu.characters.as_mut().unwrap().handle_event(&mut sample.menu.host, &clicked);
    sample.menu.key_pressed(KeyCode::Digit2);
    assert_eq!(sample.menu.previewed_character().unwrap().0.name, "Hero");
    // The first escape takes the question back, the second one leaves.
    assert_eq!(sample.menu.key_pressed(KeyCode::Escape), None);
    assert_eq!(sample.menu.key_pressed(KeyCode::Escape), Some(MenuRequest::LeaveAccount));
}

#[test]
fn one_screen_is_there_at_a_time_also_after_a_change_of_theme() {
    let mut sample = Sample::new("one-screen");
    let shown_count = |menu: &MenuInterface| menu.host.desktop.shown_screens().count();
    assert_eq!(shown_count(&sample.menu), 1);
    sample.menu.show_characters(account_of(&["Hero"]));
    assert_eq!(shown_count(&sample.menu), 1);
    sample.menu.loading_began("Hero".into());
    sample.menu.theme_was_read();
    assert_eq!(shown_count(&sample.menu), 1);
    assert!(sample.menu.summary().starts_with("Hero"));
    assert_eq!(sample.menu.previewed_character(), None);
    assert_eq!(sample.menu.key_pressed(KeyCode::Escape), Some(MenuRequest::LeaveAccount));
    sample.menu.login_ended(None);
    assert_eq!((shown_count(&sample.menu), sample.menu.key_pressed(KeyCode::Escape)), (1, None));
    assert!(sample.menu.host.desktop.holds_keyboard(), "the login screen can be typed in again");
}
