//! What the player chose and the client remembers between runs: the interface theme, the interface scale,
//! what the mouse buttons do, how many frames a second are drawn at most and which channel was played last.
//!
//! The settings live in a small text file of `key = value` lines (`#` starts a comment), by default
//! `$XDG_CONFIG_HOME/hyunasf/client.conf` (`~/.config/hyunasf/client.conf`). Reading is forgiving: a key this
//! version does not know and a value it cannot read are skipped, so that a hand edited or older file never keeps
//! the game from starting. A setting the player never chose is not written at all.

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::file_replacement::{FileReaders, replace_file};
use crate::game::mouse_controls::{MouseAction, MouseActions, WorldButton};

/// Environment variable that names the settings file.
pub const SETTINGS_FILE_VARIABLE: &str = "HYUNASF_SETTINGS_FILE";

/// The settings file below the user's configuration folder.
const SETTINGS_FILE_BELOW_CONFIGURATION_DIRECTORY: &str = "hyunasf/client.conf";
/// The user's configuration folder below the home folder, when `XDG_CONFIG_HOME` does not name another.
const CONFIGURATION_DIRECTORY_BELOW_HOME: &str = ".config";

const THEME_NAME_KEY: &str = "theme";
const INTERFACE_SCALE_KEY: &str = "interface-scale";
const LEFT_MOUSE_BUTTON_KEY: &str = "left-mouse-button";
const RIGHT_MOUSE_BUTTON_KEY: &str = "right-mouse-button";
const FRAME_RATE_LIMIT_KEY: &str = "frame-rate-limit";
const CHANNEL_KEY: &str = "channel";
const COMMENT_MARK: char = '#';
const KEY_VALUE_SEPARATOR: char = '=';

/// The remembered choices; `None` is "never chosen" (the client's default applies).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClientSettings {
    /// The interface theme: a folder of the themes folder.
    pub theme_name: Option<String>,
    /// How many physical pixels one theme pixel is; `None` follows the monitor's scale factor.
    pub interface_scale: Option<f32>,
    /// What the left and the right mouse button do in the world (the old client's `mouse.cfg`).
    pub mouse_actions: MouseActions,
    /// Frames drawn per second at most; `None` draws as many as the machine manages.
    pub frame_rate_limit: Option<NonZeroU32>,
    /// The number of the channel chosen on the login screen.
    pub channel_number: Option<u8>,
}

impl ClientSettings {
    /// Reads the lines of a settings file. Unknown keys, unreadable values and lines without a separator are
    /// skipped; of a key written twice the last one counts.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        let lines = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with(COMMENT_MARK));
        for (key, value) in lines.filter_map(|line| line.split_once(KEY_VALUE_SEPARATOR)).map(|(key, value)| (key.trim(), value.trim())) {
            match key {
                THEME_NAME_KEY if !value.is_empty() => settings.theme_name = Some(value.to_owned()),
                INTERFACE_SCALE_KEY => settings.interface_scale = value.parse::<f32>().ok().filter(|scale| scale.is_finite() && *scale > 0.0).or(settings.interface_scale),
                FRAME_RATE_LIMIT_KEY => settings.frame_rate_limit = value.parse().ok().or(settings.frame_rate_limit),
                CHANNEL_KEY => settings.channel_number = value.parse().ok().or(settings.channel_number),
                LEFT_MOUSE_BUTTON_KEY | RIGHT_MOUSE_BUTTON_KEY => {
                    if let Some(action) = MouseAction::from_name(value) {
                        settings.mouse_actions.choose(if key == LEFT_MOUSE_BUTTON_KEY { WorldButton::Left } else { WorldButton::Right }, action);
                    }
                }
                _ => {}
            }
        }
        settings
    }

    /// The settings as the lines [`Self::parse`] reads back.
    pub fn to_text(&self) -> String {
        let mut text = format!("{COMMENT_MARK} HyunaSF client settings; written by the client whenever one of them changes.\n");
        if let Some(theme_name) = &self.theme_name {
            text.push_str(&format!("{THEME_NAME_KEY} {KEY_VALUE_SEPARATOR} {theme_name}\n"));
        }
        if let Some(interface_scale) = self.interface_scale {
            text.push_str(&format!("{INTERFACE_SCALE_KEY} {KEY_VALUE_SEPARATOR} {interface_scale}\n"));
        }
        if let Some(frame_rate_limit) = self.frame_rate_limit {
            text.push_str(&format!("{FRAME_RATE_LIMIT_KEY} {KEY_VALUE_SEPARATOR} {frame_rate_limit}\n"));
        }
        if let Some(channel_number) = self.channel_number {
            text.push_str(&format!("{CHANNEL_KEY} {KEY_VALUE_SEPARATOR} {channel_number}\n"));
        }
        if self.mouse_actions != MouseActions::default() {
            for (key, action) in [(LEFT_MOUSE_BUTTON_KEY, self.mouse_actions.left), (RIGHT_MOUSE_BUTTON_KEY, self.mouse_actions.right)] {
                text.push_str(&format!("{key} {KEY_VALUE_SEPARATOR} {}\n", action.name()));
            }
        }
        text
    }
}

/// Where the settings are kept on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsFile {
    path: PathBuf,
}

impl SettingsFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// The user's settings file: `HYUNASF_SETTINGS_FILE` when set, otherwise the one below the configuration
    /// folder. `None` when neither that variable nor a configuration or home folder is known.
    pub fn discover() -> Option<Self> {
        let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        Self::locate(variable(SETTINGS_FILE_VARIABLE), variable("XDG_CONFIG_HOME"), variable("HOME"))
    }

    /// [`Self::discover`] with the folders given instead of read from the environment.
    pub fn locate(configured_path: Option<PathBuf>, configuration_directory: Option<PathBuf>, home_directory: Option<PathBuf>) -> Option<Self> {
        let default_path = || configuration_directory.or_else(|| home_directory.map(|home| home.join(CONFIGURATION_DIRECTORY_BELOW_HOME))).map(|directory| directory.join(SETTINGS_FILE_BELOW_CONFIGURATION_DIRECTORY));
        configured_path.or_else(default_path).map(Self::new)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The settings in the file; a file that is not there yet holds none.
    pub fn load(&self) -> Result<ClientSettings> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => Ok(ClientSettings::parse(&text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(ClientSettings::default()),
            Err(error) => Err(error).with_context(|| format!("ayar dosyası okunamadı: {}", self.path.display())),
        }
    }

    /// Writes `settings` in place of what the file held, making its folder when needed.
    pub fn save(&self, settings: &ClientSettings) -> Result<()> {
        replace_file(&self.path, &settings.to_text(), FileReaders::Everybody).with_context(|| format!("ayar dosyası yazılamadı: {}", self.path.display()))
    }

    /// The file `name` in the settings file's folder: what else the client keeps for the player.
    pub fn beside(&self, name: &str) -> PathBuf {
        self.path.with_file_name(name)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/client_settings.rs"]
mod tests;
