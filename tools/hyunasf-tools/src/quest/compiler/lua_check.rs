//! The [`SyntaxChecker`] the commands use: the server's own Lua parser (`hyunasf-lua`), which knows the same dialect
//! the server runs (`begin`, `!`, `!=`). The original `qc` used the modified Lua 5.0 parser for the same check.

use hyunasf_lua::Lua;

use super::parser::SyntaxChecker;

/// Compiles the text without running it.
pub struct LuaSyntaxChecker {
    lua: Lua,
}

impl LuaSyntaxChecker {
    pub fn new() -> Self {
        Self { lua: Lua::new() }
    }
}

impl Default for LuaSyntaxChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl SyntaxChecker for LuaSyntaxChecker {
    fn check(&self, source: &[u8], chunk_name: &str) -> Result<(), String> {
        self.lua.load(source, chunk_name).map(|_| ()).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_dialect_parses_and_errors_are_reported() {
        let checker = LuaSyntaxChecker::new();
        assert!(checker.check(b"if ! a != b then say ( \"x\" ) end", "test").is_ok());
        assert!(checker.check(b"if a then", "test").is_err());
    }
}
