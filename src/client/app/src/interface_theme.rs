//! Themes on disk: where they are, which ones there are, reading a screen of one, checking it against what the
//! screen's logic needs, and noticing that a theme's files were edited.
//!
//! A theme is a folder of the themes folder; a screen is two files in it, `<screen>.ui` (structure) and
//! `<screen>.css` (style), on top of the theme's optional `common.css`. The formats are `hyunasf-ui`'s.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, anyhow, bail};
use hyunasf_ui::{ScreenView, Structure, StyleSheet};

/// Extensions of a screen's two theme files.
pub(crate) const STRUCTURE_EXTENSION: &str = "ui";
const STYLE_EXTENSION: &str = "css";

/// Environment variable that names the folder holding the themes (one folder per theme).
pub const THEMES_DIRECTORY_VARIABLE: &str = "HYUNASF_THEMES_DIR";
/// The themes folder relative to the repository root.
pub const REPOSITORY_THEMES_DIRECTORY: &str = "src/client/app/themes";

/// Name of the style file every screen of a theme builds on (`<theme>/common.css`); a theme may leave it out.
pub const SHARED_STYLE_NAME: &str = "common";

/// The folder holding the themes: `HYUNASF_THEMES_DIR` when set, otherwise the repository's folder found by
/// walking up from the working directory and from the program's own location.
pub fn themes_directory() -> Result<PathBuf> {
    if let Some(configured) = std::env::var_os(THEMES_DIRECTORY_VARIABLE).filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(configured));
    }
    let starting_points = [std::env::current_dir().ok(), std::env::current_exe().ok()];
    let found = starting_points.iter().flatten().find_map(|start| start.ancestors().map(|ancestor| ancestor.join(REPOSITORY_THEMES_DIRECTORY)).find(|candidate| candidate.is_dir()));
    match found {
        Some(found) => Ok(found),
        None => bail!("tema klasörü bulunamadı; {THEMES_DIRECTORY_VARIABLE} ortam değişkeniyle belirtin (varsayılan: <depo>/{REPOSITORY_THEMES_DIRECTORY})"),
    }
}

/// Reads `<theme_directory>/<screen_name>.ui` and `.css` into a screen that shows what its files say. The theme's
/// shared style file, when there is one, comes first: the screen's own rules win over equally specific shared ones
/// and may use the shared variables.
pub fn load_screen_view(theme_directory: &Path, screen_name: &str) -> Result<ScreenView> {
    let path_of = |name: &str, extension: &str| theme_directory.join(format!("{name}.{extension}"));
    let read = |path: &Path| std::fs::read_to_string(path).with_context(|| format!("tema dosyası okunamadı: {}", path.display()));
    let (structure_path, style_path, shared_style_path) = (path_of(screen_name, STRUCTURE_EXTENSION), path_of(screen_name, STYLE_EXTENSION), path_of(SHARED_STYLE_NAME, STYLE_EXTENSION));
    let structure = Structure::parse(&read(&structure_path)?).map_err(|error| anyhow!("{}: {error}", structure_path.display()))?;
    let shared_style_sheet = if shared_style_path.is_file() { StyleSheet::parse(&read(&shared_style_path)?).map_err(|error| anyhow!("{}: {error}", shared_style_path.display()))? } else { StyleSheet::default() };
    let style_sheet = StyleSheet::parse_on(&read(&style_path)?, &shared_style_sheet).map_err(|error| anyhow!("{}: {error}", style_path.display()))?;
    Ok(ScreenView::new(structure, style_sheet))
}

/// What a screen's logic and the themes agree on: the screen's name (its theme files are named after it) and the
/// ids of the parts the logic cannot do without. A theme may have any other parts it likes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenContract {
    pub screen_name: &'static str,
    pub required_ids: Vec<&'static str>,
}

/// [`load_screen_view`], refusing a screen that lacks one of `required_ids`: logic writing to a part that is not
/// there would fail silently, so a theme that breaks the contract is not used at all.
pub fn load_checked_screen_view(theme_directory: &Path, screen_name: &str, required_ids: &[&str]) -> Result<ScreenView> {
    let view = load_screen_view(theme_directory, screen_name)?;
    let missing_ids = view.structure().missing_ids(required_ids);
    if !missing_ids.is_empty() {
        bail!("'{}' temasında '{screen_name}' ekranının şu parçaları yok: {}", theme_directory.file_name().unwrap_or(theme_directory.as_os_str()).to_string_lossy(), missing_ids.join(", "));
    }
    Ok(view)
}

/// The themes folder: one folder per theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeLibrary {
    themes_directory: PathBuf,
}

impl ThemeLibrary {
    pub fn new(themes_directory: PathBuf) -> Self {
        Self { themes_directory }
    }

    /// The library in the folder [`themes_directory`] finds.
    pub fn discover() -> Result<Self> {
        themes_directory().map(Self::new)
    }

    /// The folder of the theme `theme_name`, whether there is such a theme or not.
    pub fn theme_directory(&self, theme_name: &str) -> PathBuf {
        self.themes_directory.join(theme_name)
    }

    /// The themes there are, by name. A folder that cannot be read has none.
    pub fn theme_names(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.themes_directory) else { return Vec::new() };
        let mut theme_names: Vec<String> = entries.flatten().filter(|entry| entry.path().is_dir()).filter_map(|entry| entry.file_name().into_string().ok()).collect();
        theme_names.sort();
        theme_names
    }

    /// The theme that follows `theme_name` in [`Self::theme_names`], the first one after the last; `None` when
    /// there is no other theme to go to.
    pub fn theme_after(&self, theme_name: &str) -> Option<String> {
        let theme_names = self.theme_names();
        let next_index = theme_names.iter().position(|name| name == theme_name).map_or(0, |index| (index + 1) % theme_names.len());
        theme_names.into_iter().nth(next_index).filter(|name| name != theme_name)
    }
}

/// What a theme's files looked like at one moment: enough to tell that one of them was written, added or removed
/// since, without reading any.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThemeFilesStamp {
    /// (file, when it was last written, its length), sorted by file.
    files: Vec<(PathBuf, Option<SystemTime>, u64)>,
}

impl ThemeFilesStamp {
    /// Looks at the structure and style files of `theme_directory`. A folder that cannot be read has no files.
    pub fn of(theme_directory: &Path) -> Self {
        let Ok(entries) = std::fs::read_dir(theme_directory) else { return Self::default() };
        let is_theme_file = |path: &Path| path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| extension == STRUCTURE_EXTENSION || extension == STYLE_EXTENSION);
        let mut files: Vec<_> = entries
            .flatten()
            .filter(|entry| is_theme_file(&entry.path()))
            .filter_map(|entry| {
                let metadata = entry.metadata().ok()?;
                Some((entry.path(), metadata.modified().ok(), metadata.len()))
            })
            .collect();
        files.sort();
        Self { files }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/interface_theme.rs"]
pub(crate) mod tests;
