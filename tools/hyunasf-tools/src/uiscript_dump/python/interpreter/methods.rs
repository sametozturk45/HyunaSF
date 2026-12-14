//! Methods of the built-in types and string formatting.
//!
//! * `str`: `lower`, `upper`, `capitalize`, `title`, `strip` ..., `replace`, `split`, `join`, `startswith`,
//!   `endswith`, `find`, `count`, `format`, `zfill`, `ljust` / `rjust` / `center` and a few predicates.
//! * `list`: `append`, `extend`, `insert`, `pop`, `remove`, `index`, `count`, `reverse`, `sort`, `copy`, `clear`.
//! * `dict`: `get`, `items`, `keys`, `values`, `update`, `setdefault`, `pop`, `copy`, `clear`, `has_key`.
//! * `tuple`: `index`, `count`.
//!
//! `"%s" % value` and `"{}".format(value)` follow CPython's printf-style and format-spec rules for the conversions the
//! scripts can meet. Formatting a symbolic value with `format` gives `${text}` and a warning (`Expression.__format__`).

use std::cell::RefCell;
use std::rc::Rc;

use super::super::value::{Value, check_hashable, list, repr, text, tuple, type_name};
use super::super::PythonError;
use super::{EvaluationResult, Interpreter};
use crate::classic_theme::python_values::python_float_text;

const TEXT_METHODS: &[&str] = &[
    "lower", "upper", "capitalize", "title", "swapcase", "strip", "lstrip", "rstrip", "replace", "split", "rsplit", "splitlines", "join", "startswith",
    "endswith", "find", "rfind", "index", "count", "format", "zfill", "ljust", "rjust", "center", "isdigit", "isalpha", "isalnum", "isspace", "islower",
    "isupper", "encode", "decode",
];
const LIST_METHODS: &[&str] = &["append", "extend", "insert", "pop", "remove", "index", "count", "reverse", "sort", "copy", "clear"];
const DICTIONARY_METHODS: &[&str] = &["get", "items", "keys", "values", "update", "setdefault", "pop", "popitem", "copy", "clear", "has_key"];
const TUPLE_METHODS: &[&str] = &["index", "count"];

fn arguments_error(method: &str, expected: &str, given: usize) -> PythonError {
    PythonError::type_error(format!("{method}() takes {expected} ({given} given)"))
}

fn text_argument<'a>(value: Option<&'a Value>, method: &str) -> EvaluationResult<&'a str> {
    match value {
        Some(Value::Text(value)) => Ok(value),
        Some(other) => Err(PythonError::type_error(format!("{method}() argument must be str, not {}", type_name(other)))),
        None => Err(PythonError::type_error(format!("{method}() missing required argument"))),
    }
}

fn integer_or(value: Option<&Value>, default: i64) -> EvaluationResult<i64> {
    match value {
        None | Some(Value::None) => Ok(default),
        Some(Value::Integer(number)) => Ok(*number),
        Some(Value::Bool(flag)) => Ok(i64::from(*flag)),
        Some(other) => Err(PythonError::type_error(format!("'{}' object cannot be interpreted as an integer", type_name(other)))),
    }
}

/// `str.capitalize` (Python 3.8+: first character title-cased, the rest lower-cased).
fn capitalize(value: &str) -> String {
    let mut characters = value.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters.flat_map(char::to_lowercase)).collect(),
        None => String::new(),
    }
}

fn title(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut previous_is_cased = false;
    for character in value.chars() {
        if previous_is_cased {
            result.extend(character.to_lowercase());
        } else {
            result.extend(character.to_uppercase());
        }
        previous_is_cased = character.is_alphabetic();
    }
    result
}

fn pad(value: &str, width: i64, fill: char, alignment: char) -> String {
    let length = value.chars().count() as i64;
    if width <= length {
        return value.to_string();
    }
    let total = (width - length) as usize;
    let (left, right) = match alignment {
        '<' => (0, total),
        '>' => (total, 0),
        // `str.center`: CPython puts `total / 2 + (total & width & 1)` fill characters on the left.
        _ => {
            let left = total / 2 + (total & width as usize & 1);
            (left, total - left)
        }
    };
    format!("{}{value}{}", fill.to_string().repeat(left), fill.to_string().repeat(right))
}

/// Python's whitespace split / separator split with an optional limit.
fn split_text(value: &str, separator: Option<&str>, limit: i64, from_right: bool) -> Vec<String> {
    let limit = if limit < 0 { usize::MAX } else { limit as usize };
    match separator {
        Some(separator) => {
            let parts: Vec<&str> = if from_right { value.rsplitn(limit.saturating_add(1), separator).collect() } else { value.splitn(limit.saturating_add(1), separator).collect() };
            let mut parts: Vec<String> = parts.into_iter().map(str::to_string).collect();
            if from_right {
                parts.reverse();
            }
            parts
        }
        None => {
            let mut parts = Vec::new();
            let mut rest = value.trim_start();
            while !rest.is_empty() {
                if parts.len() == limit {
                    parts.push(rest.trim_end().to_string());
                    break;
                }
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                parts.push(rest[..end].to_string());
                rest = rest[end..].trim_start();
            }
            parts
        }
    }
}

