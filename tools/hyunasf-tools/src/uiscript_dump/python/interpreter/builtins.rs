//! Built-in functions available to the scripts (the sandbox's `__builtins__` of the original).
//!
//! `open`, `exec`, `eval`, `compile`, `input` ... are not provided (the original removed them). The Python 2 names
//! the scripts may use are aliases: `xrange` = `range`, `unicode` / `basestring` = `str`, `long` = `int`; `map`,
//! `filter` and `zip` return lists as in Python 2. `int`, `float`, `str`, `abs`, `min`, `max`, `round` and `len`
//! called with a symbolic positional argument return a symbolic call (`float(SCREEN_WIDTH)`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::super::arithmetic::concrete_ordering;
use super::super::symbolic::Symbolic;
use super::super::value::{Builtin, Dictionary, Value, check_hashable, list, repr, text, tuple, type_name};
use super::super::{EXCEPTION_CLASSES, PythonError};
use super::{EvaluationResult, Interpreter};
use crate::classic_theme::python_values::python_round;

/// The standard built-in names.
pub(super) fn standard_builtins() -> HashMap<String, Value> {
    let mut builtins = HashMap::new();
    let functions = [
        Builtin::Int,
        Builtin::Float,
        Builtin::Str,
        Builtin::Bool,
        Builtin::List,
        Builtin::Tuple,
        Builtin::Dict,
        Builtin::Abs,
        Builtin::Min,
        Builtin::Max,
        Builtin::Round,
        Builtin::Len,
        Builtin::Range,
        Builtin::Enumerate,
        Builtin::Zip,
        Builtin::Map,
        Builtin::Filter,
        Builtin::Sorted,
        Builtin::Reversed,
        Builtin::Sum,
        Builtin::Any,
        Builtin::All,
        Builtin::GetAttribute,
        Builtin::SetAttribute,
        Builtin::HasAttribute,
        Builtin::IsInstance,
        Builtin::Repr,
        Builtin::Chr,
        Builtin::Ord,
        Builtin::Print,
        Builtin::Import,
        Builtin::Object,
    ];
    for function in functions {
        builtins.insert(function.name().to_string(), Value::Builtin(function));
    }
    for (alias, function) in [("xrange", Builtin::Range), ("unicode", Builtin::Str), ("basestring", Builtin::Str), ("long", Builtin::Int)] {
        builtins.insert(alias.to_string(), Value::Builtin(function));
    }
    for name in EXCEPTION_CLASSES {
        builtins.insert((*name).to_string(), Value::ExceptionClass(name));
    }
    builtins.insert("None".to_string(), Value::None);
    builtins.insert("True".to_string(), Value::Bool(true));
    builtins.insert("False".to_string(), Value::Bool(false));
    builtins
}

fn argument_count_error(name: &str, expected: &str, given: usize) -> PythonError {
    PythonError::type_error(format!("{name}() takes {expected} argument{} ({given} given)", if expected == "1" || expected == "exactly one" { "" } else { "s" }))
}

fn integer_argument(value: &Value, function: &str) -> EvaluationResult<i64> {
    match value {
        Value::Integer(number) => Ok(*number),
        Value::Bool(flag) => Ok(i64::from(*flag)),
        other => Err(PythonError::type_error(format!("'{}' object cannot be interpreted as an integer (in {function})", type_name(other)))),
    }
}

