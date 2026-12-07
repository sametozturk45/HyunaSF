//! The Lua quest system (original `quest*.cpp`): the engine that loads the compiled quest tree, the registry of
//! quests and states, the scripts of every NPC, and the functions the scripts call.
//!
//! Plan and status: `docs/game/quests-plan.md`.

pub mod api;
pub mod context;
pub mod engine;
pub mod events;
mod native_names;
pub mod registry;
pub mod script_index;
pub mod world_settings;
pub mod player_quests;
pub mod player_link;
pub mod runtime;
pub mod host;
pub mod quest_info;
pub mod timers;
pub mod targets;
