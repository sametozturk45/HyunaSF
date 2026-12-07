//! A pure Rust interpreter of the Lua 5.0 / 5.1 dialect the original quest scripts use.
//!
//! * [`Lua`] is the state; [`Value`] a script value.
//! * Scripts run in threads ([`Lua::spawn`], [`Lua::resume`]); a script can suspend itself and be resumed later, which is
//!   how quest dialogues wait for the player's answer.
//! * [`Lua::open_standard_library`] installs the standard library (base, string, table, math, os, coroutine and the Lua 5.0
//!   global aliases such as `getn` and `tinsert`).

mod ast;
mod error;
mod format;
mod interpreter;
mod lexer;
mod parser;
mod stdlib;
mod thread;
mod value;

pub use error::LuaError;
pub use interpreter::Lua;
/// The tokenizer, for tools that read quest source without running it (it knows the server's spellings `begin`, `!`, `!=`).
pub use lexer::{Spanned, Token, tokenize};
pub use thread::{LuaThread, ResumeOutcome, ThreadStatus};
pub use value::{BoxFuture, NativeReturn, Table, TableRef, Value, format_number, parse_number};

#[cfg(test)]
#[path = "../../../../tests/unit/shared/lua/lib.rs"]
mod tests;