/// `int(text)` / `float(text)` parsing with Python's accepted forms.
fn parse_integer(text_value: &str, base: u32) -> Option<i64> {
    let trimmed = text_value.trim();
    let (negative, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digits = if base == 16 { digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")).unwrap_or(digits) } else { digits };
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") {
        return None;
    }
    let value = i64::from_str_radix(&digits.replace('_', ""), base).ok()?;
    Some(if negative { -value } else { value })
}

fn parse_float(text_value: &str) -> Option<f64> {
    let trimmed = text_value.trim();
    match trimmed.to_ascii_lowercase().trim_start_matches(['+', '-']) {
        "inf" | "infinity" | "nan" => {}
        other if other.chars().any(|character| character.is_ascii_alphabetic() && character != 'e') => return None,
        _ => {}
    }
    trimmed.replace('_', "").parse().ok()
}

impl Interpreter<'_> {
    pub(super) fn call_builtin(&mut self, builtin: Builtin, mut arguments: Vec<Value>, keywords: Vec<(String, Value)>) -> EvaluationResult<Value> {
        if builtin.is_symbolic_aware() && arguments.iter().any(|argument| matches!(argument, Value::Symbolic(_))) {
            return Ok(Value::Symbolic(Symbolic::symbol(builtin.name(), None).call(arguments, keywords)));
        }
        let keyword = |name: &str| keywords.iter().find(|(keyword, _)| keyword == name).map(|(_, value)| value.clone());
        let name = builtin.name();
        match builtin {
            Builtin::Int => {
                let base = match arguments.get(1).cloned().or_else(|| keyword("base")) {
                    Some(base) => Some(integer_argument(&base, name)?),
                    None => None,
                };
                match arguments.first() {
                    None => Ok(Value::Integer(0)),
                    Some(Value::Integer(number)) if base.is_none() => Ok(Value::Integer(*number)),
                    Some(Value::Bool(flag)) if base.is_none() => Ok(Value::Integer(i64::from(*flag))),
                    Some(Value::Float(number)) if base.is_none() => {
                        if !number.is_finite() {
                            return Err(PythonError::new(if number.is_nan() { "ValueError" } else { "OverflowError" }, "cannot convert float to integer"));
                        }
                        Ok(Value::Integer(number.trunc() as i64))
                    }
                    Some(Value::Text(value)) => {
                        let base = base.unwrap_or(10);
                        parse_integer(value, base as u32).map(Value::Integer).ok_or_else(|| {
                            PythonError::new("ValueError", format!("invalid literal for int() with base {base}: {}", repr(&text(&**value))))
                        })
                    }
                    Some(other) => Err(PythonError::type_error(format!("int() argument must be a string, a bytes-like object or a real number, not '{}'", type_name(other)))),
                }
            }
            Builtin::Float => match arguments.first() {
                None => Ok(Value::Float(0.0)),
                Some(Value::Float(number)) => Ok(Value::Float(*number)),
                Some(Value::Integer(number)) => Ok(Value::Float(*number as f64)),
                Some(Value::Bool(flag)) => Ok(Value::Float(f64::from(u8::from(*flag)))),
                Some(Value::Text(value)) => parse_float(value).map(Value::Float).ok_or_else(|| PythonError::new("ValueError", format!("could not convert string to float: {}", repr(&text(&**value))))),
                Some(other) => Err(PythonError::type_error(format!("float() argument must be a string or a real number, not '{}'", type_name(other)))),
            },
            Builtin::Str => Ok(text(match arguments.first() {
                None => String::new(),
                Some(value) => self.text_of(value),
            })),
            Builtin::Bool => match arguments.first() {
                None => Ok(Value::Bool(false)),
                Some(value) => self.truth(value).map(Value::Bool),
            },
            Builtin::List => Ok(list(match arguments.first() {
                None => Vec::new(),
                Some(value) => self.iterate(value)?,
            })),
            Builtin::Tuple => Ok(match arguments.first() {
                None => tuple(Vec::new()),
                Some(Value::Tuple(elements)) => Value::Tuple(Rc::clone(elements)),
                Some(value) => tuple(self.iterate(value)?),
            }),
            Builtin::Dict => {
                let mut dictionary = Dictionary::new();
                if let Some(source) = arguments.first() {
                    match source {
                        Value::Dictionary(source) => {
                            for (key, value) in source.borrow().entries() {
                                dictionary.insert(key.clone(), value.clone());
                            }
                        }
                        other => {
                            for pair in self.iterate(other)? {
                                let elements = self.iterate(&pair)?;
                                if elements.len() != 2 {
                                    return Err(PythonError::new("ValueError", format!("dictionary update sequence element has length {}; 2 is required", elements.len())));
                                }
                                check_hashable(&elements[0])?;
                                dictionary.insert(elements[0].clone(), elements[1].clone());
                            }
                        }
                    }
                }
                for (key, value) in keywords {
                    dictionary.insert(text(key.as_str()), value);
                }
                Ok(Value::Dictionary(Rc::new(RefCell::new(dictionary))))
            }
            Builtin::Abs => match arguments.first() {
                Some(Value::Integer(number)) => number.checked_abs().map(Value::Integer).ok_or_else(|| PythonError::new("OverflowError", "tamsayı 64 bite sığmıyor")),
                Some(Value::Bool(flag)) => Ok(Value::Integer(i64::from(*flag))),
                Some(Value::Float(number)) => Ok(Value::Float(number.abs())),
                Some(other) => Err(PythonError::type_error(format!("bad operand type for abs(): '{}'", type_name(other)))),
                None => Err(argument_count_error(name, "exactly one", 0)),
            },
            Builtin::Min | Builtin::Max => {
                let candidates = if arguments.len() == 1 { self.iterate(&arguments[0])? } else { arguments.clone() };
                let key_function = keyword("key");
                if candidates.is_empty() {
                    return match keyword("default") {
                        Some(default) => Ok(default),
                        None => Err(PythonError::new("ValueError", format!("{name}() iterable argument is empty"))),
                    };
                }
                let mut best = candidates[0].clone();
                let mut best_key = self.sort_key(&key_function, &best)?;
                for candidate in candidates.into_iter().skip(1) {
                    let candidate_key = self.sort_key(&key_function, &candidate)?;
                    let ordering = concrete_ordering(&candidate_key, &best_key)
                        .ok_or_else(|| PythonError::type_error(format!("'<' not supported between instances of '{}' and '{}'", type_name(&candidate_key), type_name(&best_key))))?;
                    let better = if builtin == Builtin::Min { ordering.is_lt() } else { ordering.is_gt() };
                    if better {
                        best = candidate;
                        best_key = candidate_key;
                    }
                }
                Ok(best)
            }
            Builtin::Round => {
                let digits = match arguments.get(1).cloned().or_else(|| keyword("ndigits")) {
                    None | Some(Value::None) => None,
                    Some(digits) => Some(integer_argument(&digits, name)?),
                };
                match (arguments.first(), digits) {
                    (Some(Value::Float(number)), None) => {
                        if !number.is_finite() {
                            return Err(PythonError::new(if number.is_nan() { "ValueError" } else { "OverflowError" }, "cannot convert float to integer"));
                        }
                        Ok(Value::Integer(python_round(*number, 0) as i64))
                    }
                    (Some(Value::Float(number)), Some(digits)) if digits >= 0 => Ok(Value::Float(python_round(*number, digits as usize))),
                    (Some(Value::Float(number)), Some(_)) => Ok(Value::Float(*number)),
                    (Some(Value::Integer(number)), _) => Ok(Value::Integer(*number)),
                    (Some(Value::Bool(flag)), _) => Ok(Value::Integer(i64::from(*flag))),
                    (Some(other), _) => Err(PythonError::type_error(format!("type {} doesn't define __round__ method", type_name(other)))),
                    (None, _) => Err(PythonError::type_error("round() missing required argument 'number' (pos 1)")),
                }
            }
            Builtin::Len => match arguments.first() {
                Some(Value::Text(value)) => Ok(Value::Integer(value.chars().count() as i64)),
                Some(Value::Tuple(elements)) => Ok(Value::Integer(elements.len() as i64)),
                Some(Value::List(elements)) => Ok(Value::Integer(elements.borrow().len() as i64)),
                Some(Value::Dictionary(dictionary)) => Ok(Value::Integer(dictionary.borrow().len() as i64)),
                Some(other) => Err(PythonError::type_error(format!("object of type '{}' has no len()", type_name(other)))),
                None => Err(argument_count_error(name, "exactly one", 0)),
            },
            Builtin::Range => {
                let numbers = arguments.iter().map(|argument| integer_argument(argument, name)).collect::<Result<Vec<_>, _>>()?;
                let (start, stop, step) = match numbers.as_slice() {
                    [stop] => (0, *stop, 1),
                    [start, stop] => (*start, *stop, 1),
                    [start, stop, step] => (*start, *stop, *step),
                    _ => return Err(PythonError::type_error(format!("range expected at most 3 arguments, got {}", numbers.len()))),
                };
                if step == 0 {
                    return Err(PythonError::new("ValueError", "range() arg 3 must not be zero"));
                }
                let mut values = Vec::new();
                let mut current = start;
                while (step > 0 && current < stop) || (step < 0 && current > stop) {
                    values.push(Value::Integer(current));
                    current += step;
                    if values.len() > 10_000_000 {
                        return Err(PythonError::new("MemoryError", "range çok büyük"));
                    }
                }
                Ok(list(values))
            }
            Builtin::Enumerate => {
                let start = match arguments.get(1).cloned().or_else(|| keyword("start")) {
                    Some(start) => integer_argument(&start, name)?,
                    None => 0,
                };
                let Some(iterable) = arguments.first() else { return Err(PythonError::type_error("enumerate() missing required argument 'iterable'")) };
                Ok(list(self.iterate(iterable)?.into_iter().enumerate().map(|(index, value)| tuple(vec![Value::Integer(start + index as i64), value])).collect()))
            }
            Builtin::Zip => {
                let sequences = arguments.iter().map(|argument| self.iterate(argument)).collect::<Result<Vec<_>, _>>()?;
                let length = sequences.iter().map(Vec::len).min().unwrap_or(0);
                Ok(list((0..length).map(|index| tuple(sequences.iter().map(|sequence| sequence[index].clone()).collect())).collect()))
            }
            Builtin::Map => {
                if arguments.len() < 2 {
                    return Err(PythonError::type_error("map() must have at least two arguments."));
                }
                let function = arguments.remove(0);
                let sequences = arguments.iter().map(|argument| self.iterate(argument)).collect::<Result<Vec<_>, _>>()?;
                let length = sequences.iter().map(Vec::len).min().unwrap_or(0);
                let mut results = Vec::with_capacity(length);
                for index in 0..length {
                    let call_arguments = sequences.iter().map(|sequence| sequence[index].clone()).collect();
                    results.push(self.call(&function, call_arguments, Vec::new())?);
                }
                Ok(list(results))
            }
            Builtin::Filter => {
                let (Some(function), Some(iterable)) = (arguments.first(), arguments.get(1)) else { return Err(argument_count_error(name, "2", arguments.len())) };
                let mut results = Vec::new();
                for element in self.iterate(iterable)? {
                    let keep = match function {
                        Value::None => element.clone(),
                        function => self.call(function, vec![element.clone()], Vec::new())?,
                    };
                    if self.truth(&keep)? {
                        results.push(element);
                    }
                }
                Ok(list(results))
            }
            Builtin::Sorted => {
                let Some(iterable) = arguments.first() else { return Err(argument_count_error(name, "1", 0)) };
                let elements = self.iterate(iterable)?;
                let sorted = self.sorted_values(elements, &keyword("key"), keyword("reverse").is_some_and(|value| !matches!(value, Value::Bool(false) | Value::None | Value::Integer(0))))?;
                Ok(list(sorted))
            }
            Builtin::Reversed => {
                let Some(iterable) = arguments.first() else { return Err(argument_count_error(name, "1", 0)) };
                let mut elements = self.iterate(iterable)?;
                elements.reverse();
                Ok(list(elements))
            }
            Builtin::Sum => {
                let Some(iterable) = arguments.first() else { return Err(argument_count_error(name, "1", 0)) };
                let mut total = arguments.get(1).cloned().or_else(|| keyword("start")).unwrap_or(Value::Integer(0));
                for element in self.iterate(iterable)? {
                    total = self.binary_operation("+", total, element)?;
                }
                Ok(total)
            }
            Builtin::Any | Builtin::All => {
                let Some(iterable) = arguments.first() else { return Err(argument_count_error(name, "exactly one", 0)) };
                let want = builtin == Builtin::Any;
                for element in self.iterate(iterable)? {
                    if self.truth(&element)? == want {
                        return Ok(Value::Bool(want));
                    }
                }
                Ok(Value::Bool(!want))
            }
            Builtin::GetAttribute => {
                let (Some(owner), Some(Value::Text(attribute))) = (arguments.first(), arguments.get(1)) else {
                    return Err(PythonError::type_error("getattr(): attribute name must be string"));
                };
                match self.get_attribute(&owner.clone(), &attribute.clone()) {
                    Err(error) if error.type_name == "AttributeError" && arguments.len() > 2 => Ok(arguments[2].clone()),
                    other => other,
                }
            }
            Builtin::SetAttribute => {
                let (Some(owner), Some(Value::Text(attribute)), Some(value)) = (arguments.first(), arguments.get(1), arguments.get(2)) else {
                    return Err(PythonError::type_error("setattr expected 3 arguments"));
                };
                self.set_attribute(&owner.clone(), &attribute.clone(), value.clone())?;
                Ok(Value::None)
            }
            Builtin::HasAttribute => {
                let (Some(owner), Some(Value::Text(attribute))) = (arguments.first(), arguments.get(1)) else {
                    return Err(PythonError::type_error("hasattr(): attribute name must be string"));
                };
                match self.get_attribute(&owner.clone(), &attribute.clone()) {
                    Ok(_) => Ok(Value::Bool(true)),
                    Err(error) if error.type_name == "AttributeError" => Ok(Value::Bool(false)),
                    Err(error) => Err(error),
                }
            }
            Builtin::IsInstance => {
                let (Some(value), Some(types)) = (arguments.first(), arguments.get(1)) else { return Err(argument_count_error(name, "2", arguments.len())) };
                Ok(Value::Bool(is_instance(value, types)))
            }
            Builtin::Repr => match arguments.first() {
                Some(value) => Ok(text(repr(value))),
                None => Err(argument_count_error(name, "exactly one", 0)),
            },
            Builtin::Chr => {
                let code = integer_argument(arguments.first().unwrap_or(&Value::None), name)?;
                let character = u32::try_from(code).ok().and_then(char::from_u32).ok_or_else(|| PythonError::new("ValueError", "chr() arg not in range(0x110000)"))?;
                Ok(text(character.to_string()))
            }
            Builtin::Ord => match arguments.first() {
                Some(Value::Text(value)) if value.chars().count() == 1 => Ok(Value::Integer(i64::from(u32::from(value.chars().next().expect("one character"))))),
                Some(Value::Text(value)) => Err(PythonError::type_error(format!("ord() expected a character, but string of length {} found", value.chars().count()))),
                Some(other) => Err(PythonError::type_error(format!("ord() expected string of length 1, but {} found", type_name(other)))),
                None => Err(argument_count_error(name, "exactly one", 0)),
            },
            Builtin::Print => {
                let parts: Vec<String> = arguments.iter().map(|value| self.text_of(value)).collect();
                self.host.print(parts.join(" "));
                Ok(Value::None)
            }
            Builtin::Import => match arguments.first() {
                Some(Value::Text(module)) => {
                    let module = module.clone();
                    self.import(&module)
                }
                _ => Err(PythonError::type_error("__import__() argument 1 must be str")),
            },
            Builtin::Object => Err(PythonError::new("NotImplementedError", "object() desteklenmiyor")),
        }
    }

    /// The comparison key of a value for `sorted` / `min` / `max` (`key=` function applied when given).
    pub(super) fn sort_key(&mut self, key_function: &Option<Value>, value: &Value) -> EvaluationResult<Value> {
        match key_function {
            Some(Value::None) | None => Ok(value.clone()),
            Some(function) => self.call(function, vec![value.clone()], Vec::new()),
        }
    }

    /// Stable sort with Python ordering (`sorted`, `list.sort`).
    pub(super) fn sorted_values(&mut self, elements: Vec<Value>, key_function: &Option<Value>, reverse: bool) -> EvaluationResult<Vec<Value>> {
        let mut keyed = Vec::with_capacity(elements.len());
        for element in elements {
            keyed.push((self.sort_key(key_function, &element)?, element));
        }
        let mut failure = None;
        keyed.sort_by(|(left, _), (right, _)| {
            concrete_ordering(left, right).unwrap_or_else(|| {
                failure.get_or_insert_with(|| PythonError::type_error(format!("'<' not supported between instances of '{}' and '{}'", type_name(left), type_name(right))));
                std::cmp::Ordering::Equal
            })
        });
        if let Some(error) = failure {
            return Err(error);
        }
        if reverse {
            keyed.reverse();
        }
        Ok(keyed.into_iter().map(|(_, element)| element).collect())
    }
}