impl Interpreter<'_> {
    /// The method `name` of a built-in value, if it has one.
    pub(super) fn method_name(owner: &Value, name: &str) -> Option<&'static str> {
        let table = match owner {
            Value::Text(_) => TEXT_METHODS,
            Value::List(_) => LIST_METHODS,
            Value::Dictionary(_) => DICTIONARY_METHODS,
            Value::Tuple(_) => TUPLE_METHODS,
            _ => return None,
        };
        table.iter().find(|method| **method == name).copied()
    }

    pub(super) fn call_method(&mut self, owner: &Value, method: &'static str, arguments: Vec<Value>, keywords: Vec<(String, Value)>) -> EvaluationResult<Value> {
        match owner {
            Value::Text(value) => self.text_method(value, method, arguments, keywords),
            Value::List(elements) => self.list_method(elements, method, arguments, keywords),
            Value::Dictionary(dictionary) => self.dictionary_method(dictionary, method, arguments, keywords),
            Value::Tuple(elements) => self.sequence_search(elements, method, &arguments),
            other => Err(PythonError::attribute_error(format!("'{}' object has no attribute '{method}'", type_name(other)))),
        }
    }

    fn text_method(&mut self, value: &Rc<str>, method: &str, arguments: Vec<Value>, keywords: Vec<(String, Value)>) -> EvaluationResult<Value> {
        let first = arguments.first();
        let strip_characters = |argument: Option<&Value>| -> EvaluationResult<Option<Vec<char>>> {
            match argument {
                None | Some(Value::None) => Ok(None),
                Some(Value::Text(characters)) => Ok(Some(characters.chars().collect())),
                Some(other) => Err(PythonError::type_error(format!("strip arg must be None or str, not {}", type_name(other)))),
            }
        };
        let affix_matches = |argument: Option<&Value>, test: &dyn Fn(&str) -> bool| -> EvaluationResult<bool> {
            match argument {
                Some(Value::Text(affix)) => Ok(test(affix)),
                Some(Value::Tuple(affixes)) => Ok(affixes.iter().any(|affix| matches!(affix, Value::Text(affix) if test(affix)))),
                _ => Err(PythonError::type_error(format!("{method} first arg must be str or a tuple of str"))),
            }
        };
        Ok(match method {
            "lower" => text(value.to_lowercase()),
            "upper" => text(value.to_uppercase()),
            "capitalize" => text(capitalize(value)),
            "title" => text(title(value)),
            "swapcase" => text(value.chars().flat_map(|character| -> Vec<char> { if character.is_uppercase() { character.to_lowercase().collect() } else { character.to_uppercase().collect() } }).collect::<String>()),
            "strip" | "lstrip" | "rstrip" => {
                let characters = strip_characters(first)?;
                let matches = |character: char| match &characters {
                    Some(characters) => characters.contains(&character),
                    None => character.is_whitespace(),
                };
                text(match method {
                    "strip" => value.trim_matches(matches),
                    "lstrip" => value.trim_start_matches(matches),
                    _ => value.trim_end_matches(matches),
                })
            }
            "replace" => {
                let old = text_argument(first, method)?;
                let new = text_argument(arguments.get(1), method)?;
                let count = integer_or(arguments.get(2), -1)?;
                if count < 0 { text(value.replace(old, new)) } else { text(value.replacen(old, new, count as usize)) }
            }
            "split" | "rsplit" => {
                let separator = match first {
                    None | Some(Value::None) => None,
                    Some(Value::Text(separator)) if separator.is_empty() => return Err(PythonError::new("ValueError", "empty separator")),
                    Some(Value::Text(separator)) => Some(separator.to_string()),
                    Some(other) => return Err(PythonError::type_error(format!("must be str or None, not {}", type_name(other)))),
                };
                let limit = integer_or(arguments.get(1).or(keywords.iter().find(|(name, _)| name == "maxsplit").map(|(_, value)| value)), -1)?;
                list(split_text(value, separator.as_deref(), limit, method == "rsplit").into_iter().map(text).collect())
            }
            "splitlines" => list(value.lines().map(text).collect()),
            "join" => {
                let Some(iterable) = first else { return Err(arguments_error(method, "exactly one argument", 0)) };
                let mut parts = Vec::new();
                for (index, element) in self.iterate(iterable)?.into_iter().enumerate() {
                    match element {
                        Value::Text(part) => parts.push(part.to_string()),
                        other => return Err(PythonError::type_error(format!("sequence item {index}: expected str instance, {} found", type_name(&other)))),
                    }
                }
                text(parts.join(value))
            }
            "startswith" => Value::Bool(affix_matches(first, &|affix| value.starts_with(affix))?),
            "endswith" => Value::Bool(affix_matches(first, &|affix| value.ends_with(affix))?),
            "find" | "rfind" | "index" => {
                let needle = text_argument(first, method)?;
                let found = if method == "rfind" { value.rfind(needle) } else { value.find(needle) };
                match found {
                    Some(byte_index) => Value::Integer(value[..byte_index].chars().count() as i64),
                    None if method == "index" => return Err(PythonError::new("ValueError", "substring not found")),
                    None => Value::Integer(-1),
                }
            }
            "count" => {
                let needle = text_argument(first, method)?;
                Value::Integer(if needle.is_empty() { value.chars().count() as i64 + 1 } else { value.matches(needle).count() as i64 })
            }
            "format" => text(self.format_text(value, &arguments, &keywords)?),
            "zfill" => {
                let width = integer_or(first, 0)?;
                let (sign, digits) = match value.chars().next() {
                    Some(sign @ ('+' | '-')) => (sign.to_string(), &value[1..]),
                    _ => (String::new(), &value[..]),
                };
                let padding = (width - value.chars().count() as i64).max(0) as usize;
                text(format!("{sign}{}{digits}", "0".repeat(padding)))
            }
            "ljust" | "rjust" | "center" => {
                let width = integer_or(first, 0)?;
                let fill = match arguments.get(1) {
                    Some(Value::Text(fill)) if fill.chars().count() == 1 => fill.chars().next().expect("one character"),
                    None => ' ',
                    _ => return Err(PythonError::type_error("The fill character must be exactly one character long")),
                };
                let alignment = match method {
                    "ljust" => '<',
                    "rjust" => '>',
                    _ => '^',
                };
                text(pad(value, width, fill, alignment))
            }
            "isdigit" => Value::Bool(!value.is_empty() && value.chars().all(|character| character.is_numeric())),
            "isalpha" => Value::Bool(!value.is_empty() && value.chars().all(char::is_alphabetic)),
            "isalnum" => Value::Bool(!value.is_empty() && value.chars().all(char::is_alphanumeric)),
            "isspace" => Value::Bool(!value.is_empty() && value.chars().all(char::is_whitespace)),
            "islower" => Value::Bool(value.chars().any(char::is_lowercase) && !value.chars().any(char::is_uppercase)),
            "isupper" => Value::Bool(value.chars().any(char::is_uppercase) && !value.chars().any(char::is_lowercase)),
            // Bytes and text are the same here (Python 2 `str` / `unicode`).
            "encode" | "decode" => Value::Text(Rc::clone(value)),
            _ => return Err(PythonError::attribute_error(format!("'str' object has no attribute '{method}'"))),
        })
    }

    fn list_method(&mut self, elements: &Rc<RefCell<Vec<Value>>>, method: &str, arguments: Vec<Value>, keywords: Vec<(String, Value)>) -> EvaluationResult<Value> {
        let first = arguments.first().cloned();
        match method {
            "append" => {
                let Some(value) = first else { return Err(arguments_error("list.append", "exactly one argument", 0)) };
                elements.borrow_mut().push(value);
            }
            "extend" => {
                let Some(iterable) = first else { return Err(arguments_error("list.extend", "exactly one argument", 0)) };
                let added = self.iterate(&iterable)?;
                elements.borrow_mut().extend(added);
            }
            "insert" => {
                let index = integer_or(arguments.first(), 0)?;
                let Some(value) = arguments.get(1).cloned() else { return Err(arguments_error("insert", "exactly 2 arguments", arguments.len())) };
                let mut elements = elements.borrow_mut();
                let length = elements.len() as i64;
                let position = if index < 0 { (index + length).max(0) } else { index.min(length) };
                elements.insert(position as usize, value);
            }
            "pop" => {
                let mut elements = elements.borrow_mut();
                if elements.is_empty() {
                    return Err(PythonError::new("IndexError", "pop from empty list"));
                }
                let length = elements.len() as i64;
                let index = integer_or(arguments.first(), -1)?;
                let position = if index < 0 { index + length } else { index };
                if position < 0 || position >= length {
                    return Err(PythonError::new("IndexError", "pop index out of range"));
                }
                return Ok(elements.remove(position as usize));
            }
            "remove" => {
                let Some(value) = first else { return Err(arguments_error("list.remove", "exactly one argument", 0)) };
                let snapshot = elements.borrow().clone();
                for (index, element) in snapshot.iter().enumerate() {
                    if self.equal(element, &value)? {
                        elements.borrow_mut().remove(index);
                        return Ok(Value::None);
                    }
                }
                return Err(PythonError::new("ValueError", "list.remove(x): x not in list"));
            }
            "index" | "count" => {
                let snapshot = elements.borrow().clone();
                return self.sequence_search(&snapshot, method, &arguments);
            }
            "reverse" => elements.borrow_mut().reverse(),
            "sort" => {
                let key_function = keywords.iter().find(|(name, _)| name == "key").map(|(_, value)| value.clone());
                let reverse = keywords.iter().find(|(name, _)| name == "reverse").is_some_and(|(_, value)| !matches!(value, Value::Bool(false) | Value::None | Value::Integer(0)));
                let snapshot = elements.borrow().clone();
                let sorted = self.sorted_values(snapshot, &key_function, reverse)?;
                *elements.borrow_mut() = sorted;
            }
            "copy" => return Ok(list(elements.borrow().clone())),
            "clear" => elements.borrow_mut().clear(),
            _ => return Err(PythonError::attribute_error(format!("'list' object has no attribute '{method}'"))),
        }
        Ok(Value::None)
    }

    /// `index` / `count` of a tuple or list.
    fn sequence_search(&mut self, elements: &[Value], method: &str, arguments: &[Value]) -> EvaluationResult<Value> {
        let Some(value) = arguments.first() else { return Err(arguments_error(method, "at least 1 argument", 0)) };
        let mut count = 0;
        for (index, element) in elements.iter().enumerate() {
            if self.equal(element, value)? {
                if method == "index" {
                    return Ok(Value::Integer(index as i64));
                }
                count += 1;
            }
        }
        if method == "index" {
            return Err(PythonError::new("ValueError", format!("{} is not in list", repr(value))));
        }
        Ok(Value::Integer(count))
    }

    fn dictionary_method(&mut self, dictionary: &Rc<RefCell<super::super::value::Dictionary>>, method: &str, arguments: Vec<Value>, keywords: Vec<(String, Value)>) -> EvaluationResult<Value> {
        let first = arguments.first().cloned();
        let key = || first.clone().ok_or_else(|| arguments_error(method, "at least 1 argument", 0));
        Ok(match method {
            "get" => {
                let key = key()?;
                check_hashable(&key)?;
                dictionary.borrow().get(&key).cloned().unwrap_or_else(|| arguments.get(1).cloned().unwrap_or(Value::None))
            }
            "has_key" => {
                let key = key()?;
                check_hashable(&key)?;
                Value::Bool(dictionary.borrow().contains(&key))
            }
            "items" => list(dictionary.borrow().entries().iter().map(|(key, value)| tuple(vec![key.clone(), value.clone()])).collect()),
            "keys" => list(dictionary.borrow().entries().iter().map(|(key, _)| key.clone()).collect()),
            "values" => list(dictionary.borrow().entries().iter().map(|(_, value)| value.clone()).collect()),
            "update" => {
                if let Some(source) = first {
                    let pairs: Vec<(Value, Value)> = match &source {
                        Value::Dictionary(source) => source.borrow().entries().to_vec(),
                        other => {
                            let mut pairs = Vec::new();
                            for pair in self.iterate(other)? {
                                let elements = self.iterate(&pair)?;
                                if elements.len() != 2 {
                                    return Err(PythonError::new("ValueError", format!("dictionary update sequence element has length {}; 2 is required", elements.len())));
                                }
                                pairs.push((elements[0].clone(), elements[1].clone()));
                            }
                            pairs
                        }
                    };
                    for (key, value) in pairs {
                        check_hashable(&key)?;
                        dictionary.borrow_mut().insert(key, value);
                    }
                }
                for (key, value) in keywords {
                    dictionary.borrow_mut().insert(text(key.as_str()), value);
                }
                Value::None
            }
            "setdefault" => {
                let key = key()?;
                check_hashable(&key)?;
                let existing = dictionary.borrow().get(&key).cloned();
                match existing {
                    Some(value) => value,
                    None => {
                        let default = arguments.get(1).cloned().unwrap_or(Value::None);
                        dictionary.borrow_mut().insert(key, default.clone());
                        default
                    }
                }
            }
            "pop" => {
                let key = key()?;
                check_hashable(&key)?;
                let removed = dictionary.borrow_mut().remove(&key);
                match (removed, arguments.get(1)) {
                    (Some(value), _) => value,
                    (None, Some(default)) => default.clone(),
                    (None, None) => return Err(PythonError::key_error(&key)),
                }
            }
            "popitem" => {
                let last = dictionary.borrow().entries().last().cloned();
                let Some((key, value)) = last else { return Err(PythonError::new("KeyError", "'popitem(): dictionary is empty'")) };
                dictionary.borrow_mut().remove(&key);
                tuple(vec![key, value])
            }
            "copy" => Value::Dictionary(Rc::new(RefCell::new(dictionary.borrow().clone()))),
            "clear" => {
                dictionary.borrow_mut().clear();
                Value::None
            }
            _ => return Err(PythonError::attribute_error(format!("'dict' object has no attribute '{method}'"))),
        })
    }

    // -- formatting -----------------------------------------------------------------------------------------

    /// `format % values` (printf-style formatting).
    pub(super) fn percent_format(&mut self, format: &str, values: &Value) -> EvaluationResult<String> {
        let positional: Vec<Value> = match values {
            Value::Tuple(elements) => elements.to_vec(),
            other => vec![other.clone()],
        };
        let mapping = match values {
            Value::Dictionary(_) => Some(values.clone()),
            _ => None,
        };
        let mut next = 0;
        let mut result = String::new();
        let characters: Vec<char> = format.chars().collect();
        let mut index = 0;
        while index < characters.len() {
            let character = characters[index];
            index += 1;
            if character != '%' {
                result.push(character);
                continue;
            }
            let mut key = None;
            if characters.get(index) == Some(&'(') {
                let end = characters[index..].iter().position(|character| *character == ')').ok_or_else(|| PythonError::new("ValueError", "incomplete format key"))? + index;
                key = Some(characters[index + 1..end].iter().collect::<String>());
                index = end + 1;
            }
            let mut flags = String::new();
            while let Some(flag @ ('-' | '+' | ' ' | '#' | '0')) = characters.get(index) {
                flags.push(*flag);
                index += 1;
            }
            let take_number = |index: &mut usize, next: &mut usize| -> EvaluationResult<Option<i64>> {
                if characters.get(*index) == Some(&'*') {
                    *index += 1;
                    let value = positional.get(*next).cloned().ok_or_else(|| PythonError::type_error("not enough arguments for format string"))?;
                    *next += 1;
                    return integer_or(Some(&value), 0).map(Some);
                }
                let start = *index;
                while characters.get(*index).is_some_and(char::is_ascii_digit) {
                    *index += 1;
                }
                Ok((*index > start).then(|| characters[start..*index].iter().collect::<String>().parse().unwrap_or(0)))
            };
            let width = take_number(&mut index, &mut next)?;
            let precision = if characters.get(index) == Some(&'.') {
                index += 1;
                Some(take_number(&mut index, &mut next)?.unwrap_or(0))
            } else {
                None
            };
            while matches!(characters.get(index), Some('h' | 'l' | 'L')) {
                index += 1;
            }
            let Some(&conversion) = characters.get(index) else { return Err(PythonError::new("ValueError", "incomplete format")) };
            index += 1;
            if conversion == '%' {
                result.push('%');
                continue;
            }
            let value = match &key {
                Some(key) => {
                    let Some(Value::Dictionary(mapping)) = &mapping else { return Err(PythonError::type_error("format requires a mapping")) };
                    mapping.borrow().get(&text(key.as_str())).cloned().ok_or_else(|| PythonError::key_error(&text(key.as_str())))?
                }
                None => {
                    let value = positional.get(next).cloned().ok_or_else(|| PythonError::type_error("not enough arguments for format string"))?;
                    next += 1;
                    value
                }
            };
            let formatted = self.percent_conversion(conversion, &value, &flags, precision)?;
            let width = width.unwrap_or(0);
            let numeric = matches!(conversion, 'd' | 'i' | 'u' | 'f' | 'F' | 'e' | 'E' | 'g' | 'G' | 'x' | 'X' | 'o');
            result.push_str(&if flags.contains('-') {
                pad(&formatted, width, ' ', '<')
            } else if flags.contains('0') && numeric {
                zero_pad(&formatted, width)
            } else {
                pad(&formatted, width, ' ', '>')
            });
        }
        if mapping.is_none() && next < positional.len() && !matches!(values, Value::Dictionary(_)) {
            return Err(PythonError::type_error("not all arguments converted during string formatting"));
        }
        Ok(result)
    }

    fn percent_conversion(&mut self, conversion: char, value: &Value, flags: &str, precision: Option<i64>) -> EvaluationResult<String> {
        let sign = |negative: bool| if negative { "-" } else if flags.contains('+') { "+" } else if flags.contains(' ') { " " } else { "" };
        let number = |value: &Value| -> EvaluationResult<f64> {
            match value {
                Value::Integer(number) => Ok(*number as f64),
                Value::Bool(flag) => Ok(f64::from(u8::from(*flag))),
                Value::Float(number) => Ok(*number),
                other => Err(PythonError::type_error(format!("must be real number, not {}", type_name(other)))),
            }
        };
        Ok(match conversion {
            's' => {
                let text = self.text_of(value);
                match precision {
                    Some(precision) => text.chars().take(precision.max(0) as usize).collect(),
                    None => text,
                }
            }
            'r' | 'a' => repr(value),
            'd' | 'i' | 'u' => {
                let integer = match value {
                    Value::Integer(number) => *number,
                    Value::Bool(flag) => i64::from(*flag),
                    Value::Float(number) => number.trunc() as i64,
                    other => return Err(PythonError::type_error(format!("%{conversion} format: a real number is required, not {}", type_name(other)))),
                };
                format!("{}{}", sign(integer < 0), integer.unsigned_abs())
            }
            'x' | 'X' | 'o' => {
                let integer = match value {
                    Value::Integer(number) => *number,
                    Value::Bool(flag) => i64::from(*flag),
                    other => return Err(PythonError::type_error(format!("%{conversion} format: an integer is required, not {}", type_name(other)))),
                };
                let digits = match conversion {
                    'x' => format!("{:x}", integer.unsigned_abs()),
                    'X' => format!("{:X}", integer.unsigned_abs()),
                    _ => format!("{:o}", integer.unsigned_abs()),
                };
                let prefix = if flags.contains('#') { if conversion == 'o' { "0o".to_string() } else { format!("0{conversion}") } } else { String::new() };
                format!("{}{prefix}{digits}", sign(integer < 0))
            }
            'f' | 'F' | 'e' | 'E' | 'g' | 'G' => {
                let number = number(value)?;
                let body = format_float(number.abs(), conversion, precision.unwrap_or(6).max(0) as usize, flags.contains('#'));
                format!("{}{body}", sign(number.is_sign_negative() && !number.is_nan()))
            }
            'c' => match value {
                Value::Text(character) if character.chars().count() == 1 => character.to_string(),
                Value::Integer(code) => u32::try_from(*code).ok().and_then(char::from_u32).map(String::from).ok_or_else(|| PythonError::new("OverflowError", "%c arg not in range(0x110000)"))?,
                _ => return Err(PythonError::type_error("%c requires an int or a unicode character")),
            },
            other => return Err(PythonError::new("ValueError", format!("unsupported format character '{other}' (0x{:x})", other as u32))),
        })
    }

    /// `format.format(*arguments, **keywords)`.
    pub(super) fn format_text(&mut self, format: &str, arguments: &[Value], keywords: &[(String, Value)]) -> EvaluationResult<String> {
        let characters: Vec<char> = format.chars().collect();
        let mut result = String::new();
        let mut automatic_index = 0;
        let mut index = 0;
        while index < characters.len() {
            let character = characters[index];
            index += 1;
            match character {
                '{' if characters.get(index) == Some(&'{') => {
                    result.push('{');
                    index += 1;
                }
                '}' if characters.get(index) == Some(&'}') => {
                    result.push('}');
                    index += 1;
                }
                '}' => return Err(PythonError::new("ValueError", "Single '}' encountered in format string")),
                '{' => {
                    let mut depth = 1;
                    let start = index;
                    while index < characters.len() && depth > 0 {
                        match characters[index] {
                            '{' => depth += 1,
                            '}' => depth -= 1,
                            _ => {}
                        }
                        index += 1;
                    }
                    if depth > 0 {
                        return Err(PythonError::new("ValueError", "expected '}' before end of string"));
                    }
                    let field: String = characters[start..index - 1].iter().collect();
                    let (field_name, specification) = match field.split_once(':') {
                        Some((name, specification)) => (name.to_string(), specification.to_string()),
                        None => (field, String::new()),
                    };
                    let (field_name, conversion) = match field_name.split_once('!') {
                        Some((name, conversion)) => (name.to_string(), Some(conversion.to_string())),
                        None => (field_name, None),
                    };
                    let value = self.format_field_value(&field_name, arguments, keywords, &mut automatic_index)?;
                    let value = match conversion.as_deref() {
                        Some("r" | "a") => text(repr(&value)),
                        Some("s") => text(self.text_of(&value)),
                        Some(other) => return Err(PythonError::new("ValueError", format!("Unknown conversion specifier {other}"))),
                        None => value,
                    };
                    // Nested fields in the specification (`{:{width}}`).
                    let specification = if specification.contains('{') { self.format_text(&specification, arguments, keywords)? } else { specification };
                    result.push_str(&self.format_value(&value, &specification)?);
                }
                other => result.push(other),
            }
        }
        Ok(result)
    }

    fn format_field_value(&mut self, field_name: &str, arguments: &[Value], keywords: &[(String, Value)], automatic_index: &mut usize) -> EvaluationResult<Value> {
        let split = field_name.find(['.', '[']).unwrap_or(field_name.len());
        let (head, mut rest) = field_name.split_at(split);
        let mut value = if head.is_empty() {
            let value = arguments.get(*automatic_index).cloned().ok_or_else(|| PythonError::new("IndexError", format!("Replacement index {automatic_index} out of range for positional args tuple")))?;
            *automatic_index += 1;
            value
        } else if let Ok(position) = head.parse::<usize>() {
            arguments.get(position).cloned().ok_or_else(|| PythonError::new("IndexError", format!("Replacement index {position} out of range for positional args tuple")))?
        } else {
            keywords.iter().find(|(name, _)| name == head).map(|(_, value)| value.clone()).ok_or_else(|| PythonError::key_error(&text(head)))?
        };
        while !rest.is_empty() {
            if let Some(after_dot) = rest.strip_prefix('.') {
                let end = after_dot.find(['.', '[']).unwrap_or(after_dot.len());
                value = self.get_attribute(&value, &after_dot[..end])?;
                rest = &after_dot[end..];
            } else if let Some(after_bracket) = rest.strip_prefix('[') {
                let end = after_bracket.find(']').ok_or_else(|| PythonError::new("ValueError", "Missing ']' in format string"))?;
                let key_text = &after_bracket[..end];
                let key = key_text.parse::<i64>().map(Value::Integer).unwrap_or_else(|_| text(key_text));
                value = self.get_item(&value, &key)?;
                rest = &after_bracket[end + 1..];
            } else {
                return Err(PythonError::new("ValueError", "Only '.' or '[' may follow ']' in format field specifier"));
            }
        }
        Ok(value)
    }

    /// `format(value, specification)` (the format-spec mini-language).
    fn format_value(&mut self, value: &Value, specification: &str) -> EvaluationResult<String> {
        if let Value::Symbolic(_) = value {
            // `Expression.__format__` ignores the specification and returns `str(self)`.
            return Ok(self.text_of(value));
        }
        if specification.is_empty() {
            return Ok(self.text_of(value));
        }
        let parsed = FormatSpecification::parse(specification).ok_or_else(|| PythonError::new("ValueError", format!("Invalid format specifier '{specification}' for object of type '{}'", type_name(value))))?;
        let (body, is_numeric, negative) = match value {
            Value::Text(content) => {
                if parsed.kind.is_some_and(|kind| kind != 's') {
                    return Err(PythonError::new("ValueError", format!("Unknown format code '{}' for object of type 'str'", parsed.kind.unwrap_or('s'))));
                }
                let content: String = match parsed.precision {
                    Some(precision) => content.chars().take(precision).collect(),
                    None => content.to_string(),
                };
                (content, false, false)
            }
            Value::Integer(_) | Value::Bool(_) | Value::Float(_) => {
                let as_float = matches!(value, Value::Float(_)) || matches!(parsed.kind, Some('f' | 'F' | 'e' | 'E' | 'g' | 'G' | '%'));
                if as_float {
                    let number = match value {
                        Value::Float(number) => *number,
                        Value::Integer(number) => *number as f64,
                        Value::Bool(flag) => f64::from(u8::from(*flag)),
                        _ => unreachable!("matched numbers"),
                    };
                    let magnitude = number.abs();
                    let body = match parsed.kind {
                        Some('%') => format!("{}%", format_float(magnitude * 100.0, 'f', parsed.precision.unwrap_or(6), parsed.alternate)),
                        Some(kind) => format_float(magnitude, kind, parsed.precision.unwrap_or(6), parsed.alternate),
                        None => match parsed.precision {
                            Some(precision) => {
                                let general = format_float(magnitude, 'g', precision.max(1), parsed.alternate);
                                if general.contains(['.', 'e', 'n', 'i']) { general } else { format!("{general}.0") }
                            }
                            None => python_float_text(magnitude),
                        },
                    };
                    (group_thousands(&body, parsed.grouping), true, number.is_sign_negative() && !number.is_nan())
                } else {
                    let integer = match value {
                        Value::Integer(number) => *number,
                        Value::Bool(flag) => i64::from(*flag),
                        _ => unreachable!("matched integers"),
                    };
                    let magnitude = integer.unsigned_abs();
                    let body = match parsed.kind {
                        None | Some('d' | 'n') => group_thousands(&magnitude.to_string(), parsed.grouping),
                        Some('x') => format!("{}{magnitude:x}", if parsed.alternate { "0x" } else { "" }),
                        Some('X') => format!("{}{magnitude:X}", if parsed.alternate { "0X" } else { "" }),
                        Some('o') => format!("{}{magnitude:o}", if parsed.alternate { "0o" } else { "" }),
                        Some('b') => format!("{}{magnitude:b}", if parsed.alternate { "0b" } else { "" }),
                        Some('c') => u32::try_from(integer).ok().and_then(char::from_u32).map(String::from).unwrap_or_default(),
                        Some(other) => return Err(PythonError::new("ValueError", format!("Unknown format code '{other}' for object of type 'int'"))),
                    };
                    (body, true, integer < 0)
                }
            }
            other => {
                let content = self.text_of(other);
                (content, false, false)
            }
        };
        let sign = if !is_numeric {
            ""
        } else if negative {
            "-"
        } else {
            match parsed.sign {
                Some('+') => "+",
                Some(' ') => " ",
                _ => "",
            }
        };
        let width = parsed.width.unwrap_or(0) as i64;
        let alignment = parsed.alignment.unwrap_or(if parsed.zero_padding && is_numeric { '=' } else if is_numeric { '>' } else { '<' });
        let fill = parsed.fill.unwrap_or(if parsed.zero_padding && parsed.alignment.is_none() { '0' } else { ' ' });
        Ok(if alignment == '=' {
            let padding = (width - (sign.chars().count() + body.chars().count()) as i64).max(0) as usize;
            format!("{sign}{}{body}", fill.to_string().repeat(padding))
        } else {
            pad(&format!("{sign}{body}"), width, fill, alignment)
        })
    }
}

