//! Helpers to put host functions into the Lua state under dotted names like `pc.getqf`.

use hyunasf_lua::{Lua, LuaError, Value};

/// Defines `qualified_name` (`"say"` or `"pc.getqf"`): the tables on the way are created when missing.
pub fn define(lua: &Lua, qualified_name: &str, function: Value) {
    match qualified_name.split_once('.') {
        None => lua.set_global(qualified_name, function),
        Some((namespace, member)) => {
            let table = match lua.get_global(namespace) {
                Value::Table(table) => table,
                _ => {
                    let table = Value::new_table();
                    lua.set_global(namespace, table.clone());
                    match table {
                        Value::Table(table) => table,
                        _ => unreachable!("new_table makes a table"),
                    }
                }
            };
            table.borrow_mut().set(Value::string(member), function);
        }
    }
}

/// Whether `qualified_name` is already defined.
pub fn is_defined(lua: &Lua, qualified_name: &str) -> bool {
    match qualified_name.split_once('.') {
        None => !lua.get_global(qualified_name).is_nil(),
        Some((namespace, member)) => match lua.get_global(namespace) {
            Value::Table(table) => !table.borrow().get_str(member).is_nil(),
            _ => false,
        },
    }
}

/// A function for a name that is part of the quest API but not written yet: calling it stops the script with a
/// clear error (the original quests call these by name, so a missing one must be visible, never silent).
pub fn not_implemented(lua: &Lua, qualified_name: &str) -> Value {
    let name = qualified_name.to_string();
    lua.native_values(qualified_name, move |_, _| Err(LuaError::runtime(format!("quest function `{name}` is not implemented yet"))))
}
