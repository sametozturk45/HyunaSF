//! HyunaSF developer tools: one program (`hyunasf-tools`) with a sub command per tool.
//!
//! Layout:
//! * [`commands`] holds the [`commands::ToolCommand`] trait, the registry and one module per tool. A command only parses
//!   its arguments, loads the files it needs and hands them to pure logic.
//! * [`formats`] holds readers for the legacy data file formats. They work on bytes / text already in memory, so they
//!   are tested without touching the disk.
//! * [`quest`] holds the quest tree model and the analyses built on it (used by `quest-inspect`).
//! * [`proto`] holds the item / mob proto tools' logic (used by `proto`).
//! * [`client_pack`] (re-exported from `hyunasf-assets`) reads the game client's asset packs (used by `pack` and by the ToolKit's icons / models).
//! * [`client_assets`] answers "which icon / model does this item or mob use" and decodes images (with a disk cache).
//! * [`game_data`] is the relation index (drops, spawns, chests, crafting, upgrades, bonuses, shops, quest items).
//! * [`localization`] gives item / mob names and item descriptions in every client language.
//! * [`context`] knows where the data lives; [`output`] prints a result as text or JSON; [`issues`] is the shared
//!   finding / report type of the checking commands.
//!
//! The code is a library so the integration tests (`tests/`) can drive the same logic the binary uses.

pub mod client_assets;
pub mod commands;
pub mod context;
pub mod formats;
pub mod game_data;
pub mod issues;
pub mod localization;
pub mod output;
pub mod proto;
pub mod quest;

// The pack reader moved to the shared `hyunasf-assets` crate; the old path stays valid.
pub use hyunasf_assets::client_pack;
