//! HyunaSF database service: the single authority between the game/auth processes and MariaDB.
//!
//! Layering (see `docs/database/phase3-db-service.md`):
//! * [`peer`]: one connected game/auth core, with an outbound frame queue;
//! * [`dispatch`]: `header -> handler` registry (Command pattern);
//! * [`state`]: shared service state (peer registry, SQL pools, lifecycle listeners);
//! * [`handlers`]: packet handlers, grouped by slice of the original `ClientManager`;
//! * [`server`]: accept loop and per-peer session tasks.

pub mod boot;
pub mod building;
pub mod boot_packet;
pub mod calendar;
pub mod cache;
pub mod channel_status;
pub mod config;
pub mod create_throttle;
pub mod database;
pub mod dispatch;
pub mod event_flags;
pub mod event_manager;
pub mod game_log;
pub mod guild;
pub mod guild_reservation;
pub mod guild_war;
pub mod handlers;
pub mod item_award;
pub mod item_id_range;
pub mod item_shop;
pub mod login;
pub mod management;
pub mod marriage;
pub mod money_log;
pub mod monarch;
pub mod party;
pub mod peer;
pub mod presence;
pub mod priv_manager;
pub mod repository;
pub mod safebox_password;
pub mod server;
pub mod state;
pub mod storage_grid;
