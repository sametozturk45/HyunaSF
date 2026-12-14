//! JSON values written exactly like Python's `json.dump(data, file, ensure_ascii=False, indent=1)`.
//!
//! The dump files were written by Python; keeping the same text (key order, one space indentation, `", "` / `": "`
//! separators, float `repr`, non-ASCII characters as they are) keeps them comparable byte by byte with the old
//! output and keeps diffs of regenerated dumps small.

use std::fmt::Write as _;

use crate::classic_theme::python_values::python_float_text;

/// An ordered JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Integer(i64),
    Float(f64),
    Text(String),
    Array(Vec<JsonValue>),
    /// Keys in insertion order.
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    pub fn object<'a>(entries: impl IntoIterator<Item = (&'a str, JsonValue)>) -> Self {
        Self::Object(entries.into_iter().map(|(key, value)| (key.to_string(), value)).collect())
    }

    pub fn optional_text(value: Option<&str>) -> Self {
        value.map_or(Self::Null, Self::text)
    }

    /// Sets `key` (an existing key keeps its position, like a Python dictionary).
    pub fn insert(&mut self, key: &str, value: JsonValue) {
        if let Self::Object(entries) = self {
            match entries.iter_mut().find(|(existing, _)| existing == key) {
                Some((_, existing)) => *existing = value,
                None => entries.push((key.to_string(), value)),
            }
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            Self::Object(entries) => entries.iter().find(|(existing, _)| existing == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The text written by `json.dump(..., ensure_ascii=False, indent=1)` (without the final newline).
    pub fn to_python_json(&self) -> String {
        let mut output = String::new();
        self.write(&mut output, 0);
        output
    }

    fn write(&self, output: &mut String, depth: usize) {
        match self {
            Self::Null => output.push_str("null"),
            Self::Bool(flag) => output.push_str(if *flag { "true" } else { "false" }),
            Self::Integer(number) => {
                let _ = write!(output, "{number}");
            }
            Self::Float(number) => output.push_str(&match python_float_text(*number).as_str() {
                "inf" => "Infinity".to_string(),
                "-inf" => "-Infinity".to_string(),
                "nan" => "NaN".to_string(),
                other => other.to_string(),
            }),
            Self::Text(text) => write_string(output, text),
            Self::Array(elements) => {
                if elements.is_empty() {
                    output.push_str("[]");
                    return;
                }
                output.push('[');
                for (index, element) in elements.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    newline(output, depth + 1);
                    element.write(output, depth + 1);
                }
                newline(output, depth);
                output.push(']');
            }
            Self::Object(entries) => {
                if entries.is_empty() {
                    output.push_str("{}");
                    return;
                }
                output.push('{');
                for (index, (key, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    newline(output, depth + 1);
                    write_string(output, key);
                    output.push_str(": ");
                    value.write(output, depth + 1);
                }
                newline(output, depth);
                output.push('}');
            }
        }
    }
}

fn newline(output: &mut String, depth: usize) {
    output.push('\n');
    output.extend(std::iter::repeat_n(' ', depth));
}

/// A JSON string with Python's escapes (`ensure_ascii=False`: only `"`, `\` and control characters are escaped).
fn write_string(output: &mut String, text: &str) {
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\x08' => output.push_str("\\b"),
            '\x0c' => output.push_str("\\f"),
            control if u32::from(control) < 0x20 => {
                let _ = write!(output, "\\u{:04x}", u32::from(control));
            }
            other => output.push(other),
        }
    }
    output.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_matches_python() {
        let value = JsonValue::object([
            ("a", JsonValue::Integer(1)),
            ("b", JsonValue::Array(vec![JsonValue::Float(0.5), JsonValue::Null, JsonValue::text("ü\"\n\x01")])),
            ("c", JsonValue::Object(Vec::new())),
            ("d", JsonValue::Array(Vec::new())),
            ("e", JsonValue::Float(1e-05)),
        ]);
        assert_eq!(value.to_python_json(), "{\n \"a\": 1,\n \"b\": [\n  0.5,\n  null,\n  \"ü\\\"\\n\\u0001\"\n ],\n \"c\": {},\n \"d\": [],\n \"e\": 1e-05\n}");
    }
}
