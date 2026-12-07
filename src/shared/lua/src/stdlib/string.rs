//! The `string` library.

use std::rc::Rc;

use super::pattern::{Capture, Matcher};
use super::{Arguments, one};
use crate::error::LuaError;
use crate::format::{format_exponent, format_general};
use crate::interpreter::Lua;
use crate::value::*;

pub(super) fn open(lua: &Lua) {
    let library = lua.library_table("string");
    let register = |name: &str, function: Value| library.borrow_mut().set(Value::string(name), function);

    register("len", lua.native_values("len", |_, arguments| one(Value::Number(Arguments::new("len", &arguments).string(0)?.len() as f64))));
    register("sub", lua.native_values("sub", |_, arguments| {
        let args = Arguments::new("sub", &arguments);
        let text = args.string(0)?;
        let (start, end) = (args.integer(1)?, args.optional_integer(2, -1)?);
        let (start, end) = slice_bounds(start, end, text.len());
        one(Value::string(if start <= end { &text[start - 1..end] } else { &[][..] }))
    }));
    register("upper", lua.native_values("upper", |_, arguments| one(Value::string(Arguments::new("upper", &arguments).string(0)?.to_ascii_uppercase()))));
    register("lower", lua.native_values("lower", |_, arguments| one(Value::string(Arguments::new("lower", &arguments).string(0)?.to_ascii_lowercase()))));
    register("reverse", lua.native_values("reverse", |_, arguments| {
        let mut text = Arguments::new("reverse", &arguments).string(0)?.to_vec();
        text.reverse();
        one(Value::string(text))
    }));
    register("rep", lua.native_values("rep", |_, arguments| {
        let args = Arguments::new("rep", &arguments);
        let (text, count) = (args.string(0)?, args.integer(1)?.max(0) as usize);
        if text.len().saturating_mul(count) > 100_000_000 {
            return Err(LuaError::runtime("resulting string too large"));
        }
        one(Value::string(text.repeat(count)))
    }));
    register("byte", lua.native_values("byte", |_, arguments| {
        let args = Arguments::new("byte", &arguments);
        let text = args.string(0)?;
        let start = args.optional_integer(1, 1)?;
        let (start, end) = slice_bounds(start, args.optional_integer(2, start)?, text.len());
        Ok(if start <= end { text[start - 1..end].iter().map(|byte| Value::Number(f64::from(*byte))).collect() } else { Vec::new() })
    }));
    register("char", lua.native_values("char", |_, arguments| {
        let args = Arguments::new("char", &arguments);
        let mut bytes = Vec::with_capacity(arguments.len());
        for index in 0..arguments.len() {
            let code = args.integer(index)?;
            if !(0..=255).contains(&code) {
                return Err(args.invalid(index, "invalid value"));
            }
            bytes.push(code as u8);
        }
        one(Value::string(bytes))
    }));
    register("format", lua.native_async("format", |lua, arguments| Box::pin(async move { one(Value::string(format(lua, &arguments).await?)) })));
    register("find", lua.native_values("find", |_, arguments| find_or_match("find", &arguments, true)));
    register("match", lua.native_values("match", |_, arguments| find_or_match("match", &arguments, false)));
    register("gmatch", lua.native_values("gmatch", |lua, arguments| {
        let args = Arguments::new("gmatch", &arguments);
        let (text, pattern) = (args.string(0)?, args.string(1)?);
        let position = std::cell::Cell::new(0usize);
        one(lua.native_values("gmatch_iterator", move |_, _| {
            let mut matcher = Matcher::new(&text, &pattern);
            while position.get() <= text.len() {
                let start = position.get();
                match matcher.match_at(start, 0).map_err(LuaError::runtime)? {
                    Some(end) => {
                        // An empty match must still move on.
                        position.set(if end == start { end + 1 } else { end });
                        return captures_to_values(&text, &matcher, Some((start, end)));
                    }
                    None => position.set(start + 1),
                }
            }
            one(Value::Nil)
        }))
    }));
    register("gsub", lua.native_async("gsub", |lua, arguments| Box::pin(async move { gsub(lua, &arguments).await })));

    // Strings get their methods: `("x"):upper()`.
    let metatable = Value::new_table();
    if let Value::Table(metatable) = &metatable {
        metatable.borrow_mut().set(Value::string("__index"), Value::Table(Rc::clone(&library)));
        lua.set_string_metatable(Rc::clone(metatable));
    }
}