/// A parsed format specification `[[fill]align][sign][#][0][width][,|_][.precision][type]`.
#[derive(Debug, Default)]
struct FormatSpecification {
    fill: Option<char>,
    alignment: Option<char>,
    sign: Option<char>,
    alternate: bool,
    zero_padding: bool,
    width: Option<usize>,
    grouping: Option<char>,
    precision: Option<usize>,
    kind: Option<char>,
}

impl FormatSpecification {
    fn parse(specification: &str) -> Option<Self> {
        let characters: Vec<char> = specification.chars().collect();
        let mut parsed = Self::default();
        let mut index = 0;
        let is_alignment = |character: Option<&char>| matches!(character, Some('<' | '>' | '^' | '='));
        if is_alignment(characters.get(1)) {
            parsed.fill = Some(characters[0]);
            parsed.alignment = Some(characters[1]);
            index = 2;
        } else if is_alignment(characters.first()) {
            parsed.alignment = Some(characters[0]);
            index = 1;
        }
        if let Some(sign @ ('+' | '-' | ' ')) = characters.get(index) {
            parsed.sign = Some(*sign);
            index += 1;
        }
        if characters.get(index) == Some(&'#') {
            parsed.alternate = true;
            index += 1;
        }
        if characters.get(index) == Some(&'0') {
            parsed.zero_padding = true;
            index += 1;
        }
        let start = index;
        while characters.get(index).is_some_and(char::is_ascii_digit) {
            index += 1;
        }
        if index > start {
            parsed.width = characters[start..index].iter().collect::<String>().parse().ok();
        }
        if let Some(grouping @ (',' | '_')) = characters.get(index) {
            parsed.grouping = Some(*grouping);
            index += 1;
        }
        if characters.get(index) == Some(&'.') {
            index += 1;
            let start = index;
            while characters.get(index).is_some_and(char::is_ascii_digit) {
                index += 1;
            }
            parsed.precision = Some(characters[start..index].iter().collect::<String>().parse().ok()?);
        }
        if let Some(kind) = characters.get(index) {
            parsed.kind = Some(*kind);
            index += 1;
        }
        (index == characters.len()).then_some(parsed)
    }
}

