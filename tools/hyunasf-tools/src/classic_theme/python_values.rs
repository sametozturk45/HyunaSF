//! The Python value semantics the classic theme rules are written in.
//!
//! The uiscript dump (`uiscript-dump`, formerly `dump-uiscript.py`) is JSON in Python's layout, and the original generator
//! (`generate-classic-theme.py`, ported here) printed numbers and values the Python way. The theme files have to
//! stay the same, so this module reproduces exactly the parts of Python the generator's output depends on:
//!
//! * truthiness of a JSON value (`if node.get("outline")`),
//! * `str()` / `repr()` of a JSON value (report keys show unreadable expressions with `repr`),
//! * `round(x, n)`, float `//` and `%` (CPython's `float_floor_div` / `float_rem`),
//! * `fnmatch.fnmatch` for `--include`.
//!
//! Every number is an `f64`: the dump's integers are small, so integer and float arithmetic give the same values,
//! and the output never shows the difference (whole numbers are always printed without a fraction).

use serde_json::Value;

/// The number of a JSON value (`is_number` of the original: booleans are not numbers), or `None`.
pub fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        _ => None,
    }
}

/// The number under `key` of a JSON object, or `None` (missing key, not an object, not a number).
pub fn number_at(node: &Value, key: &str) -> Option<f64> {
    node.get(key).and_then(number_of)
}

/// The non-empty string under `key` (`isinstance(node.get(key), str) and node[key]`).
pub fn non_empty_text_at<'a>(node: &'a Value, key: &str) -> Option<&'a str> {
    node.get(key).and_then(Value::as_str).filter(|text| !text.is_empty())
}

/// Python truthiness: `None`, `False`, `0`, `""`, `[]` and `{}` are false.
pub fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|value| value != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(entries) => !entries.is_empty(),
    }
}

/// Truthiness of `node.get(key)` (a missing key is false).
pub fn is_truthy_at(node: &Value, key: &str) -> bool {
    node.get(key).is_some_and(is_truthy)
}

/// The object elements of the list under `key` (`for child in node.get(key, []) or []: if isinstance(child, dict)`).
pub fn objects_at<'a>(node: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    node.get(key).and_then(Value::as_array).into_iter().flatten().filter(|item| item.is_object())
}

/// Python's `round(value, digits)`: correctly rounded, ties to even on the exact binary value. Rust's fixed precision
/// formatting rounds the same way, so the round trip through text is exact.
pub fn python_round(value: f64, digits: usize) -> f64 {
    if !value.is_finite() {
        return value;
    }
    format!("{value:.digits$}").parse().unwrap_or(value)
}

/// Python's float `a // b` (CPython `float_floor_div`); `None` for a zero divisor (`ZeroDivisionError`).
pub fn python_floor_divide(dividend: f64, divisor: f64) -> Option<f64> {
    if divisor == 0.0 {
        return None;
    }
    let remainder = dividend % divisor;
    let mut quotient = (dividend - remainder) / divisor;
    if remainder != 0.0 && ((divisor < 0.0) != (remainder < 0.0)) {
        quotient -= 1.0;
    }
    if quotient != 0.0 {
        let mut floored = quotient.floor();
        if quotient - floored > 0.5 {
            floored += 1.0;
        }
        Some(floored)
    } else {
        Some(0.0_f64.copysign(dividend / divisor))
    }
}

/// Python's float `a % b` (CPython `float_rem`: the result has the divisor's sign); `None` for a zero divisor.
pub fn python_remainder(dividend: f64, divisor: f64) -> Option<f64> {
    if divisor == 0.0 {
        return None;
    }
    let remainder = dividend % divisor;
    if remainder != 0.0 {
        Some(if (divisor < 0.0) != (remainder < 0.0) { remainder + divisor } else { remainder })
    } else {
        Some(0.0_f64.copysign(divisor))
    }
}

