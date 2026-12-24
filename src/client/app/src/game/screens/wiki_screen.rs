//! The wiki window, which the inventory's wiki button opens and closes.
//!
//! The old client's wiki (`uiwikipedia.py`, `WikipediaBoard`) is an encyclopedia of items, monsters, maps and guides. This
//! window has one page so far, which that wiki does not have: the shortcut keys ([`crate::game::shortcuts`]; the user's
//! wish, 2026-12-23). The page's heading is the theme's; the logic gives the rows.

use anyhow::Result;
use hyunasf_ui::{ListRow, ScreenHandle, ScreenRole, ScrollBarParts};

use super::ThemedScreen;
use crate::game::shortcuts::{SHORTCUTS, capitalized};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "wiki";
/// The list of the shortcut keys, and the first class of its row template.
const SHORTCUT_LIST_ID: &str = "shortcut-list";
const SHORTCUT_TEMPLATE: &str = "shortcut";
/// The classes of the parts of a row that show its texts.
const KEYS_CLASS: &str = "keys";
const ACTION_CLASS: &str = "action-text";
/// The scroll bar of the list; a theme may leave it out.
const SCROLL_BAR: ScrollBarParts<'static> = ScrollBarParts { bar: "shortcut-scroll-bar", handle: "shortcut-scroll-bar-handle", up_button: Some("shortcut-scroll-bar-up"), down_button: Some("shortcut-scroll-bar-down") };

pub struct WikiScreen {
    handle: ScreenHandle,
}

impl WikiScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![SHORTCUT_LIST_ID] }
    }

    /// Reads the screen from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// Shows the window when it is hidden, hides it when it is shown.
    pub fn toggle(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, !self.is_shown(host));
    }
}

impl ThemedScreen for WikiScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.bind_scroll_bar(SHORTCUT_LIST_ID, SCROLL_BAR);
        view.set_list_rows(SHORTCUT_LIST_ID, SHORTCUTS.iter().map(|shortcut| ListRow::new(SHORTCUT_TEMPLATE).with_text(KEYS_CLASS, capitalized(shortcut.keys)).with_text(ACTION_CLASS, capitalized(shortcut.action))).collect());
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/wiki_screen.rs"]
mod tests;
