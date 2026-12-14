//! Runtime values of the Python subset (the objects a layout script builds).
//!
//! Containers are shared and mutable like in Python (`Rc<RefCell<..>>` for lists and dictionaries), so a helper such
//! as `utils.FindElementRef(window["children"], "board")["x"] = 5` changes the window the script defined. A value
//! the dump cannot know (a C++ module constant, a locale key, `SCREEN_WIDTH`) is a [`Symbolic`] value.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

use super::symbolic::Symbolic;
use super::syntax::{Parameters, Statement};
use crate::classic_theme::python_values::{python_float_text, python_string_repr};

/// A value inside the interpreter.
#[derive(Clone)]
pub enum Value {
    None,
    Bool(bool),
    Integer(i64),
    Float(f64),
    Text(Rc<str>),
    Tuple(Rc<Vec<Value>>),
    List(Rc<RefCell<Vec<Value>>>),
    Dictionary(Rc<RefCell<Dictionary>>),
    Function(Rc<Function>),
    Builtin(Builtin),
    /// A method of a built-in container or string, bound to its owner (`children.append`).
    Method(Rc<(Value, &'static str)>),
    Module(Rc<dyn ModuleObject>),
    Symbolic(Rc<Symbolic>),
    /// An exception class (`KeyError`) usable in `except` and `raise`.
    ExceptionClass(&'static str),
    /// A raised exception bound by `except ... as name`.
    Exception(Rc<(String, String)>),
    /// `range(...)`, `enumerate(...)` and other iterables are materialised; a slice object is kept for `x[a:b]`.
    Slice(Rc<[Option<i64>; 3]>),
}

impl std::fmt::Debug for Value {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&repr(self))
    }
}

/// Built-in functions and types the scripts may call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    Int,
    Float,
    Str,
    Bool,
    List,
    Tuple,
    Dict,
    Abs,
    Min,
    Max,
    Round,
    Len,
    Range,
    Enumerate,
    Zip,
    Map,
    Filter,
    Sorted,
    Reversed,
    Sum,
    Any,
    All,
    GetAttribute,
    SetAttribute,
    HasAttribute,
    IsInstance,
    Repr,
    Chr,
    Ord,
    Print,
    Import,
    Object,
}

impl Builtin {
    /// Name of the builtin (also its symbol when it is called with a symbolic argument).
    pub fn name(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::Float => "float",
            Self::Str => "str",
            Self::Bool => "bool",
            Self::List => "list",
            Self::Tuple => "tuple",
            Self::Dict => "dict",
            Self::Abs => "abs",
            Self::Min => "min",
            Self::Max => "max",
            Self::Round => "round",
            Self::Len => "len",
            Self::Range => "range",
            Self::Enumerate => "enumerate",
            Self::Zip => "zip",
            Self::Map => "map",
            Self::Filter => "filter",
            Self::Sorted => "sorted",
            Self::Reversed => "reversed",
            Self::Sum => "sum",
            Self::Any => "any",
            Self::All => "all",
            Self::GetAttribute => "getattr",
            Self::SetAttribute => "setattr",
            Self::HasAttribute => "hasattr",
            Self::IsInstance => "isinstance",
            Self::Repr => "repr",
            Self::Chr => "chr",
            Self::Ord => "ord",
            Self::Print => "print",
            Self::Import => "__import__",
            Self::Object => "object",
        }
    }

    /// The original wraps these so a symbolic argument gives a symbolic call instead of a `TypeError`
    /// (`SYMBOLIC_AWARE_BUILTINS`).
    pub fn is_symbolic_aware(self) -> bool {
        matches!(self, Self::Int | Self::Float | Self::Str | Self::Abs | Self::Min | Self::Max | Self::Round | Self::Len)
    }
}

/// A module object the host provides (C++ stand-ins, locale modules, the client's pure Python helpers).
pub trait ModuleObject {
    fn name(&self) -> &str;
    /// `module.attribute`. `line` is the script line that reads it.
    fn get_attribute(&self, attribute: &str, line: u32) -> Result<Value, super::PythonError>;
    /// `module.attribute = value`.
    fn set_attribute(&self, attribute: &str, value: Value, line: u32) -> Result<(), super::PythonError>;
    /// Marks the module as imported by the script (an `import` statement ran).
    fn mark_imported(&self) {}
}

/// Source text and origin of a module's code (functions keep it so branches inside them can quote their test).
#[derive(Debug)]
pub struct CodeUnit {
    pub source: Rc<str>,
    /// True for the layout script itself (its lines are what the report shows), false for helper modules.
    pub is_script: bool,
}

/// Variables of one scope.
pub type Namespace = Rc<RefCell<HashMap<String, Value>>>;

