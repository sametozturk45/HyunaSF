//! Everything that draws.
//!
//! * [`app`]: the application state and frame loop; [`navigation`]: the bar at the top; [`pages`]: one module per page.
//! * [`theme`], [`ornaments`], [`widgets`], [`icons`]: the visual system, taken from the game's modern theme (colours, spacing,
//!   typeface; stone and bronze; cards, badges, buttons; line icons).
//! * [`asset_service`]: icons and the asset index from the client packs, loaded on worker threads;
//!   [`loadable`]: values produced on background threads.
//! * [`model_viewer`]: the 3D model window (OpenGL through egui's glow painter).
//! * The advanced page's pieces: [`command_list`], [`form`], [`results`], [`table`], [`json_tree`].
//! * The management pages' pieces: [`management`] (loading and changing), [`item_slots`],
//!   [`item_form`], [`gift_dialog`], [`character_windows`].
//! * [`settings_window`].
//!
//! The logic these draw lives in the pure modules of the crate (`catalog`, `gallery_layout`, `command_model`, ...).

mod app;
mod asset_service;
mod character_windows;
mod command_list;
mod filter_panel;
mod form;
mod gift_dialog;
mod icons;
mod item_form;
mod item_slots;
mod json_tree;
mod loadable;
mod management;
mod model_viewer;
mod navigation;
mod ornaments;
mod pages;
mod relations;
mod results;
mod search_palette;
mod settings_window;
mod table;
#[cfg(test)]
mod test_input;
mod theme;
mod translations;
mod widgets;

pub use app::ToolkitApp;
