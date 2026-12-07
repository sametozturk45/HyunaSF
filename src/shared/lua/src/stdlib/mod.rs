//! The standard library: base functions, `string`, `table`, `math`, `os`, `coroutine` and the Lua 5.0 global aliases.

mod aliases;
mod base;
mod coroutine;
mod math;
mod os;
mod pattern;
mod string;
mod table;

use std::rc::Rc;

use crate::error::LuaError;
use crate::interpreter::Lua;
use crate::value::{TableRef, Value};

impl Lua {
    /// Installs the whole standard library into the globals.
    pub fn open_standard_library(&self) {
        base::open(self);
        string::open(self);
        table::open(self);
        math::open(self);
        os::open(self);
        coroutine::open(self);
        aliases::open(self);
    }

    /// Registers `table.name = function` (creating the global table when needed) and returns the table.
    pub(crate) fn library_table(&self, name: &str) -> TableRef {
        match self.get_global(name) {
            Value::Table(table) => table,
            _ => {
                let table = Value::new_table();
                self.set_global(name, table.clone());
                let Value::Table(table) = table else { unreachable!() };
                table
            }
        }
    }
}

/// Typed access to the arguments of a native function, with the reference implementation's error messages.
pub(crate) struct Arguments<'a> {
    function: &'a str,
    values: &'a [Value],
}

impl<'a> Arguments<'a> {
    pub fn new(function: &'a str, values: &'a [Value]) -> Self {
        Arguments { function, values }
    }

    fn error(&self, index: usize, expected: &str) -> LuaError {
        let actual = self.values.get(index).map_or("no value", Value::type_name);
        LuaError::runtime(format!("bad argument #{} to '{}' ({expected} expected, got {actual})", index + 1, self.function))
    }

    pub fn invalid(&self, index: usize, message: &str) -> LuaError {
        LuaError::runtime(format!("bad argument #{} to '{}' ({message})", index + 1, self.function))
    }

    /// The argument, or `nil` when it is missing.
    pub fn value(&self, index: usize) -> Value {
        self.values.get(index).cloned().unwrap_or(Value::Nil)
    }

    pub fn any(&self, index: usize) -> Result<&'a Value, LuaError> {
        self.values.get(index).ok_or_else(|| LuaError::runtime(format!("bad argument #{} to '{}' (value expected)", index + 1, self.function)))
    }

    pub fn is_none_or_nil(&self, index: usize) -> bool {
        self.values.get(index).is_none_or(Value::is_nil)
    }

    pub fn number(&self, index: usize) -> Result<f64, LuaError> {
        self.values.get(index).and_then(Value::to_number).ok_or_else(|| self.error(index, "number"))
    }

    pub fn optional_number(&self, index: usize, default: f64) -> Result<f64, LuaError> {
        if self.is_none_or_nil(index) { Ok(default) } else { self.number(index) }
    }

    pub fn integer(&self, index: usize) -> Result<i64, LuaError> {
        self.number(index).map(|number| number as i64)
    }

    pub fn optional_integer(&self, index: usize, default: i64) -> Result<i64, LuaError> {
        if self.is_none_or_nil(index) { Ok(default) } else { self.integer(index) }
    }

    pub fn string(&self, index: usize) -> Result<Rc<[u8]>, LuaError> {
        self.values.get(index).and_then(Value::to_text).ok_or_else(|| self.error(index, "string"))
    }

    pub fn table(&self, index: usize) -> Result<TableRef, LuaError> {
        match self.values.get(index) {
            Some(Value::Table(table)) => Ok(Rc::clone(table)),
            _ => Err(self.error(index, "table")),
        }
    }

    pub fn function(&self, index: usize) -> Result<&'a Value, LuaError> {
        match self.values.get(index) {
            Some(function @ (Value::Function(_) | Value::Native(_))) => Ok(function),
            _ => Err(self.error(index, "function")),
        }
    }
}

/// A one value result.
pub(crate) fn one(value: Value) -> Result<Vec<Value>, LuaError> {
    Ok(vec![value])
}