/// Lua's 1 based, negative-from-the-end indices clamped to `1..=length`; the result may have `start > end` (empty).
fn slice_bounds(start: i64, end: i64, length: usize) -> (usize, usize) {
    let length = length as i64;
    let start = if start < 0 { (length + start + 1).max(1) } else { start.max(1) };
    let end = if end < 0 { length + end + 1 } else { end.min(length) };
    (start as usize, end.max(0) as usize)
}

fn captures_to_values(text: &[u8], matcher: &Matcher, whole: Option<(usize, usize)>) -> Result<Vec<Value>, LuaError> {
    Ok(matcher
        .captures(whole)
        .map_err(LuaError::runtime)?
        .into_iter()
        .map(|capture| match capture {
            Capture::Range { start, end } => Value::string(&text[start..end]),
            Capture::Position(position) => Value::Number((position + 1) as f64),
        })
        .collect())
}

fn is_plain(pattern: &[u8]) -> bool {
    !pattern.iter().any(|byte| b"^$*+?.([%-".contains(byte))
}

fn find_or_match(name: &str, arguments: &[Value], is_find: bool) -> Result<Vec<Value>, LuaError> {
    let args = Arguments::new(name, arguments);
    let (text, pattern) = (args.string(0)?, args.string(1)?);
    let init = args.optional_integer(2, 1)?;
    let mut start = if init < 0 { (text.len() as i64 + init).max(0) } else { (init - 1).max(0) } as usize;
    if start > text.len() {
        return one(Value::Nil);
    }
    // Plain search (also automatic for patterns without special characters).
    if is_find && (args.value(3).is_truthy() || is_plain(&pattern)) {
        return Ok(match find_bytes(&text[start..], &pattern) {
            Some(offset) => vec![Value::Number((start + offset + 1) as f64), Value::Number((start + offset + pattern.len()) as f64)],
            None => vec![Value::Nil],
        });
    }
    let anchored = pattern.first() == Some(&b'^');
    let pattern_start = usize::from(anchored);
    let mut matcher = Matcher::new(&text, &pattern);
    loop {
        if let Some(end) = matcher.match_at(start, pattern_start).map_err(LuaError::runtime)? {
            if is_find {
                let mut results = vec![Value::Number((start + 1) as f64), Value::Number(end as f64)];
                if matcher.capture_count() > 0 {
                    results.extend(captures_to_values(&text, &matcher, None)?);
                }
                return Ok(results);
            }
            return captures_to_values(&text, &matcher, Some((start, end)));
        }
        start += 1;
        if anchored || start > text.len() {
            return one(Value::Nil);
        }
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack.windows(needle.len()).position(|window| window == needle)
}

async fn gsub(lua: &Lua, arguments: &[Value]) -> Result<Vec<Value>, LuaError> {
    let args = Arguments::new("gsub", arguments);
    let (text, pattern) = (args.string(0)?, args.string(1)?);
    let replacement = args.any(2)?.clone();
    if !matches!(replacement, Value::Str(_) | Value::Number(_) | Value::Table(_) | Value::Function(_) | Value::Native(_)) {
        return Err(args.invalid(2, "string/function/table expected"));
    }
    let max_replacements = if args.is_none_or_nil(3) { usize::MAX } else { args.integer(3)?.max(0) as usize };
    let anchored = pattern.first() == Some(&b'^');
    let pattern_start = usize::from(anchored);
    let mut matcher = Matcher::new(&text, &pattern);
    let mut result = Vec::with_capacity(text.len());
    let (mut position, mut count) = (0usize, 0usize);
    while count < max_replacements {
        let end = matcher.match_at(position, pattern_start).map_err(LuaError::runtime)?;
        if let Some(end) = end {
            count += 1;
            let captures = captures_to_values(&text, &matcher, Some((position, end)))?;
            let replaced = match &replacement {
                Value::Str(_) | Value::Number(_) => {
                    let template = replacement.to_text().expect("strings and numbers have text");
                    Some(expand_template(&template, &text, &captures, (position, end))?)
                }
                Value::Table(table) => {
                    let value = lua.index_value(&Value::Table(Rc::clone(table)), &captures[0]).await?;
                    value_to_replacement(&value)?
                }
                function => {
                    let value = lua.call_value(function, captures).await?.into_iter().next().unwrap_or(Value::Nil);
                    value_to_replacement(&value)?
                }
            };
            match replaced {
                Some(bytes) => result.extend_from_slice(&bytes),
                None => result.extend_from_slice(&text[position..end]),
            }
        }
        match end {
            Some(end) if end > position => position = end,
            // No match, or an empty match: copy one character and go on.
            _ => {
                if position < text.len() {
                    result.push(text[position]);
                    position += 1;
                } else {
                    break;
                }
            }
        }
        if anchored {
            break;
        }
    }
    if position < text.len() {
        result.extend_from_slice(&text[position..]);
    }
    Ok(vec![Value::string(result), Value::Number(count as f64)])
}

/// `false` and `nil` keep the original text; strings and numbers replace it.
fn value_to_replacement(value: &Value) -> Result<Option<Vec<u8>>, LuaError> {
    match value {
        Value::Nil | Value::Bool(false) => Ok(None),
        other => other.to_text().map(|text| Some(text.to_vec())).ok_or_else(|| LuaError::runtime(format!("invalid replacement value (a {})", other.type_name()))),
    }
}

/// Replacement string: `%0` the whole match, `%1`..`%9` captures, `%%` a percent sign.
fn expand_template(template: &[u8], text: &[u8], captures: &[Value], whole: (usize, usize)) -> Result<Vec<u8>, LuaError> {
    let mut result = Vec::new();
    let mut index = 0;
    while index < template.len() {
        if template[index] != b'%' {
            result.push(template[index]);
            index += 1;
            continue;
        }
        index += 1;
        match template.get(index) {
            Some(b'0') => result.extend_from_slice(&text[whole.0..whole.1]),
            Some(digit @ b'1'..=b'9') => {
                let capture = captures.get(usize::from(digit - b'1')).ok_or_else(|| LuaError::runtime("invalid capture index in replacement string"))?;
                result.extend_from_slice(&capture.to_text().unwrap_or_else(|| Rc::from(&b""[..])));
            }
            Some(b'%') => result.push(b'%'),
            _ => return Err(LuaError::runtime("invalid use of '%' in replacement string")),
        }
        index += 1;
    }
    Ok(result)
}

/// `string.format`.
async fn format(lua: &Lua, arguments: &[Value]) -> Result<Vec<u8>, LuaError> {
    let args = Arguments::new("format", arguments);
    let template = args.string(0)?;
    let mut output = Vec::new();
    let mut argument = 0;
    let mut index = 0;
    while index < template.len() {
        let byte = template[index];
        index += 1;
        if byte != b'%' {
            output.push(byte);
            continue;
        }
        if template.get(index) == Some(&b'%') {
            output.push(b'%');
            index += 1;
            continue;
        }
        // Flags, width, precision.
        let mut flags = Flags::default();
        while let Some(&flag) = template.get(index) {
            match flag {
                b'-' => flags.left = true,
                b'+' => flags.plus = true,
                b' ' => flags.space = true,
                b'#' => flags.alternate = true,
                b'0' => flags.zero = true,
                _ => break,
            }
            index += 1;
        }
        flags.width = read_digits(&template, &mut index);
        if template.get(index) == Some(&b'.') {
            index += 1;
            flags.precision = Some(read_digits(&template, &mut index).unwrap_or(0));
        }
        let Some(&conversion) = template.get(index) else { return Err(LuaError::runtime("invalid option to 'format'")) };
        index += 1;
        argument += 1;
        let formatted: Vec<u8> = match conversion {
            b'd' | b'i' => {
                let number = args.number(argument)?;
                flags.pad_number(format!("{}", number as i64), number < 0.0, true).into_bytes()
            }
            b'u' => flags.pad_number(format!("{}", args.number(argument)? as i64 as u64), false, true).into_bytes(),
            b'o' => flags.pad_number(format!("{:o}", args.number(argument)? as i64), false, true).into_bytes(),
            b'x' => flags.pad_number(format!("{}{:x}", if flags.alternate { "0x" } else { "" }, args.number(argument)? as i64), false, true).into_bytes(),
            b'X' => flags.pad_number(format!("{}{:X}", if flags.alternate { "0X" } else { "" }, args.number(argument)? as i64), false, true).into_bytes(),
            b'c' => flags.pad_text(&[args.integer(argument)? as u8]),
            b'e' | b'E' | b'f' | b'g' | b'G' => {
                let number = args.number(argument)?;
                let precision = flags.precision.unwrap_or(6);
                let text = match conversion {
                    b'f' => format!("{number:.precision$}"),
                    b'e' | b'E' => format_exponent(number, precision, conversion == b'E'),
                    _ => {
                        let text = format_general(number, precision, flags.alternate);
                        if conversion == b'G' { text.to_uppercase() } else { text }
                    }
                };
                flags.pad_number(text, number < 0.0 || (number == 0.0 && number.is_sign_negative()), false).into_bytes()
            }
            b's' => {
                let value = args.any(argument)?.clone();
                let mut text = lua.to_display_text(&value).await?.to_vec();
                if let Some(precision) = flags.precision {
                    text.truncate(precision);
                }
                flags.pad_text(&text)
            }
            b'q' => {
                let text = args.string(argument)?;
                let mut quoted = vec![b'"'];
                for &character in text.iter() {
                    match character {
                        b'"' | b'\\' | b'\n' => quoted.extend_from_slice(&[b'\\', character]),
                        b'\r' => quoted.extend_from_slice(b"\\r"),
                        0 => quoted.extend_from_slice(b"\\000"),
                        other => quoted.push(other),
                    }
                }
                quoted.push(b'"');
                quoted
            }
            other => return Err(LuaError::runtime(format!("invalid option '%{}' to 'format'", other as char))),
        };
        output.extend_from_slice(&formatted);
    }
    Ok(output)
}

fn read_digits(template: &[u8], index: &mut usize) -> Option<usize> {
    let start = *index;
    while template.get(*index).is_some_and(u8::is_ascii_digit) {
        *index += 1;
    }
    std::str::from_utf8(&template[start..*index]).ok().and_then(|digits| digits.parse().ok())
}

#[derive(Default)]
struct Flags {
    left: bool,
    plus: bool,
    space: bool,
    alternate: bool,
    zero: bool,
    width: Option<usize>,
    precision: Option<usize>,
}

impl Flags {
    /// Sign, zero padding and width of a number that is already converted. `integer` applies the precision as the
    /// minimum number of digits (`%.3d`).
    fn pad_number(&self, mut text: String, negative: bool, integer: bool) -> String {
        if integer
            && let Some(precision) = self.precision {
                let digits = text.trim_start_matches('-');
                if digits.len() < precision {
                    text = format!("{}{}{}", if negative { "-" } else { "" }, "0".repeat(precision - digits.len()), digits);
                }
            }
        if !negative {
            if self.plus {
                text.insert(0, '+');
            } else if self.space {
                text.insert(0, ' ');
            }
        }
        let width = self.width.unwrap_or(0);
        if text.len() >= width {
            return text;
        }
        let padding = width - text.len();
        if self.left {
            text + &" ".repeat(padding)
        } else if self.zero && !(integer && self.precision.is_some()) {
            // Zeros go between the sign and the digits.
            let sign_length = usize::from(text.starts_with(['+', '-', ' ']));
            format!("{}{}{}", &text[..sign_length], "0".repeat(padding), &text[sign_length..])
        } else {
            " ".repeat(padding) + &text
        }
    }

    fn pad_text(&self, text: &[u8]) -> Vec<u8> {
        let width = self.width.unwrap_or(0);
        if text.len() >= width {
            return text.to_vec();
        }
        let padding = vec![b' '; width - text.len()];
        if self.left { [text, &padding].concat() } else { [&padding[..], text].concat() }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/lua/stdlib/string.rs"]
mod tests;
