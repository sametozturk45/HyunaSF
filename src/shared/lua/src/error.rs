//! Errors of the interpreter.

use crate::value::Value;

/// An error a script (or the host) raised. `value` is what Lua's `error(value)` carried, usually a message.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{}", .0.display_message())]
pub struct LuaError(pub Box<ErrorDetails>);

#[derive(Debug, Clone)]
pub struct ErrorDetails {
    pub value: Value,
}

impl ErrorDetails {
    fn display_message(&self) -> String {
        match &self.value {
            Value::Str(text) => String::from_utf8_lossy(text).into_owned(),
            other => format!("(error object is a {} value)", other.type_name()),
        }
    }
}

impl LuaError {
    /// An error carrying any Lua value.
    pub fn from_value(value: Value) -> Self {
        Self(Box::new(ErrorDetails { value }))
    }

    /// A runtime error with a text message.
    pub fn runtime(message: impl Into<String>) -> Self {
        Self::from_value(Value::string(message.into()))
    }

    /// A parse error in the style of the reference implementation: `chunk:line: message`.
    pub fn syntax(chunk_name: &str, line: u32, message: &str) -> Self {
        Self::runtime(format!("{chunk_name}:{line}: {message}"))
    }

    pub fn value(&self) -> &Value {
        &self.0.value
    }
}
