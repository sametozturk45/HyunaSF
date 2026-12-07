//! Write-behind cache for player rows and items (port of the original db `cache<T>` machinery).
//!
//! Semantics intentionally match the original server (see `docs/database/phase3-s4-player-cache.md`):
//! * player rows flush 420 s after the last write, items 300 s, logged-out players are dropped after 600 s;
//! * at most `CACHE_FLUSH_LIMIT_PER_SECOND` item writes per tick;
//! * a failed SQL write is logged and dropped, never retried;
//! * everything dirty is written on a clean shutdown; a crash loses at most the above windows.
//!
//! Layering: [`entry`] (bookkeeping) -> [`store`] (backend trait) -> [`player`]/[`item`] (pure state machines)
//! -> [`service`] (facade + flusher, executes writes through [`persistence`]).

pub mod entry;
pub mod item;
pub mod persistence;
pub mod player;
pub mod price_list;
pub mod service;
pub mod settings;
pub mod store;

pub use service::CacheService;
pub use settings::CacheSettings;