fn group_thousands(body: &str, grouping: Option<char>) -> String {
    let Some(separator) = grouping else { return body.to_string() };
    let (integer_part, rest) = match body.find(|character: char| !character.is_ascii_digit()) {
        Some(position) => body.split_at(position),
        None => (body, ""),
    };
    let mut grouped = String::new();
    for (index, digit) in integer_part.chars().enumerate() {
        if index > 0 && (integer_part.len() - index) % 3 == 0 {
            grouped.push(separator);
        }
        grouped.push(digit);
    }
    grouped + rest
}

fn zero_pad(formatted: &str, width: i64) -> String {
    let (sign, digits) = match formatted.chars().next() {
        Some(sign @ ('+' | '-' | ' ')) => (sign.to_string(), &formatted[1..]),
        _ => (String::new(), formatted),
    };
    let padding = (width - formatted.chars().count() as i64).max(0) as usize;
    format!("{sign}{}{digits}", "0".repeat(padding))
}

/// A non-negative float in `f` / `e` / `g` style (CPython's `PyOS_double_to_string` for these cases).
fn format_float(magnitude: f64, kind: char, precision: usize, alternate: bool) -> String {
    if magnitude.is_nan() {
        return if kind.is_ascii_uppercase() { "NAN".to_string() } else { "nan".to_string() };
    }
    if magnitude.is_infinite() {
        return if kind.is_ascii_uppercase() { "INF".to_string() } else { "inf".to_string() };
    }
    match kind {
        'f' | 'F' => {
            let text = format!("{magnitude:.precision$}");
            if alternate && precision == 0 { format!("{text}.") } else { text }
        }
        'e' | 'E' => {
            let text = exponent_text(magnitude, precision);
            if kind == 'E' { text.to_uppercase() } else { text }
        }
        _ => {
            let precision = precision.max(1);
            if magnitude == 0.0 {
                return if alternate { format!("0.{}", "0".repeat(precision - 1)) } else { "0".to_string() };
            }
            let scientific = format!("{magnitude:.*e}", precision - 1);
            let exponent: i64 = scientific.split_once('e').and_then(|(_, exponent)| exponent.parse().ok()).unwrap_or(0);
            let text = if exponent < -4 || exponent >= precision as i64 {
                let text = exponent_text(magnitude, precision - 1);
                if alternate {
                    text
                } else {
                    let (mantissa, exponent) = text.split_once('e').expect("exponent form");
                    let mantissa = if mantissa.contains('.') { mantissa.trim_end_matches('0').trim_end_matches('.') } else { mantissa };
                    format!("{mantissa}e{exponent}")
                }
            } else {
                let decimals = (precision as i64 - 1 - exponent).max(0) as usize;
                let text = format!("{magnitude:.decimals$}");
                if alternate || !text.contains('.') { text } else { text.trim_end_matches('0').trim_end_matches('.').to_string() }
            };
            if kind == 'G' { text.to_uppercase() } else { text }
        }
    }
}

