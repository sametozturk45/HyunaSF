//! The data behind the friendly pages (items, mobs, quests, checks), separate from everything that draws.
//!
//! * [`records`]: items and mobs with typed fields.
//! * [`labels`]: Turkish labels for the proto identifiers.
//! * [`query`]: search, filters, sorting, filter facets.
//! * [`quests`]: quest summaries and the "what the server still lacks" progress.
//! * [`checks`]: the grouped summary of the checking tools.
//! * [`loader`]: the only module here that reads files (through the `hyunasf_tools` library).

pub mod checks;
pub mod filters;
pub mod labels;
pub mod loader;
pub mod localized;
pub mod query;
pub mod quests;
pub mod records;
pub mod relations;
