//! The mini map in the corner of the screen: the map around the played character seen from above, the buttons
//! that enlarge and reduce it and the ones that put it away and bring it back.
//!
//! This is the old client's `uiminimap.py` (`MiniMap`) over `uiscript/minimap.py`. The map itself is not a part
//! this screen fills: the theme marks the part the map belongs in with the style `content: mini-map`
//! ([`MAP_CONTENT_NAME`]) and the game draws it there every frame (`GameScene::mini_map_pieces`, arithmetic in
//! [`crate::game::mini_map`]). The screen keeps what the user chose (the scale, open or put away) and says how
//! large the theme made the map's part.
//!
//! The button of the area map only asks ([`MiniMapRequest`]): that window is a screen of its own
//! ([`super::area_map_screen`]).
//!
//! Not here yet: the names of the marks under the pointer, the server's name, the count of spectators.

use anyhow::Result;
use hyunasf_ui::{InterfaceEvent, InterfaceSurface, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::game::mini_map::{STARTING_SCALE, scale_after_enlarging, scale_after_reducing};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "mini-map";
/// The name a theme's part asks for the map with (`content: mini-map`).
pub const MAP_CONTENT_NAME: &str = "mini-map";

/// Everything that is shown while the map is open, and what is shown instead while it is put away.
const OPEN_WINDOW_ID: &str = "open-window";
const CLOSED_WINDOW_ID: &str = "close-window";
/// The part the map is drawn in (its style asks for [`MAP_CONTENT_NAME`]); its size is the size of the map
/// window. The old client draws the map under the frame's picture, so in the classic theme this is a part of its
/// own under the others, not the script's `mini-map-window` (which stays where the pointer finds the map).
const MAP_PICTURE_ID: &str = "map-picture";
const ENLARGE_BUTTON_ID: &str = "scale-up-button";
const REDUCE_BUTTON_ID: &str = "scale-down-button";
const HIDE_BUTTON_ID: &str = "mini-map-hide-button";
const SHOW_BUTTON_ID: &str = "mini-map-show-button";
/// Shows and hides the area map; a theme may leave it out (the key does the same).
const AREA_MAP_BUTTON_ID: &str = "atlas-show-button";
/// The line that says where the character stands, and the one that says how many frames are drawn in a second;
/// a theme may leave them out.
const POSITION_TEXT_ID: &str = "position-info";
const FRAME_RATE_TEXT_ID: &str = "fps-info";
/// Parts of things that are not here yet and would look wrong left as the theme draws them; a theme may leave
/// them out. They stay hidden.
const NEVER_SHOWN_IDS: [&str; 2] = ["observer-count", "battlepass"];

/// What the user asks for on the mini map that is not the mini map's own business.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiniMapRequest {
    /// Show the area map when it is hidden, hide it when it is shown.
    ToggleAreaMap,
}

pub struct MiniMapScreen {
    handle: ScreenHandle,
    /// How much the map is enlarged ([`crate::game::mini_map`]).
    scale: f32,
    /// `false` while the user has put the map away.
    is_open: bool,
    position_text: String,
    frame_rate_text: String,
}

impl MiniMapScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![OPEN_WINDOW_ID, CLOSED_WINDOW_ID, MAP_PICTURE_ID, ENLARGE_BUTTON_ID, REDUCE_BUTTON_ID, HIDE_BUTTON_ID, SHOW_BUTTON_ID] }
    }

    /// Reads the screen from the theme in use, the map open. It is a fixture: always there while the game is
    /// played, never in front of a window, and the Escape key does not close it.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        let screen = Self { handle, scale: STARTING_SCALE, is_open: true, position_text: String::new(), frame_rate_text: String::new() };
        screen.refresh(host);
        Ok(screen)
    }

    /// How much the map is enlarged.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Whether the map is open (not put away).
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Puts the map away or brings it back.
    pub fn set_open(&mut self, host: &mut InterfaceHost, is_open: bool) {
        if self.is_open != is_open {
            self.is_open = is_open;
            self.refresh(host);
        }
    }

    /// Width and height of the part the map is drawn in, in the part's own units (pixels at interface scale 1),
    /// as of the last layout on `surface`. `None` while the map is put away or the part has no area yet.
    pub fn map_window_size(&self, host: &InterfaceHost, surface: InterfaceSurface) -> Option<[f32; 2]> {
        let view = host.desktop.view(self.handle).filter(|_| self.is_open)?;
        let rectangle = view.rectangle(view.structure().find(MAP_PICTURE_ID)?);
        (rectangle.width > 0.0 && rectangle.height > 0.0 && surface.scale > 0.0).then(|| [rectangle.width / surface.scale, rectangle.height / surface.scale])
    }

    /// Shows where the character stands and how many frames are drawn in a second.
    pub fn set_texts(&mut self, host: &mut InterfaceHost, position_text: String, frame_rate_text: String) {
        if (&self.position_text, &self.frame_rate_text) != (&position_text, &frame_rate_text) {
            (self.position_text, self.frame_rate_text) = (position_text, frame_rate_text);
            self.refresh(host);
        }
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what has to happen for it
    /// outside the mini map, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<MiniMapRequest> {
        let InterfaceEvent::ButtonClicked { screen, button } = event else { return None };
        let id = host.desktop.view(self.handle).filter(|_| *screen == self.handle).and_then(|view| view.id_of(*button)).map(str::to_owned)?;
        match id.as_str() {
            AREA_MAP_BUTTON_ID => return Some(MiniMapRequest::ToggleAreaMap),
            ENLARGE_BUTTON_ID => self.scale = scale_after_enlarging(self.scale),
            REDUCE_BUTTON_ID => self.scale = scale_after_reducing(self.scale),
            HIDE_BUTTON_ID => self.set_open(host, false),
            SHOW_BUTTON_ID => self.set_open(host, true),
            _ => {}
        }
        None
    }
}

impl ThemedScreen for MiniMapScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_hidden(OPEN_WINDOW_ID, !self.is_open);
        view.set_hidden(CLOSED_WINDOW_ID, self.is_open);
        view.set_text(POSITION_TEXT_ID, self.position_text.clone());
        view.set_text(FRAME_RATE_TEXT_ID, self.frame_rate_text.clone());
        for id in NEVER_SHOWN_IDS {
            view.set_hidden(id, true);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/mini_map_screen.rs"]
mod tests;
