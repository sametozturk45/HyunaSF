//! The HyunaSF game service: the auth core and the channel cores of the original `game` binary.
//!
//! The crate is a library (everything a core does) with a thin binary on top (`main.rs`: configuration,
//! sockets, tasks). The integration tests under `tests/` drive the library through its public API.

pub mod accessory_sockets;
pub mod account_directory;
pub mod affects;
pub mod ailments;
pub mod apply_names;
pub mod auth_sessions;
pub mod auto_recovery;
pub mod block_mode;
pub mod boot_tables;
pub mod character_creation;
pub mod chat;
pub mod combat;
pub mod client_packet_table;
pub mod client_stream;
pub mod commands;
pub mod companions;
pub mod connection;
pub mod core_relay;
pub mod db_client;
pub mod db_link;
pub mod dragon_soul;
pub mod dragon_soul_actions;
pub mod dragon_soul_table;
pub mod drop_tables;
pub mod dungeon_catalog;
pub mod dungeon_runs;
pub mod emotions;
pub mod event_log;
pub mod equipment;
pub mod experience;
pub mod generated;
pub mod gm;
pub mod ground_items;
pub mod inventory;
pub mod inventory_sorting;
pub mod item_apply_random;
pub mod item_attributes;
pub mod item_ids;
pub mod item_use;
pub mod job;
pub mod json_text;
pub mod management;
pub mod map_instances;
pub mod map_locations;
pub mod map_regions;
pub mod mob_ai;
pub mod mob_elements;
pub mod mounts;
pub mod motion_data;
pub mod metin_stone;
pub mod natural_recovery;
pub mod non_player;
pub mod party;
pub mod party_link;
pub mod pets;
pub mod population;
pub mod player_character;
pub mod point_types;
pub mod quest;
pub mod quickslots;
pub mod refine;
pub mod safebox;
pub mod service_config;
pub mod shop;
pub mod skill_casting;
pub mod stone_setting;
pub mod skills;
pub mod spawn_planner;
pub mod special_inventory;
pub mod text_blocks;
pub mod trade;
pub mod treasure_chests;
pub mod service_context;
pub mod spawn_rules;
pub mod variable_packets;
pub mod vitals;
pub mod whisper;
pub mod world;
pub mod world_population;

#[cfg(test)]
#[path = "../../../tests/unit/game/mob_test_support.rs"]
mod mob_test_support;
