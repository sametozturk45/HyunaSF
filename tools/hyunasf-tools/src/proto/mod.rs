//! Proto data tools (`proto` command): `item_proto.txt` / `mob_proto.txt` with their name files.
//!
//! * [`kind`]: item vs mob (file names, summary columns).
//! * [`browse`]: rows as list entries, search queries.
//! * [`validation`]: the server loader's verdict plus row level checks.
//! * [`exchange`]: JSON / CSV export and import (lossless).
//! * [`diff`]: differences between two versions.
//! * [`database`] / [`database_client`]: the files against the database tables (`db-diff`).
//! * [`loader`]: the file I/O.
//!
//! Text level work uses [`crate::formats::proto_text`] (columns as written, flag names kept); the meaning of the
//! columns comes from `hyunasf-proto`, the same reader the db service uses.

pub mod browse;
pub mod database;
pub mod database_client;
pub mod diff;
pub mod exchange;
pub mod kind;
pub mod loader;
pub mod validation;
