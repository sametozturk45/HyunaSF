//! Unit tests of `src/client/app/src/client_settings.rs`; compiled into that module as its `tests` child.

use super::*;

/// A settings file in a folder of its own for one test, removed again when the test is over.
struct TemporarySettings {
    file: SettingsFile,
    directory: PathBuf,
}

impl TemporarySettings {
    /// `test_name` keeps tests running at the same time apart. The file sits in a folder that is not there yet.
    fn new(test_name: &str) -> Self {
        let directory = std::env::temp_dir().join(format!("hyunasf-settings-{}-{test_name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        Self { file: SettingsFile::new(directory.join("nested/client.conf")), directory }
    }
}

impl Drop for TemporarySettings {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn settings_are_read_from_key_value_lines() {
    let settings = ClientSettings::parse("# a comment\n\ntheme = modern\n  interface-scale=1.5  \n");
    assert_eq!(settings, ClientSettings { theme_name: Some("modern".into()), interface_scale: Some(1.5), ..ClientSettings::default() });
    assert_eq!(ClientSettings::parse(""), ClientSettings::default());
}

#[test]
fn what_cannot_be_read_is_skipped() {
    let settings = ClientSettings::parse("volume = 3\nno separator here\ntheme =\ninterface-scale = big\ninterface-scale = -1\ninterface-scale = 0\n");
    assert_eq!(settings, ClientSettings::default());
    let later_wins = ClientSettings::parse("theme = classic\ntheme = modern\ninterface-scale = 2\ninterface-scale = wide\n");
    assert_eq!(later_wins, ClientSettings { theme_name: Some("modern".into()), interface_scale: Some(2.0), ..ClientSettings::default() }, "the last readable value counts");
}

#[test]
fn a_frame_rate_limit_is_a_whole_number_above_zero() {
    let limit_of = |value: &str| ClientSettings::parse(&format!("frame-rate-limit = {value}")).frame_rate_limit;
    assert_eq!(limit_of("240"), NonZeroU32::new(240));
    assert!(["0", "-60", "fast", ""].into_iter().all(|value| limit_of(value).is_none()));
}

#[test]
fn written_settings_read_back_the_same() {
    let choices = [ClientSettings::default(), ClientSettings { theme_name: Some("modern".into()), interface_scale: None, ..ClientSettings::default() }, ClientSettings { theme_name: None, interface_scale: Some(0.75), ..ClientSettings::default() }, ClientSettings { theme_name: Some("classic".into()), interface_scale: Some(2.0), ..ClientSettings::default() }, ClientSettings { frame_rate_limit: NonZeroU32::new(240), ..ClientSettings::default() }, ClientSettings { channel_number: Some(2), ..ClientSettings::default() }];
    for settings in choices {
        assert_eq!(ClientSettings::parse(&settings.to_text()), settings);
    }
}

#[test]
fn the_file_is_the_named_one_or_the_one_below_the_configuration_folder() {
    let path_of = |configured: Option<&str>, configuration: Option<&str>, home: Option<&str>| SettingsFile::locate(configured.map(PathBuf::from), configuration.map(PathBuf::from), home.map(PathBuf::from)).map(|file| file.path().to_owned());
    assert_eq!(path_of(Some("/x/own.conf"), Some("/xdg"), Some("/home/a")), Some(PathBuf::from("/x/own.conf")));
    assert_eq!(path_of(None, Some("/xdg"), Some("/home/a")), Some(PathBuf::from("/xdg/hyunasf/client.conf")));
    assert_eq!(path_of(None, None, Some("/home/a")), Some(PathBuf::from("/home/a/.config/hyunasf/client.conf")));
    assert_eq!(path_of(None, None, None), None);
}

#[test]
fn a_missing_file_holds_nothing_and_saving_makes_it() {
    let temporary = TemporarySettings::new("save");
    assert_eq!(temporary.file.load().unwrap(), ClientSettings::default());
    let settings = ClientSettings { theme_name: Some("modern".into()), interface_scale: Some(1.25), ..ClientSettings::default() };
    temporary.file.save(&settings).unwrap();
    assert_eq!(temporary.file.load().unwrap(), settings);
    temporary.file.save(&ClientSettings::default()).unwrap();
    assert_eq!(temporary.file.load().unwrap(), ClientSettings::default(), "a choice taken back is not kept");
    let leftovers: Vec<_> = std::fs::read_dir(temporary.file.path().parent().unwrap()).unwrap().flatten().map(|entry| entry.file_name()).collect();
    assert_eq!(leftovers, ["client.conf"], "nothing is left next to the file");
}

#[test]
fn what_the_mouse_buttons_do_is_remembered_once_it_was_changed() {
    assert!(!ClientSettings::default().to_text().contains("mouse-button"), "never chosen, never written");
    let chosen = ClientSettings { mouse_actions: MouseActions { left: MouseAction::AutomaticAttack, right: MouseAction::MoveAndAttack }, ..ClientSettings::default() };
    assert_eq!(ClientSettings::parse(&chosen.to_text()), chosen);
    let unreadable = ClientSettings::parse("left-mouse-button = dance\nright-mouse-button = automatic-attack\n");
    assert_eq!(unreadable.mouse_actions, MouseActions::default(), "an unknown action, and one the right button does not offer");
}
