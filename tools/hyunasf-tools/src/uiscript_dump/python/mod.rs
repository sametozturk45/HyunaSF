//! A small Python interpreter for the client's layout scripts (`uiscript/*.py`), written so the dump does not need a
//! Python installation.
//!
//! The scripts are code, not data (`SCREEN_WIDTH - 176`, `if app.ENABLE_X:`, helper functions, `"btn{}".format(i)`),
//! but they use a small part of Python. This module implements that part with Python 3 semantics plus the Python 2
//! meanings the original dump applied (`/` floors integers, `has_key`), and with *symbolic* values for everything the
//! dump cannot know: a C++ module constant, a locale key or the screen size stays an expression
//! ([`symbolic::Symbolic`]) that arithmetic, calls and indexing extend instead of computing.
//!
//! * [`tokenizer`] / [`parser`] / [`syntax`]: source -> syntax tree, with CPython's error messages for the
//!   indentation and Python 2 syntax problems the dump reports.
//! * [`value`]: runtime values; [`arithmetic`]: Python arithmetic on concrete values; [`symbolic`]: the symbolic
//!   expression values and their linear forms.
//! * [`interpreter`]: runs a module; asks an [`interpreter::EvaluationHost`] how to decide a symbolic condition,
//!   what an `import` returns and where warnings go.
//!
//! Counterpart: the evaluation part of `tools/client-ui/dump-uiscript.py`, which ran the scripts with CPython and
//! stand-in objects.

pub mod arithmetic;
pub mod interpreter;
pub mod parser;
pub mod symbolic;
pub mod syntax;
pub mod tokenizer;
pub mod value;

/// A Python exception raised while a script runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonError {
    /// Python's exception type name (`NameError`, `KeyError` ...).
    pub type_name: String,
    /// `str(exception)`.
    pub message: String,
    /// Line of the innermost script frame the exception passed through (`describe_error` reads the traceback the
    /// same way); `None` until it leaves a script frame.
    pub line: Option<u32>,
    /// True for the time limit: no `except` clause may catch it.
    pub is_fatal: bool,
}

impl PythonError {
    pub fn new(type_name: &str, message: impl Into<String>) -> Self {
        Self { type_name: type_name.to_string(), message: message.into(), line: None, is_fatal: false }
    }

    /// `KeyError(key)`: its message is the key's `repr`, as `str(KeyError('b'))` is `'b'`.
    pub fn key_error(key: &value::Value) -> Self {
        Self::new("KeyError", value::repr(key))
    }

    pub fn attribute_error(message: impl Into<String>) -> Self {
        Self::new("AttributeError", message)
    }

    pub fn type_error(message: impl Into<String>) -> Self {
        Self::new("TypeError", message)
    }
}

/// Parent of each built-in exception type (CPython's hierarchy, the part the scripts can meet).
pub fn exception_parent(type_name: &str) -> Option<&'static str> {
    Some(match type_name {
        "BaseException" => return None,
        "Exception" => "BaseException",
        "ZeroDivisionError" | "OverflowError" => "ArithmeticError",
        "KeyError" | "IndexError" => "LookupError",
        "UnboundLocalError" => "NameError",
        "RecursionError" | "NotImplementedError" => "RuntimeError",
        "IndentationError" => "SyntaxError",
        "TabError" => "IndentationError",
        _ => "Exception",
    })
}

/// Whether an exception of `type_name` is caught by `except handler_type`.
pub fn exception_matches(type_name: &str, handler_type: &str) -> bool {
    let mut current = Some(type_name);
    while let Some(name) = current {
        if name == handler_type {
            return true;
        }
        current = exception_parent(name);
    }
    false
}

/// Exception classes reachable as builtins.
pub const EXCEPTION_CLASSES: &[&str] = &[
    "BaseException",
    "Exception",
    "ArithmeticError",
    "ZeroDivisionError",
    "OverflowError",
    "LookupError",
    "KeyError",
    "IndexError",
    "NameError",
    "UnboundLocalError",
    "TypeError",
    "ValueError",
    "AttributeError",
    "RuntimeError",
    "RecursionError",
    "NotImplementedError",
    "AssertionError",
    "ImportError",
    "StopIteration",
    "SyntaxError",
    "IndentationError",
    "TabError",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exception_hierarchy() {
        assert!(exception_matches("KeyError", "LookupError"));
        assert!(exception_matches("KeyError", "Exception"));
        assert!(exception_matches("TabError", "SyntaxError"));
        assert!(!exception_matches("KeyError", "IndexError"));
    }
}
