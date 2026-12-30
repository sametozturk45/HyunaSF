//! Unit tests of `src/client/app/src/game/game_options.rs`; compiled into that module as its `tests` child.

use super::*;

fn parse(arguments: &[&str]) -> Result<GameOptions> {
    GameOptions::parse(arguments.iter().map(|argument| argument.to_string()))
}

#[test]
fn nothing_given_means_the_login_screen_on_the_local_server() {
    let options = parse(&[]).unwrap();
    assert_eq!(options.address, AddressOverrides::default());
    assert_eq!(options.size, DEFAULT_WINDOW_SIZE);
    assert!(options.credentials.is_none() && options.slot.is_none() && options.screenshot.is_none());
    assert_eq!((options.theme_name.as_deref(), options.watch_theme, options.settings_path.as_deref()), (None, false, None));
    let themed = parse(&["--theme", "modern", "--watch-theme", "--settings", "/tmp/own.conf"]).unwrap();
    assert_eq!((themed.theme_name.as_deref(), themed.watch_theme), (Some("modern"), true));
    assert_eq!(themed.settings_file(), Some(SettingsFile::new("/tmp/own.conf".into())));
}

#[test]
fn the_starting_theme_is_the_asked_one_then_the_remembered_one_then_the_default() {
    let available_theme_names = ["classic".to_owned(), "modern".to_owned()];
    let remembered = |theme_name: &str| ClientSettings { theme_name: Some(theme_name.into()), interface_scale: None, ..ClientSettings::default() };
    let (plain, asked) = (parse(&[]).unwrap(), parse(&["--theme", "own"]).unwrap());
    assert_eq!(plain.starting_theme_name(&ClientSettings::default(), &available_theme_names), DEFAULT_THEME_NAME);
    assert_eq!(plain.starting_theme_name(&remembered("modern"), &available_theme_names), "modern");
    assert_eq!(plain.starting_theme_name(&remembered("removed"), &available_theme_names), DEFAULT_THEME_NAME, "a remembered theme that is gone is not used");
    assert_eq!(asked.starting_theme_name(&remembered("modern"), &available_theme_names), "own", "the command line wins, even with a theme that is not there");
}

#[test]
fn a_screenshot_run_remembers_nothing_unless_told_where() {
    let run = ["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png"];
    assert_eq!(parse(&run).unwrap().settings_file(), None);
    let told: Vec<&str> = run.iter().copied().chain(["--settings", "/tmp/own.conf"]).collect();
    assert_eq!(parse(&told).unwrap().settings_file(), Some(SettingsFile::new("/tmp/own.conf".into())));
}

#[test]
fn a_whole_scripted_run_is_read() {
    let options = parse(&["--login", "a", "--password", "b", "--slot", "1", "--host", "example", "--screenshot", "/tmp/x.png", "--seconds", "5", "--walk", "300,-150", "--size", "640x480", "--use-skill", "61"]).unwrap();
    assert_eq!(options.credentials, Some(Credentials { login: "a".into(), password: "b".into() }));
    assert_eq!((options.slot, options.size, options.address.host.as_deref()), (Some(1), (640, 480), Some("example")));
    assert_eq!(options.screenshot, Some(ScreenshotRun { path: "/tmp/x.png".into(), seconds: 5.0, walk_offset: Some([300.0, -150.0]), chat_line: None, zoom_notches: 0.0, attack: false, pickup: false, open_inventory: false, open_character: false, switch_theme: false, use_item_cell: None, use_skill_vnum: Some(61), drop_item_cell: None, drop_answer: None, pointer: None, input_steps: Vec::new() }));
    let with_input = parse(&["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png", "--input", "type:7;key:enter"]).unwrap().screenshot.unwrap();
    assert_eq!(with_input.input_steps.len(), 2);
    assert!(parse(&["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png", "--input", "dance:1"]).is_err());
    let with_inventory = parse(&["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png", "--inventory", "--interface-scale", "1.5"]).unwrap();
    assert_eq!((with_inventory.interface_scale, with_inventory.screenshot.unwrap().open_inventory), (Some(1.5), true));
    assert!(parse(&["--interface-scale", "0"]).is_err());
    assert_eq!(parse(&["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png", "--use-item", "1084"]).unwrap().screenshot.unwrap().use_item_cell, Some(1084));
    let with_drop = parse(&["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png", "--drop-item", "2", "--drop-answer", "destroy"]).unwrap().screenshot.unwrap();
    assert_eq!((with_drop.drop_item_cell, with_drop.drop_answer), (Some(2), Some(DialogAnswer::Destroy)));
    assert!(parse(&["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png", "--drop-item", "2", "--drop-answer", "maybe"]).is_err());
    assert!(parse(&["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png", "--next-theme"]).unwrap().screenshot.unwrap().switch_theme);
    assert!(parse(&["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png", "--attack"]).unwrap().screenshot.unwrap().attack);
    assert!(parse(&["--login", "a", "--password", "b", "--slot", "0", "--screenshot", "/tmp/x.png", "--pickup"]).unwrap().screenshot.unwrap().pickup);
}

#[test]
fn half_given_credentials_and_unattended_screenshots_are_refused() {
    assert!(parse(&["--login", "a"]).is_err());
    assert!(parse(&["--screenshot", "/tmp/x.png"]).is_ok(), "a picture of the login screen");
    assert!(parse(&["--screenshot", "/tmp/x.png", "--slot", "0"]).is_err());
    assert!(parse(&["--screenshot", "/tmp/x.png", "--login", "a", "--password", "b"]).is_err());
    assert!(parse(&["--walk", "1"]).is_err());
    assert!(parse(&["--frobnicate"]).is_err());
}

#[test]
fn accounts_and_an_own_server_list_lie_beside_the_settings() {
    let directory = std::env::temp_dir().join(format!("hyunasf-options-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let settings_path = directory.join("client.conf");
    let options = parse(&["--settings", settings_path.to_str().unwrap()]).unwrap();
    assert_eq!(options.accounts_file(), Some(AccountsFile::new(directory.join("accounts.conf"))));
    assert_eq!(options.server_list().unwrap(), ServerList::built_in());
    std::fs::write(directory.join("servers.conf"), "name = Own\nhost = own.example\nauth-port = 1\nchannel = 1 2 One\n").unwrap();
    assert_eq!(options.server_list().unwrap().host, "own.example");
    std::fs::write(directory.join("servers.conf"), "name = Own\n").unwrap();
    assert!(options.server_list().is_err(), "a mistake is told");
    std::fs::remove_dir_all(&directory).unwrap();
    // A scripted run without settings keeps no accounts and does not depend on the player's list.
    let scripted = parse(&["--screenshot", "/tmp/x.png"]).unwrap();
    assert_eq!((scripted.accounts_file(), scripted.server_list().unwrap()), (None, ServerList::built_in()));
}
