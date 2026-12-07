//! Everything that draws.
//!
//! * [`app`]: the application state and frame loop; [`navigation`]: the sidebar; [`pages`]: one module per page.
//! * [`theme`], [`widgets`], [`icons`]: the visual system (colours, spacing, typeface; cards, badges, chips; line icons).
//! * [`asset_service`]: icons and the asset index from the client packs, loaded on worker threads;
//!   [`loadable`]: values produced on background threads.
//! * [`model_viewer`]: the 3D model window (OpenGL through egui's glow painter).
//! * The advanced page's pieces: [`command_list`], [`form`], [`results`], [`table`], [`json_tree`].
//! * [`settings_window`].
//!
//! The logic these draw lives in the pure modules of the crate (`catalog`, `gallery_layout`, `command_model`, ...).

mod app;
mod asset_service;
mod command_list;
mod filter_panel;
mod form;
mod icons;
mod json_tree;
mod loadable;
mod model_viewer;
mod navigation;
mod pages;
mod relations;
mod results;
mod search_palette;
mod settings_window;
mod table;
mod theme;
mod translations;
mod widgets;

pub use app::ToolkitApp;
