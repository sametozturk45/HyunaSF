//! Reads JSON text (RFC 8259). The original came with `nlohmann::json` for the few data files of this kind
//! (`dungeon_info.json`); those are read once at start, so a small reader is enough and the service needs no library.

use std::iter::Peekable;
use std::str::CharIndices;

use thiserror::Error;

/// Values nested deeper than this are refused instead of using up the stack.
const DEEPEST_NESTING: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{what} at byte {position}")]
pub struct JsonError {
    pub what: &'static str,
    /// Where in the text, in bytes from its start.
    pub position: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Boolean(bool),
    Number(f64),
    Text(String),
    List(Vec<JsonValue>),
    /// The members in the order of the text.
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn parse(text: &str) -> Result<Self, JsonError> {
        let mut reader = Reader { text, rest: text.char_indices().peekable() };
        let value = reader.value(0)?;
        reader.skip_whitespace();
        match reader.rest.peek() {
            None => Ok(value),
            Some(_) => Err(reader.error("something follows the value")),
        }
    }

    /// The member of an object; `None` when there is none or this is no object. Of several with the name the last counts.
    pub fn member(&self, name: &str) -> Option<&JsonValue> {
        self.as_object()?.iter().rev().find(|(member, _)| member == name).map(|(_, value)| value)
    }

    pub fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        if let Self::Object(members) = self { Some(members) } else { None }
    }

    pub fn as_list(&self) -> Option<&[JsonValue]> {
        if let Self::List(values) = self { Some(values) } else { None }
    }

    pub fn as_text(&self) -> Option<&str> {
        if let Self::Text(text) = self { Some(text) } else { None }
    }

    pub fn as_boolean(&self) -> Option<bool> {
        if let Self::Boolean(value) = self { Some(*value) } else { None }
    }

    /// A whole number that fits; everything else is `None` instead of being cut to size.
    pub fn as_whole_number(&self) -> Option<i32> {
        match self {
            Self::Number(number) if number.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(number) => Some(*number as i32),
            _ => None,
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    rest: Peekable<CharIndices<'a>>,
}

impl Reader<'_> {
    fn position(&mut self) -> usize {
        self.rest.peek().map_or(self.text.len(), |(position, _)| *position)
    }

    fn error(&mut self, what: &'static str) -> JsonError {
        JsonError { what, position: self.position() }
    }

    fn skip_whitespace(&mut self) {
        while self.rest.next_if(|(_, character)| matches!(character, ' ' | '\t' | '\n' | '\r')).is_some() {}
    }

    /// Takes the character when it is the next one.
    fn take(&mut self, expected: char) -> bool {
        self.rest.next_if(|(_, character)| *character == expected).is_some()
    }

    fn value(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        if depth > DEEPEST_NESTING {
            return Err(self.error("the values are nested too deep"));
        }
        self.skip_whitespace();
        match self.rest.peek().map(|(_, character)| *character) {
            Some('{') => self.object(depth),
            Some('[') => self.list(depth),
            Some('"') => self.quoted().map(JsonValue::Text),
            Some('-' | '0'..='9') => self.number(),
            Some('a'..='z') => self.word(),
            _ => Err(self.error("a value is missing")),
        }
    }

    fn object(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        self.rest.next();
        let mut members = Vec::new();
        self.skip_whitespace();
        if self.take('}') {
            return Ok(JsonValue::Object(members));
        }
        loop {
            self.skip_whitespace();
            if self.rest.peek().is_none_or(|(_, character)| *character != '"') {
                return Err(self.error("the name of a member is missing"));
            }
            let name = self.quoted()?;
            self.skip_whitespace();
            if !self.take(':') {
                return Err(self.error("a colon is missing"));
            }
            members.push((name, self.value(depth + 1)?));
            self.skip_whitespace();
            if self.take('}') {
                return Ok(JsonValue::Object(members));
            }
            if !self.take(',') {
                return Err(self.error("a comma is missing"));
            }
        }
    }

    fn list(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        self.rest.next();
        let mut values = Vec::new();
        self.skip_whitespace();
        if self.take(']') {
            return Ok(JsonValue::List(values));
        }
        loop {
            values.push(self.value(depth + 1)?);
            self.skip_whitespace();
            if self.take(']') {
                return Ok(JsonValue::List(values));
            }
            if !self.take(',') {
                return Err(self.error("a comma is missing"));
            }
        }
    }

    fn word(&mut self) -> Result<JsonValue, JsonError> {
        let start = self.position();
        while self.rest.next_if(|(_, character)| character.is_ascii_lowercase()).is_some() {}
        let end = self.position();
        match &self.text[start..end] {
            "true" => Ok(JsonValue::Boolean(true)),
            "false" => Ok(JsonValue::Boolean(false)),
            "null" => Ok(JsonValue::Null),
            _ => Err(JsonError { what: "an unknown word", position: start }),
        }
    }

    fn number(&mut self) -> Result<JsonValue, JsonError> {
        let start = self.position();
        while self.rest.next_if(|(_, character)| matches!(character, '0'..='9' | '+' | '-' | '.' | 'e' | 'E')).is_some() {}
        let end = self.position();
        self.text[start..end].parse().map(JsonValue::Number).map_err(|_| JsonError { what: "a number that cannot be read", position: start })
    }

    fn quoted(&mut self) -> Result<String, JsonError> {
        self.rest.next();
        let mut text = String::new();
        loop {
            match self.rest.next() {
                Some((_, '"')) => return Ok(text),
                Some((_, '\\')) => text.push(self.escaped()?),
                Some((position, character)) if character < ' ' => return Err(JsonError { what: "a control character in a text", position }),
                Some((_, character)) => text.push(character),
                None => return Err(self.error("a text does not end")),
            }
        }
    }

    fn escaped(&mut self) -> Result<char, JsonError> {
        let position = self.position();
        let unknown = JsonError { what: "an unknown escape", position };
        Ok(match self.rest.next().ok_or_else(|| unknown.clone())?.1 {
            character @ ('"' | '\\' | '/') => character,
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'u' => {
                let first = self.code_unit()?;
                // A character beyond the first 65536 is written as two halves.
                let units = if (0xd800..0xdc00).contains(&first) && self.take('\\') && self.take('u') { vec![first, self.code_unit()?] } else { vec![first] };
                char::decode_utf16(units).next().and_then(Result::ok).ok_or(unknown)?
            }
            _ => return Err(unknown),
        })
    }

    fn code_unit(&mut self) -> Result<u16, JsonError> {
        let mut unit = 0;
        for _ in 0..4 {
            let position = self.position();
            let digit = self.rest.next().and_then(|(_, character)| character.to_digit(16)).ok_or(JsonError { what: "four hexadecimal digits are missing", position })?;
            unit = unit << 4 | digit as u16;
        }
        Ok(unit)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/json_text.rs"]
mod tests;
