//! The management channel of the running server (HyunaSF): a tool connects to a port of its own
//! ([`server`]), proves that it has the key and asks for things ([`actions`]). What concerns a character in the game
//! is ordered from the core it is on ([`orders`]); a character that is not in the game is changed here, together with
//! the write-behind cache. Design: `docs/architecture/management-channel.md`.

pub mod actions;
pub mod orders;
pub mod server;
