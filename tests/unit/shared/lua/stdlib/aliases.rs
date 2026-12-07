//! Unit tests of `src/shared/lua/src/stdlib/aliases.rs`; compiled into that module as its `tests` child.

use crate::{Lua, Value};

#[test]
fn lua_5_0_globals_work() {
    let lua = Lua::new();
    lua.open_standard_library();
    let function = lua.load(b"local t = {1, 2} tinsert(t, 3) return getn(t), strfind('abc', 'b'), format('%03d', 7), floor(2.5), strlen('abcd'), gsub('aaa', 'a', 'b')", "t").unwrap();
    let result = lua.call(&function, vec![]).unwrap();
    assert_eq!(result[0].to_number(), Some(3.0));
    assert_eq!(result[1].to_number(), Some(2.0));
    assert_eq!(result[2].to_text().unwrap().as_ref(), b"007");
    assert_eq!(result[3].to_number(), Some(2.0));
    assert!(matches!(result[4], Value::Number(_)));
}