/// Python's `repr(float)`: the shortest text that reads back the same, fixed notation between `1e-4` and `1e16`,
/// otherwise `1e-05` / `1.5e+16`, and always with a fraction or an exponent (`3.0`).
pub fn python_float_text(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0.0" } else { "0.0" }.to_string();
    }
    let scientific = format!("{value:e}");
    let (mantissa, exponent_text) = scientific.split_once('e').expect("`{:e}` always has an exponent");
    let exponent: i32 = exponent_text.parse().expect("`{:e}` exponent is a number");
    if (-4..16).contains(&exponent) {
        let fixed = format!("{value}");
        if fixed.contains('.') { fixed } else { fixed + ".0" }
    } else {
        format!("{mantissa}e{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs())
    }
}

/// Python's `str()` of a JSON number: integers as digits, floats as [`python_float_text`].
fn python_number_text(number: &serde_json::Number) -> String {
    if number.is_f64() { python_float_text(number.as_f64().unwrap_or(f64::NAN)) } else { number.to_string() }
}

/// Python's `repr()` of a string: single quotes unless the text has a single quote and no double quote.
pub fn python_string_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') { '"' } else { '\'' };
    let mut result = String::with_capacity(text.len() + 2);
    result.push(quote);
    for character in text.chars() {
        match character {
            '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            _ if character == quote => {
                result.push('\\');
                result.push(character);
            }
            _ if (character as u32) < 0x20 || (0x7f..=0xa0).contains(&(character as u32)) || character == '\u{ad}' => {
                result.push_str(&format!("\\x{:02x}", character as u32));
            }
            _ => result.push(character),
        }
    }
    result.push(quote);
    result
}

/// Python's `repr()` of a JSON value (`None`, `True`, `'text'`, `[1, 2]`, `{'key': 1}`).
pub fn python_repr(value: &Value) -> String {
    match value {
        Value::String(text) => python_string_repr(text),
        Value::Array(items) => format!("[{}]", items.iter().map(python_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(entries) => format!(
            "{{{}}}",
            entries.iter().map(|(key, item)| format!("{}: {}", python_string_repr(key), python_repr(item))).collect::<Vec<_>>().join(", ")
        ),
        _ => python_str(value),
    }
}

/// Python's `str()` of a JSON value: a string as is, everything else as its `repr`.
pub fn python_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(flag) => if *flag { "True" } else { "False" }.to_string(),
        Value::Number(number) => python_number_text(number),
        Value::String(text) => text.clone(),
        Value::Array(_) | Value::Object(_) => python_repr(value),
    }
}

/// Python's `str()` of `node.get(key)` (`None` for a missing key).
pub fn python_str_at(node: &Value, key: &str) -> String {
    node.get(key).map_or_else(|| "None".to_string(), python_str)
}

