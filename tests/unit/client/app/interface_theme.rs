//! Unit tests of `src/client/app/src/interface_theme.rs`; compiled into that module as its `tests` child.

use super::*;

/// A themes folder of its own for one test, removed again when the test is over.
pub(crate) struct TemporaryThemes {
    pub library: ThemeLibrary,
    directory: PathBuf,
}

impl TemporaryThemes {
    /// `test_name` keeps tests running at the same time apart.
    pub(crate) fn new(test_name: &str) -> Self {
        let directory = std::env::temp_dir().join(format!("hyunasf-themes-{}-{test_name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        Self { library: ThemeLibrary::new(directory.clone()), directory }
    }

    /// Writes `<theme>/<file_name>`, making the theme's folder when it is not there yet.
    pub(crate) fn write(&self, theme_name: &str, file_name: &str, contents: &str) {
        let theme_directory = self.library.theme_directory(theme_name);
        std::fs::create_dir_all(&theme_directory).unwrap();
        std::fs::write(theme_directory.join(file_name), contents).unwrap();
    }
}

impl Drop for TemporaryThemes {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn themes_are_the_folders_of_the_library_and_follow_each_other_in_a_ring() {
    let themes = TemporaryThemes::new("ring");
    assert_eq!(themes.library.theme_after("classic"), None, "no themes at all");
    themes.write("classic", "money.ui", "panel#money");
    assert_eq!(themes.library.theme_after("classic"), None, "nowhere else to go");
    themes.write("modern", "money.ui", "panel#money");
    std::fs::write(themes.library.theme_directory("notes.txt"), "not a theme").unwrap();
    assert_eq!(themes.library.theme_names(), ["classic", "modern"]);
    assert_eq!(themes.library.theme_after("classic").as_deref(), Some("modern"));
    assert_eq!(themes.library.theme_after("modern").as_deref(), Some("classic"));
    assert_eq!(themes.library.theme_after("gone").as_deref(), Some("classic"), "from an unknown theme to the first one");
}

#[test]
fn a_screen_without_a_part_its_logic_needs_is_refused_by_name() {
    let themes = TemporaryThemes::new("contract");
    themes.write("modern", "common.css", "$width: 100;");
    themes.write("modern", "money.ui", "panel#board { text#money }");
    themes.write("modern", "money.css", "#board { width: $width; }");
    let theme_directory = themes.library.theme_directory("modern");
    assert!(load_checked_screen_view(&theme_directory, "money", &["money"]).is_ok());
    let error = load_checked_screen_view(&theme_directory, "money", &["money", "cheque"]).err().unwrap().to_string();
    assert!(error.contains("'modern'") && error.contains("'money'") && error.ends_with(": cheque"), "{error}");
    let error = format!("{:#}", load_checked_screen_view(&theme_directory, "inventory", &[]).err().unwrap());
    assert!(error.contains("inventory.ui"), "{error}");
}

#[test]
fn the_stamp_changes_when_a_theme_file_is_written_added_or_removed() {
    let themes = TemporaryThemes::new("stamp");
    themes.write("classic", "money.ui", "panel#money");
    let theme_directory = themes.library.theme_directory("classic");
    let stamp = ThemeFilesStamp::of(&theme_directory);
    themes.write("classic", "notes.txt", "not a theme file");
    assert_eq!(ThemeFilesStamp::of(&theme_directory), stamp);
    // A different length shows even when the clock is too coarse to tell the two writes apart.
    themes.write("classic", "money.ui", "panel#money { text#amount }");
    let edited_stamp = ThemeFilesStamp::of(&theme_directory);
    assert_ne!(edited_stamp, stamp);
    themes.write("classic", "money.css", "");
    let added_stamp = ThemeFilesStamp::of(&theme_directory);
    assert_ne!(added_stamp, edited_stamp);
    std::fs::remove_file(theme_directory.join("money.css")).unwrap();
    assert_eq!(ThemeFilesStamp::of(&theme_directory), edited_stamp);
    assert_eq!(ThemeFilesStamp::of(&themes.library.theme_directory("gone")), ThemeFilesStamp::default());
}