/// `isinstance(value, types)` for the built-in types and exception classes.
fn is_instance(value: &Value, types: &Value) -> bool {
    match types {
        Value::Tuple(elements) => elements.iter().any(|element| is_instance(value, element)),
        Value::Builtin(builtin) => match builtin {
            Builtin::Int => matches!(value, Value::Integer(_) | Value::Bool(_)),
            Builtin::Float => matches!(value, Value::Float(_)),
            Builtin::Str => matches!(value, Value::Text(_)),
            Builtin::Bool => matches!(value, Value::Bool(_)),
            Builtin::List => matches!(value, Value::List(_)),
            Builtin::Tuple => matches!(value, Value::Tuple(_)),
            Builtin::Dict => matches!(value, Value::Dictionary(_)),
            Builtin::Object => true,
            _ => false,
        },
        Value::ExceptionClass(class) => matches!(value, Value::Exception(exception) if super::super::exception_matches(&exception.0, class)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_parsing_follows_python() {
        assert_eq!(parse_integer(" 42 ", 10), Some(42));
        assert_eq!(parse_integer("-1_000", 10), Some(-1000));
        assert_eq!(parse_integer("ff", 16), Some(255));
        assert_eq!(parse_integer("4.5", 10), None);
        assert_eq!(parse_float("1e3"), Some(1000.0));
        assert!(parse_float("inf").is_some_and(f64::is_infinite));
        assert_eq!(parse_float("abc"), None);
    }
}
