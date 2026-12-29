//! The data behind the friendly pages (items, mobs, quests, checks), separate from everything that draws.
//!
//! * [`records`]: items and mobs with typed fields.
//! * [`labels`]: Turkish labels for the proto identifiers.
//! * [`query`]: search, filters, sorting, filter facets.
//! * [`quests`]: quest summaries and the "what the server still lacks" progress.
//! * [`checks`]: the grouped summary of the checking tools.
//! * [`players`], [`gift`], [`item_edit`]: characters, the "give an item" and "edit an item" forms (the management pages);
//!   [`pending`]: what the running server changed before the database shows it.
//! * [`loader`]: the only module here that reads files (through the `hyunasf_tools` library).

pub mod checks;
pub mod filters;
pub mod gift;
pub mod item_edit;
pub mod labels;
pub mod loader;
pub mod localized;
pub mod pending;
pub mod players;
pub mod query;
pub mod quest_words;
pub mod quests;
pub mod records;
pub mod relations;
