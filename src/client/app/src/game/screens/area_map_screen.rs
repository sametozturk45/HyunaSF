//! The area map window: the large picture of the whole map the played character is on, with the marks of the
//! map's people and gates, and the name of whatever the pointer rests on.
//!
//! This is the old client's `uiminimap.py` (`AtlasWindow`) over `uiscript/atlaswindow.py`. As with the mini map,
//! the picture is not a part this screen fills: the theme marks the part it belongs in with the style
//! `content: area-map` ([`MAP_CONTENT_NAME`]) and the game draws it there every frame
//! (`GameScene::area_map_pieces`, arithmetic in [`crate::game::area_map`]). The pictures of the maps differ in
//! size, so the screen tells the part how large the picture is ([`hyunasf_ui::ScreenView::set_content_size`])
//! and the theme lets the window grow around it, as the old client resizes its board to the picture.
//!
//! A map without a picture has no area map: the window does not open there.
//!
//! Not here yet: the name's color by the sort of the mark, a game master's click that takes the character to
//! the pointed place, the guild mark beside the name of a guild's land.

use anyhow::Result;
use hyunasf_ui::{ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "area-map";
/// The name a theme's part asks for the picture with (`content: area-map`).
pub const MAP_CONTENT_NAME: &str = "area-map";

/// The part the picture is drawn in (its style asks for [`MAP_CONTENT_NAME`]). Its style sets no width and no
/// height: the picture gives them.
const PICTURE_ID: &str = "area-map-picture";
/// The tooltip of the picture's part: the name and the place of what the pointer rests on. A theme may leave it
/// out.
const POINTED_PLACE_ID: &str = "pointed-place";

pub struct AreaMapScreen {
    handle: ScreenHandle,
    /// Width and height of the map's picture in its own pixels; `None` on a map that has none.
    picture_size: Option<[f32; 2]>,
    /// What the pointer rests on, in words; empty when on nothing.
    pointed_place_text: String,
}

impl AreaMapScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![PICTURE_ID] }
    }

    /// Reads the screen from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, picture_size: None, pointed_place_text: String::new() };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// Whether the map being played on has an area map to show.
    pub fn has_picture(&self) -> bool {
        self.picture_size.is_some()
    }

    /// Shows the window when it is hidden, hides it when it is shown. On a map without a picture it stays
    /// hidden (`ToggleAtlasWindow`: `if not miniMap.IsAtlas(): return`).
    pub fn toggle(&self, host: &mut InterfaceHost) {
        let is_shown = self.is_shown(host);
        host.desktop.set_shown(self.handle, !is_shown && self.has_picture());
    }

    /// Says how large the picture of the map being played on is; `None` for a map without one, which also puts
    /// the window away.
    pub fn set_picture_size(&mut self, host: &mut InterfaceHost, picture_size: Option<[f32; 2]>) {
        if self.picture_size != picture_size {
            self.picture_size = picture_size;
            if picture_size.is_none() {
                host.desktop.set_shown(self.handle, false);
            }
            self.refresh(host);
        }
    }

    /// Where the pointer lies on the picture, from its top left corner in the picture's pixels; `None` while the
    /// window is hidden, behind another screen there, or the pointer is elsewhere.
    pub fn pointer_on_picture(&self, host: &InterfaceHost) -> Option<[f32; 2]> {
        host.desktop.pointer_inside(self.handle, PICTURE_ID)
    }

    /// Shows what the pointer rests on beside it; an empty text shows nothing.
    pub fn set_pointed_place_text(&mut self, host: &mut InterfaceHost, text: String) {
        if self.pointed_place_text != text {
            self.pointed_place_text = text;
            self.refresh(host);
        }
    }

    /// What is shown at the pointer right now.
    pub fn pointed_place_text(&self) -> &str {
        &self.pointed_place_text
    }
}

impl ThemedScreen for AreaMapScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_content_size(PICTURE_ID, self.picture_size);
        view.set_text(POINTED_PLACE_ID, self.pointed_place_text.clone());
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/area_map_screen.rs"]
mod tests;
