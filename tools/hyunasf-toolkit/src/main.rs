//! HyunaSF ToolKit: a desktop interface for the `hyunasf-tools` commands.
//!
//! The friendly pages (overview, items, mobs, quests, checks) read the server data through the `hyunasf_tools`
//! library ([`catalog`]) and the client packs for icons and models. The advanced page still names no command: its
//! navigation and forms are built from the clap definitions in the command registry ([`command_model`]), the commands
//! run in this process on a background thread ([`runner`]) and their JSON output is shown by shape ([`result_model`]),
//! so a command added to the registry appears there after a rebuild, with no change in this crate.
//!
//! Layout: the modules next to this file are pure logic with unit tests; everything that draws lives in [`ui`].

mod catalog;
mod command_model;
mod drill_down;
mod gallery_layout;
mod icon;
mod invocation;
mod navigation_history;
mod orbit_camera;
mod result_model;
mod runner;
mod settings;
mod table_view;
mod text_lines;
mod ui;

use eframe::egui;

/// The Wayland application id / X11 class; a desktop entry with `StartupWMClass=hyunasf-toolkit` matches it.
const APPLICATION_ID: &str = "hyunasf-toolkit";
const WINDOW_TITLE: &str = "HyunaSF ToolKit";

/// Overrides the application id (smoke tests give their throwaway instance its own id so window rules can keep it
/// off the user's workspace).
const APPLICATION_ID_VARIABLE: &str = "HYUNASF_TOOLKIT_APP_ID";

fn main() -> eframe::Result {
    let application_id = std::env::var(APPLICATION_ID_VARIABLE).ok().filter(|id| !id.is_empty()).unwrap_or_else(|| APPLICATION_ID.to_string());
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
        .with_app_id(application_id)
        .with_inner_size([1480.0, 920.0])
        .with_min_inner_size([900.0, 560.0]);
    if let Some(icon) = icon::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    // The 3D model viewer needs a depth buffer.
    let options = eframe::NativeOptions { viewport, depth_buffer: 24, ..Default::default() };
    eframe::run_native(APPLICATION_ID, options, Box::new(|creation| Ok(Box::new(ui::ToolkitApp::new(&creation.egui_ctx, settings::default_settings_file())))))
}
