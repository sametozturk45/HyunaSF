//! Asks the real Lua runtime of the Rust server (`hyunasf-lua`) which names its standard library provides, so
//! `quest-inspect natives` does not report `string.format` or `table.getn` as missing natives even though the
//! original `quest_functions` list contains them.

use hyunasf_lua::{Lua, Value};

/// A Lua state with only the standard library installed.
pub struct StandardLibrary {
    lua: Lua,
}

impl Default for StandardLibrary {
    fn default() -> Self {
        Self::new()
    }
}

impl StandardLibrary {
    pub fn new() -> Self {
        let lua = Lua::new();
        lua.open_standard_library();
        Self { lua }
    }

    /// Whether the dotted `name` (`string.format`, `getn`) resolves to a value in the standard library.
    pub fn provides(&self, name: &str) -> bool {
        let mut segments = name.split('.');
        let Some(first) = segments.next() else { return false };
        let mut value = self.lua.get_global(first);
        for segment in segments {
            value = match &value {
                Value::Table(table) => table.borrow().get_str(segment),
                _ => return false,
            };
        }
        !value.is_nil()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_names_resolve() {
        let library = StandardLibrary::new();
        assert!(library.provides("string.format"));
        assert!(library.provides("pairs"));
        assert!(library.provides("math.random"));
        assert!(!library.provides("pc.getqf"));
        assert!(!library.provides("string.no_such_function"));
        assert!(!library.provides("pairs.member"));
    }
}