/// `d.ddde+XX` with at least two exponent digits (C's `%e`).
fn exponent_text(magnitude: f64, precision: usize) -> String {
    let text = format!("{magnitude:.precision$e}");
    let (mantissa, exponent) = text.split_once('e').expect("Rust exponent format");
    let exponent: i64 = exponent.parse().unwrap_or(0);
    format!("{mantissa}e{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_styles_match_c() {
        assert_eq!(format_float(1.23456, 'f', 2, false), "1.23");
        assert_eq!(format_float(1234.5, 'e', 2, false), "1.23e+03");
        assert_eq!(format_float(0.0001, 'g', 6, false), "0.0001");
        assert_eq!(format_float(0.00001, 'g', 6, false), "1e-05");
        assert_eq!(format_float(100000.0, 'g', 6, false), "100000");
        assert_eq!(format_float(1000000.0, 'g', 6, false), "1e+06");
        assert_eq!(format_float(2.5, 'g', 6, false), "2.5");
    }

    #[test]
    fn text_helpers() {
        assert_eq!(capitalize("hELLO wORLD"), "Hello world");
        assert_eq!(title("hello world"), "Hello World");
        assert_eq!(split_text("  a  b c ", None, -1, false), vec!["a", "b", "c"]);
        assert_eq!(split_text("a,b,c", Some(","), 1, false), vec!["a", "b,c"]);
        assert_eq!(split_text("a,b,c", Some(","), 1, true), vec!["a,b", "c"]);
        assert_eq!(pad("ab", 5, '*', '^'), "**ab*");
        assert_eq!(pad("abc", 6, '*', '^'), "*abc**");
        assert_eq!(group_thousands("1234567", Some(',')), "1,234,567");
    }

    #[test]
    fn specification_parsing() {
        let parsed = FormatSpecification::parse("*>10,.2f").expect("valid");
        assert_eq!((parsed.fill, parsed.alignment, parsed.width, parsed.grouping, parsed.precision, parsed.kind), (Some('*'), Some('>'), Some(10), Some(','), Some(2), Some('f')));
        assert!(FormatSpecification::parse("10q2").is_none());
    }
}
