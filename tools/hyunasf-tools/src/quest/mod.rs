//! Quest data model and analyses.
//!
//! * [`compiler`]: the port of the original quest compiler (`pre_qc.py` + `qc`), used by `quest-compile`.
//! * [`object_tree`]: the compiled tree `quest/object/` (what the original `qc` writes and the server loads).
//! * [`contents`]: what happens in a quest, step by step, for people (`quest-inspect show`, the ToolKit).
//! * [`texts`]: the words behind the text keys of the quests.
//! * [`events`]: the event folder names the server knows.
//! * [`consistency`]: checks that the tree loads the way its author meant (`quest-inspect check`).
//! * [`natives`]: which quest functions scripts call and which of them the Rust server has written
//!   (`quest-inspect natives`).
//! * [`loader`]: the only file I/O of this module, reading the inputs from disk.
//! * [`lua_runtime`]: which names the Rust server's Lua standard library already provides.
//! * [`lua_syntax`]: helpers over the server's own Lua lexer.

pub mod compiler;
pub mod consistency;
pub mod contents;
pub mod events;
pub mod loader;
pub mod lua_runtime;
pub mod lua_syntax;
pub mod natives;
pub mod object_tree;
pub mod texts;