/// Python's `str.split()` + `" ".join(...)`: runs of whitespace become one space, no space at either end.
pub fn collapse_whitespace(text: &str) -> String {
    let is_python_space = |character: char| character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character);
    text.split(is_python_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `fnmatch.fnmatch` (POSIX: case sensitive): `*`, `?`, `[abc]`, `[!abc]`, `[a-z]`.
pub fn wildcard_matches(name: &str, pattern: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    let pattern: Vec<char> = pattern.chars().collect();
    matches_from(&name, &pattern)
}

fn matches_from(name: &[char], pattern: &[char]) -> bool {
    let Some((&first, rest)) = pattern.split_first() else {
        return name.is_empty();
    };
    match first {
        '*' => (0..=name.len()).any(|skipped| matches_from(&name[skipped..], rest)),
        '?' => !name.is_empty() && matches_from(&name[1..], rest),
        '[' => match character_class(rest) {
            Some((members, negated, after)) => {
                name.first().is_some_and(|&character| members(character) != negated) && matches_from(&name[1..], after)
            }
            // An unclosed `[` is a plain character.
            None => name.first() == Some(&'[') && matches_from(&name[1..], rest),
        },
        _ => name.first() == Some(&first) && matches_from(&name[1..], rest),
    }
}

/// Parses `abc]` / `!a-z]` after a `[`: the membership test, whether it is negated and the pattern after `]`.
#[allow(clippy::type_complexity)]
fn character_class(pattern: &[char]) -> Option<(Box<dyn Fn(char) -> bool + '_>, bool, &[char])> {
    let (negated, body) = match pattern.first() {
        Some('!') => (true, &pattern[1..]),
        _ => (false, pattern),
    };
    // A `]` right after `[` or `[!` is a member, not the end.
    let search_start = usize::from(body.first() == Some(&']'));
    let close = search_start + body[search_start..].iter().position(|character| *character == ']')?;
    let members = &body[..close];
    let test = move |character: char| {
        let mut index = 0;
        while index < members.len() {
            if index + 2 < members.len() && members[index + 1] == '-' {
                if members[index] <= character && character <= members[index + 2] {
                    return true;
                }
                index += 3;
            } else {
                if members[index] == character {
                    return true;
                }
                index += 1;
            }
        }
        false
    };
    Some((Box::new(test), negated, &body[close + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rounding_matches_python() {
        assert_eq!(python_round(0.125, 2), 0.12);
        assert_eq!(python_round(2.5, 0), 2.0);
        assert_eq!(python_round(1.00005, 4), 1.0001);
        assert_eq!(python_round(33.333333333, 4), 33.3333);
    }

    #[test]
    fn floor_division_and_remainder_follow_the_divisor_sign() {
        assert_eq!(python_floor_divide(7.0, 2.0), Some(3.0));
        assert_eq!(python_floor_divide(-7.0, 2.0), Some(-4.0));
        assert_eq!(python_floor_divide(56000.0, 768.0), Some(72.0));
        assert_eq!(python_floor_divide(1.0, 0.0), None);
        assert_eq!(python_remainder(-7.0, 2.0), Some(1.0));
        assert_eq!(python_remainder(7.0, -2.0), Some(-1.0));
    }

    #[test]
    fn float_text_matches_python_repr() {
        assert_eq!(python_float_text(3.0), "3.0");
        assert_eq!(python_float_text(0.5), "0.5");
        assert_eq!(python_float_text(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(python_float_text(1e-5), "1e-05");
        assert_eq!(python_float_text(0.0001), "0.0001");
        assert_eq!(python_float_text(1.5e16), "1.5e+16");
    }

    #[test]
    fn repr_and_str_match_python() {
        assert_eq!(python_repr(&json!(null)), "None");
        assert_eq!(python_repr(&json!("a'b")), "\"a'b\"");
        assert_eq!(python_repr(&json!("ab")), "'ab'");
        assert_eq!(python_repr(&json!([1, 2.5, true])), "[1, 2.5, True]");
        assert_eq!(python_repr(&json!({"a": 1})), "{'a': 1}");
        assert_eq!(python_str(&json!("ab")), "ab");
        assert_eq!(python_str(&json!(2.0)), "2.0");
    }

    #[test]
    fn truthiness_matches_python() {
        for value in [json!(null), json!(false), json!(0), json!(0.0), json!(""), json!([]), json!({})] {
            assert!(!is_truthy(&value), "{value}");
        }
        for value in [json!(true), json!(1), json!("x"), json!([0]), json!({"a": 0})] {
            assert!(is_truthy(&value), "{value}");
        }
    }

    #[test]
    fn whitespace_collapses_like_split_join() {
        assert_eq!(collapse_whitespace("  a\n b\r\n\tc  "), "a b c");
    }

    #[test]
    fn wildcards_match_like_fnmatch() {
        assert!(wildcard_matches("inventorywindow", "inventory*"));
        assert!(wildcard_matches("inventory", "inventory*"));
        assert!(!wildcard_matches("Inventory", "inventory*"));
        assert!(wildcard_matches("a1", "a?"));
        assert!(wildcard_matches("b", "[abc]"));
        assert!(!wildcard_matches("b", "[!abc]"));
        assert!(wildcard_matches("q", "[a-z]"));
        assert!(wildcard_matches("[x", "[x"));
    }
}
