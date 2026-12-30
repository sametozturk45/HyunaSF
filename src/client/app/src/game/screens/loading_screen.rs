//! The loading screen: a picture of the world and how far the way into it has got (`introloading.py` `LoadingWindow`,
//! layout `uiscript/loadingwindow.py`). It is there from the choice of a character until its surroundings are loaded, and
//! again whenever the character is sent to another place.
//!
//! What a theme has to give it: the part [`PROGRESS_ID`], of which the reached share is drawn (`fill-axis`). It may also
//! have the texts [`PERCENT_ID`], [`CHARACTER_NAME_ID`], [`MAP_NAME_ID`] and [`STATUS_ID`], and the [`BACKGROUND_ID`],
//! which gets one of the classes [`PICTURE_CLASSES`]: another picture every time.
//!
//! Different from the old client: its gauge moves by the number of the step it is at, whatever that takes; here it is the
//! part of the ground around the character that is loaded.

use anyhow::Result;
use hyunasf_ui::{ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "loading";
pub const PROGRESS_ID: &str = "progress";
pub const PERCENT_ID: &str = "percent";
pub const CHARACTER_NAME_ID: &str = "character-name";
pub const MAP_NAME_ID: &str = "map-name";
pub const STATUS_ID: &str = "status";
pub const BACKGROUND_ID: &str = "background";
/// The old client has four pictures and shows one of them by chance.
pub const PICTURE_CLASSES: [&str; 4] = ["picture-1", "picture-2", "picture-3", "picture-4"];

const WAITING_TEXT: &str = "Sunucudan yanıt bekleniyor…";
const LOADING_TEXT: &str = "Çevre yükleniyor…";

/// How far the way into the world has got.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LoadingProgress {
    /// The server has not yet said where the character is.
    #[default]
    Waiting,
    /// This share (0 to 1) of the surroundings is there.
    Loading(f32),
}

impl LoadingProgress {
    fn share(self) -> f32 {
        match self {
            Self::Waiting => 0.0,
            Self::Loading(share) => share.clamp(0.0, 1.0),
        }
    }
}

pub struct LoadingScreen {
    handle: ScreenHandle,
    character_name: String,
    /// Empty until the server said where the character is, and for a map without a name.
    map_name: String,
    progress: LoadingProgress,
    /// Which of [`PICTURE_CLASSES`] is shown.
    picture: usize,
}

impl LoadingScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![PROGRESS_ID] }
    }

    /// Reads the screen from the theme in use; it is not shown yet.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, character_name: String::new(), map_name: String::new(), progress: LoadingProgress::default(), picture: 0 };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn set_shown(&self, host: &mut InterfaceHost, is_shown: bool) {
        host.desktop.set_shown(self.handle, is_shown);
    }

    /// `character_name` sets out for a place that is not known yet. `picture_roll` (any number) picks the picture.
    pub fn begin(&mut self, host: &mut InterfaceHost, character_name: String, picture_roll: usize) {
        self.character_name = character_name;
        self.map_name.clear();
        self.progress = LoadingProgress::Waiting;
        self.picture = picture_roll % PICTURE_CLASSES.len();
        self.refresh(host);
    }

    pub fn set_map_name(&mut self, host: &mut InterfaceHost, map_name: String) {
        self.map_name = map_name;
        self.refresh(host);
    }

    pub fn set_progress(&mut self, host: &mut InterfaceHost, progress: LoadingProgress) {
        if self.progress != progress {
            self.progress = progress;
            self.show_progress(host);
        }
    }

    fn percent_text(&self) -> String {
        format!("%{:.0}", self.progress.share() * 100.0)
    }

    fn show_progress(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_filled_share(PROGRESS_ID, self.progress.share());
        view.set_text(PERCENT_ID, self.percent_text());
        view.set_text(STATUS_ID, if self.progress == LoadingProgress::Waiting { WAITING_TEXT } else { LOADING_TEXT });
    }

    /// What the screen shows, in one line for runs without a window.
    pub fn summary(&self) -> String {
        format!("{} · {} · {}", self.character_name, if self.map_name.is_empty() { "yer henüz bilinmiyor" } else { &self.map_name }, self.percent_text())
    }
}

impl ThemedScreen for LoadingScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_text(CHARACTER_NAME_ID, self.character_name.clone());
            view.set_text(MAP_NAME_ID, self.map_name.clone());
            for (picture, class) in PICTURE_CLASSES.into_iter().enumerate() {
                view.set_class(BACKGROUND_ID, class, picture == self.picture);
            }
        }
        self.show_progress(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/loading_screen.rs"]
mod tests;
