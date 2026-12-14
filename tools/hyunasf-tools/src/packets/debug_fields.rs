//! Splits the one-line `Debug` text of a generated packet struct into its top-level fields.
//!
//! The generated packet types (`hyunasf-protocol`) carry no reflection, but all of them derive `Debug`, which prints
//! `TypeName { field: value, other: [1, 2], name: "text" }`. This module cuts that text at the commas of the outermost
//! braces, respecting nested brackets / braces / parentheses and string literals, so `packet-dump` can show one field
//! per row (and as a JSON object) without a hand-written printer per packet. Nested structs stay as their compact
//! `Debug` text. Pure logic.

/// One top-level field: its Rust name and the `Debug` text of its value.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DebugField {
    pub name: String,
    pub value: String,
}

/// Splits `text` (as printed by `format!("{value:?}")` for a struct with named fields). Returns `None` when the text
/// is not of that shape (a tuple struct, a unit struct, an unbalanced string).
pub fn split_debug_fields(text: &str) -> Option<Vec<DebugField>> {
    let open = text.find('{')?;
    let body = text[open + 1..].trim_end().strip_suffix('}')?;
    let mut fields = Vec::new();
    for part in split_top_level(body)? {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (name, value) = part.split_once(':')?;
        fields.push(DebugField { name: name.trim().to_string(), value: value.trim().to_string() });
    }
    Some(fields)
}

/// Splits at commas that are not inside brackets or string / character literals.
fn split_top_level(body: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut start = 0;
    for (index, character) in body.char_indices() {
        if in_string {
            match (escaped, character) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match character {
            '"' => in_string = true,
            '{' | '[' | '(' => depth += 1,
            '}' | ']' | ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                parts.push(&body[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    if in_string || depth != 0 {
        return None;
    }
    parts.push(&body[start..]);
    Some(parts)
}

/// Shortens a long value for the text table (`[0, 0, 0, …] (256 öğe)` style): keeps the first `maximum_characters`
/// characters and tells how much was cut. JSON output keeps the full value.
pub fn shorten_value(value: &str, maximum_characters: usize) -> String {
    let length = value.chars().count();
    if length <= maximum_characters {
        return value.to_string();
    }
    let kept: String = value.chars().take(maximum_characters).collect();
    format!("{kept}… ({length} karakter)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Inner {
        #[allow(dead_code)]
        x: i32,
    }

    #[derive(Debug)]
    struct Sample {
        #[allow(dead_code)]
        header: u8,
        #[allow(dead_code)]
        name: &'static str,
        #[allow(dead_code)]
        values: [u16; 3],
        #[allow(dead_code)]
        inner: Inner,
    }

    #[test]
    fn splits_a_real_debug_text() {
        let text = format!("{:?}", Sample { header: 7, name: "a, \"b\" {c}", values: [1, 2, 3], inner: Inner { x: -1 } });
        let fields = split_debug_fields(&text).unwrap();
        let names: Vec<&str> = fields.iter().map(|field| field.name.as_str()).collect();
        assert_eq!(names, ["header", "name", "values", "inner"]);
        assert_eq!(fields[1].value, "\"a, \\\"b\\\" {c}\"");
        assert_eq!(fields[2].value, "[1, 2, 3]");
        assert_eq!(fields[3].value, "Inner { x: -1 }");
    }

    #[test]
    fn rejects_other_shapes() {
        assert_eq!(split_debug_fields("Tuple(1, 2)"), None);
        assert_eq!(split_debug_fields("Broken { a: \"x }"), None);
        assert_eq!(split_debug_fields("Empty {  }"), Some(Vec::new()));
    }

    #[test]
    fn shortens_long_values_only() {
        assert_eq!(shorten_value("abc", 5), "abc");
        assert_eq!(shorten_value("abcdefgh", 3), "abc… (8 karakter)");
    }
}