/// A user defined function (`def` or `lambda`).
pub struct Function {
    pub name: String,
    pub parameters: Parameters,
    pub defaults: Vec<Value>,
    pub body: FunctionBody,
    pub globals: Namespace,
    /// Scopes of the enclosing functions, innermost first (closures).
    pub enclosing: Vec<Namespace>,
    /// Names the body assigns (its locals, without the `global` ones) and the `global` declarations.
    pub local_names: Rc<std::collections::HashSet<String>>,
    pub global_names: Rc<std::collections::HashSet<String>>,
    pub code: Rc<CodeUnit>,
    /// Function attributes (`setattr(Recalculate, "NEXT_Y", ...)`).
    pub attributes: RefCell<HashMap<String, Value>>,
}

pub enum FunctionBody {
    Statements(Rc<Vec<Statement>>),
    /// A lambda's single expression.
    Expression(Rc<super::syntax::Expression>),
}

/// An insertion ordered dictionary with Python key equality.
#[derive(Clone, Default)]
pub struct Dictionary {
    entries: Vec<(Value, Value)>,
}

impl Dictionary {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[(Value, Value)] {
        &self.entries
    }

    fn position(&self, key: &Value) -> Option<usize> {
        self.entries.iter().position(|(existing, _)| keys_equal(existing, key))
    }

    pub fn get(&self, key: &Value) -> Option<&Value> {
        self.position(key).map(|index| &self.entries[index].1)
    }

    pub fn get_text(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|(existing, _)| matches!(existing, Value::Text(text) if &**text == key)).map(|(_, value)| value)
    }

    pub fn contains(&self, key: &Value) -> bool {
        self.position(key).is_some()
    }

    /// Sets `key`; an existing key keeps its position (Python dictionaries do).
    pub fn insert(&mut self, key: Value, value: Value) {
        match self.position(&key) {
            Some(index) => self.entries[index].1 = value,
            None => self.entries.push((key, value)),
        }
    }

    pub fn remove(&mut self, key: &Value) -> Option<Value> {
        self.position(key).map(|index| self.entries.remove(index).1)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Whether a value can be a dictionary key, and the `TypeError` message when not.
pub fn check_hashable(value: &Value) -> Result<(), super::PythonError> {
    match value {
        Value::List(_) | Value::Dictionary(_) | Value::Slice(_) => Err(super::PythonError::new("TypeError", format!("unhashable type: '{}'", type_name(value)))),
        Value::Tuple(elements) => elements.iter().try_for_each(check_hashable),
        _ => Ok(()),
    }
}

/// Key equality of hashable values: numbers by value (`1 == 1.0 == True`), strings, tuples element-wise, everything
/// else (symbolic values, functions, modules) by identity.
pub fn keys_equal(left: &Value, right: &Value) -> bool {
    if let (Some(left), Some(right)) = (number_of(left), number_of(right)) {
        return left == right;
    }
    match (left, right) {
        (Value::None, Value::None) => true,
        (Value::Text(left), Value::Text(right)) => left == right,
        (Value::Tuple(left), Value::Tuple(right)) => left.len() == right.len() && left.iter().zip(right.iter()).all(|(left, right)| keys_equal(left, right)),
        _ => is_same_object(left, right),
    }
}

/// `left is right`.
pub fn is_same_object(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::None, Value::None) => true,
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::Integer(left), Value::Integer(right)) => left == right,
        (Value::Text(left), Value::Text(right)) => Rc::ptr_eq(left, right) || left == right,
        (Value::Tuple(left), Value::Tuple(right)) => Rc::ptr_eq(left, right),
        (Value::List(left), Value::List(right)) => Rc::ptr_eq(left, right),
        (Value::Dictionary(left), Value::Dictionary(right)) => Rc::ptr_eq(left, right),
        (Value::Function(left), Value::Function(right)) => Rc::ptr_eq(left, right),
        (Value::Builtin(left), Value::Builtin(right)) => left == right,
        (Value::Module(left), Value::Module(right)) => std::ptr::addr_eq(Rc::as_ptr(left), Rc::as_ptr(right)),
        (Value::Symbolic(left), Value::Symbolic(right)) => Rc::ptr_eq(left, right),
        (Value::ExceptionClass(left), Value::ExceptionClass(right)) => left == right,
        (Value::Exception(left), Value::Exception(right)) => Rc::ptr_eq(left, right),
        _ => false,
    }
}

/// The number of a numeric value (`bool` counts, as in Python arithmetic), or `None`.
pub fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Bool(flag) => Some(f64::from(u8::from(*flag))),
        Value::Integer(number) => Some(*number as f64),
        Value::Float(number) => Some(*number),
        _ => None,
    }
}

/// Python's type name of a value (for error messages).
pub fn type_name(value: &Value) -> &'static str {
    match value {
        Value::None => "NoneType",
        Value::Bool(_) => "bool",
        Value::Integer(_) => "int",
        Value::Float(_) => "float",
        Value::Text(_) => "str",
        Value::Tuple(_) => "tuple",
        Value::List(_) => "list",
        Value::Dictionary(_) => "dict",
        Value::Function(_) => "function",
        Value::Builtin(_) => "builtin_function_or_method",
        Value::Method(_) => "builtin_function_or_method",
        Value::Module(_) => "module",
        Value::Symbolic(_) => "Expression",
        Value::ExceptionClass(_) => "type",
        Value::Exception(_) => "Exception",
        Value::Slice(_) => "slice",
    }
}

