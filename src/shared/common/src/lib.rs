//! Shared building blocks used by every HyunaSF service:
//! configuration loading, telemetry bootstrap, shutdown handling and DB connectivity.

pub mod config;
pub mod database;
pub mod game_text;
pub mod login;
pub mod shutdown;
pub mod telemetry;
