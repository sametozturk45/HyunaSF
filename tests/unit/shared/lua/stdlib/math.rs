//! Unit tests of `src/shared/lua/src/stdlib/math.rs`; compiled into that module as its `tests` child.

use crate::{Lua, Value};

#[test]
fn math_functions() {
    let lua = Lua::new();
    lua.open_standard_library();
    let function = lua.load(b"return math.floor(3.7), math.ceil(3.2), math.max(1, 9, 4), math.min(5, 2), math.abs(-3), math.mod(7, 3), math.sqrt(16), math.random(5) <= 5", "t").unwrap();
    let result = lua.call(&function, vec![]).unwrap();
    let numbers: Vec<f64> = result.iter().take(7).map(|value| value.to_number().unwrap()).collect();
    assert_eq!(numbers, [3.0, 4.0, 9.0, 2.0, 3.0, 1.0, 4.0]);
    assert!(matches!(result[7], Value::Bool(true)));
}