/// `repr(value)`. Symbolic values show their expression text (`Expression.__repr__`).
pub fn repr(value: &Value) -> String {
    let mut text = String::new();
    write_repr(value, &mut text);
    text
}

fn write_repr(value: &Value, output: &mut String) {
    match value {
        Value::None => output.push_str("None"),
        Value::Bool(flag) => output.push_str(if *flag { "True" } else { "False" }),
        Value::Integer(number) => {
            let _ = write!(output, "{number}");
        }
        Value::Float(number) => output.push_str(&python_float_text(*number)),
        Value::Text(text) => output.push_str(&python_string_repr(text)),
        Value::Tuple(elements) => {
            output.push('(');
            write_sequence(elements, output);
            if elements.len() == 1 {
                output.push(',');
            }
            output.push(')');
        }
        Value::List(elements) => {
            output.push('[');
            write_sequence(&elements.borrow(), output);
            output.push(']');
        }
        Value::Dictionary(dictionary) => {
            output.push('{');
            for (index, (key, item)) in dictionary.borrow().entries().iter().enumerate() {
                if index > 0 {
                    output.push_str(", ");
                }
                write_repr(key, output);
                output.push_str(": ");
                write_repr(item, output);
            }
            output.push('}');
        }
        Value::Function(function) => {
            let _ = write!(output, "<function {}>", function.name);
        }
        Value::Builtin(builtin) => {
            let _ = write!(output, "<built-in function {}>", builtin.name());
        }
        Value::Method(method) => {
            let _ = write!(output, "<built-in method {} of {} object>", method.1, type_name(&method.0));
        }
        Value::Module(module) => {
            let _ = write!(output, "<module '{}'>", module.name());
        }
        Value::Symbolic(symbolic) => output.push_str(&symbolic.text),
        Value::ExceptionClass(name) => {
            let _ = write!(output, "<class '{name}'>");
        }
        Value::Exception(exception) => {
            let _ = write!(output, "{}({})", exception.0, python_string_repr(&exception.1));
        }
        Value::Slice(parts) => {
            let part = |part: &Option<i64>| part.map_or_else(|| "None".to_string(), |number| number.to_string());
            let _ = write!(output, "slice({}, {}, {})", part(&parts[0]), part(&parts[1]), part(&parts[2]));
        }
    }
}

fn write_sequence(elements: &[Value], output: &mut String) {
    for (index, element) in elements.iter().enumerate() {
        if index > 0 {
            output.push_str(", ");
        }
        write_repr(element, output);
    }
}

/// `str(value)` for values whose text does not depend on the evaluation (everything except a top level symbolic
/// value, which the interpreter turns into `${...}` with a warning).
pub fn plain_str(value: &Value) -> String {
    match value {
        Value::Text(text) => text.to_string(),
        Value::Exception(exception) => exception.1.clone(),
        other => repr(other),
    }
}

/// Builds a text value.
pub fn text(value: impl Into<Rc<str>>) -> Value {
    Value::Text(value.into())
}

/// Builds a list value.
pub fn list(elements: Vec<Value>) -> Value {
    Value::List(Rc::new(RefCell::new(elements)))
}

/// Builds a tuple value.
pub fn tuple(elements: Vec<Value>) -> Value {
    Value::Tuple(Rc::new(elements))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_matches_python() {
        let nested = tuple(vec![Value::Integer(1), text("a'b"), Value::Float(0.5), Value::None, Value::Bool(true)]);
        assert_eq!(repr(&nested), "(1, \"a'b\", 0.5, None, True)");
        assert_eq!(repr(&tuple(vec![Value::Integer(1)])), "(1,)");
        let mut dictionary = Dictionary::new();
        dictionary.insert(text("x"), list(vec![]));
        assert_eq!(repr(&Value::Dictionary(Rc::new(RefCell::new(dictionary)))), "{'x': []}");
    }

    #[test]
    fn dictionary_keeps_first_position_and_numeric_keys_match() {
        let mut dictionary = Dictionary::new();
        dictionary.insert(text("color"), Value::Integer(1));
        dictionary.insert(text("x"), Value::Integer(2));
        dictionary.insert(text("color"), Value::Integer(3));
        assert_eq!(dictionary.entries().len(), 2);
        assert!(matches!(dictionary.entries()[0].1, Value::Integer(3)));
        dictionary.insert(Value::Integer(1), Value::None);
        assert!(dictionary.contains(&Value::Float(1.0)));
        assert!(dictionary.contains(&Value::Bool(true)));
    }
}
