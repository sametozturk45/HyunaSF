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
//! * [`uiscript_dump`] runs the client's layout scripts in a small Python interpreter and writes them as JSON (used by `uiscript-dump`).
//! * [`classic_theme`] turns the uiscript dump into the Rust client's classic theme files (used by `classic-theme`).
//! * [`client_assets`] answers "which icon / model does this item or mob use" and decodes images (with a disk cache).
//! * [`data_check`] validates the locale data files with line numbers (used by `data-check`).
//! * [`game_data`] is the relation index (drops, spawns, chests, crafting, upgrades, bonuses, shops, quest items).
//! * [`generators`] regenerates derived source files from the C++ source / file tree (used by `generate`).
//! * [`management`] reads and changes the running game: characters, items, accounts, logs (used by `manage`).
//! * [`packets`] frames and decodes game packets (used by `packet-table` / `packet-dump`).
//! * [`localization`] gives item / mob names and item descriptions in every client language.
//! * [`context`] knows where the data lives; [`output`] prints a result as text or JSON; [`issues`] is the shared
//!   finding / report type of the checking commands.
//!
//! The code is a library so the integration tests (`tests/`) can drive the same logic the binary uses.

pub mod classic_theme;
pub mod client_assets;
pub mod commands;
pub mod context;
pub mod data_check;
pub mod formats;
pub mod game_data;
pub mod generators;
pub mod issues;
pub mod localization;
pub mod management;
pub mod output;
pub mod packets;
pub mod proto;
pub mod quest;
pub mod stack_environment;
pub mod uiscript_dump;

// The pack reader moved to the shared `hyunasf-assets` crate; the old path stays valid.
pub use hyunasf_assets::client_pack;
