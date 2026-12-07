//! The two text layouts the client's script files use, and the C style number parsing they rely on.
//!
//! * [`KeyedTokenFile`]: flat `key value...` lines plus `Start <key>` ... `End` blocks (`LoadMultipleTextData` in
//!   `EterLib/Util.cpp`): `setting.txt`, `textureset/*.txt`, `areadata.txt`, `areaambiencedata.txt`,
//!   `areaproperty.txt`, `mapproperty.txt`.
//! * [`TokenGroup`]: nested `Group <name> { ... }` and `List <name> { ... }` blocks (`CTextFileLoader` in
//!   `EterLib/TextFileLoader.cpp`): `*.msenv`; also the motion, effect and fly scripts (`.msa`, `.mse`, `.msf`).
//!
//! Both split lines the same way (`CMemoryTextFileLoader::SplitLine` in `EterBase/FileLoader.cpp`): tokens are
//! separated by spaces and tabs, a token that starts with `"` runs to the next `"` (and may be empty). Keys are
//! compared in lowercase. The files are not UTF-8 (file names may hold Korean bytes), so the bytes are decoded as
//! latin1: every byte survives unchanged.

use std::collections::HashMap;

use super::format_error::FormatError;
use crate::formats::latin1::decode_latin1;

const TOKEN_DELIMITERS: [char; 2] = [' ', '\t'];
const QUOTE: char = '"';

/// Splits file content into its non-empty lines (`\r` and `\n` both end a line).
fn lines_of(data: &[u8]) -> Vec<String> {
    decode_latin1(data).split(['\r', '\n']).filter(|line| !line.is_empty()).map(str::to_string).collect()
}

/// The lines exactly as `CMemoryTextFileLoader::Bind` (`EterBase/FileLoader.cpp`) cuts them, for readers that walk
/// lines by number: `\r` or `\n` ends a line and swallows one following `\r` / `\n` (so `\n\n` is one break, not an
/// empty line), empty lines are kept, a byte of 128 or more takes the next byte with it (double byte character
/// sets), and there is always a last line (empty when the data ends with a break).
pub fn client_text_lines(data: &[u8]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = Vec::new();
    let mut position = 0;
    while position < data.len() {
        let byte = data[position];
        position += 1;
        if byte == b'\n' || byte == b'\r' {
            if matches!(data.get(position), Some(b'\n' | b'\r')) {
                position += 1;
            }
            lines.push(decode_latin1(&line));
            line.clear();
        } else if byte >= 0x80 {
            line.push(byte);
            if let Some(&second) = data.get(position) {
                line.push(second);
            }
            position += 1;
        } else {
            line.push(byte);
        }
    }
    lines.push(decode_latin1(&line));
    lines
}

/// The tokens of one line; `None` when the line holds no token or a quoted token is not closed (the client skips
/// such lines).
pub fn split_line(line: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut rest = line.trim_start_matches(TOKEN_DELIMITERS);
    while !rest.is_empty() {
        if let Some(quoted) = rest.strip_prefix(QUOTE) {
            let end = quoted.find(QUOTE)?;
            tokens.push(quoted[..end].to_string());
            rest = &quoted[end + QUOTE.len_utf8()..];
        } else {
            let end = rest.find(TOKEN_DELIMITERS).unwrap_or(rest.len());
            tokens.push(rest[..end].to_string());
            rest = &rest[end..];
        }
        rest = rest.trim_start_matches(TOKEN_DELIMITERS);
    }
    if tokens.is_empty() { None } else { Some(tokens) }
}

/// C `atoi`: optional blanks, optional sign, then digits; anything else ends the number; no digits gives 0.
/// Values beyond 64 bits saturate.
pub fn parse_integer(token: &str) -> i64 {
    let text = token.trim_start();
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let mut value: i64 = 0;
    for digit in digits.chars().map_while(|character| character.to_digit(10)) {
        value = value.saturating_mul(10).saturating_add(i64::from(digit));
    }
    if negative { -value } else { value }
}

/// A 32 bit unsigned value written in decimal (property CRCs). The client reads these with `atoi` into a `DWORD`,
/// so values above `i32::MAX` and negative spellings both mean the same 32 bits; the number wraps here the same way.
pub fn parse_unsigned_32(token: &str) -> u32 {
    parse_integer(token) as u32
}

/// C `atof`: the longest prefix that reads as a decimal number (`-12.5`, `.5`, `1e3`); no number gives 0.
pub fn parse_real(token: &str) -> f32 {
    let text = token.trim_start();
    let bytes = text.as_bytes();
    let digits_from = |mut position: usize| {
        while bytes.get(position).is_some_and(u8::is_ascii_digit) {
            position += 1;
        }
        position
    };

    let sign_end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let integer_end = digits_from(sign_end);
    let mut end = integer_end;
    if bytes.get(end) == Some(&b'.') {
        end = digits_from(end + 1);
    }
    let has_digits = end > sign_end + usize::from(end > integer_end);
    if !has_digits {
        return 0.0;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let exponent_start = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent_end = digits_from(exponent_start);
        if exponent_end > exponent_start {
            end = exponent_end;
        }
    }
    text[..end].parse::<f64>().map_or(0.0, |value| value as f32)
}

/// A flat keyed file: each key (lowercase) maps to the tokens after it; a `Start <key>` block maps to every token on
/// the lines up to its `End` line. When a key repeats, the first one wins (as `std::map::insert` does).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyedTokenFile {
    entries: HashMap<String, Vec<String>>,
}

impl KeyedTokenFile {
    pub fn parse(data: &[u8]) -> Self {
        let mut entries: HashMap<String, Vec<String>> = HashMap::new();
        let mut lines = lines_of(data).into_iter().filter_map(|line| split_line(&line));
        while let Some(mut tokens) = lines.next() {
            let key = tokens.remove(0).to_ascii_lowercase();
            if key != "start" {
                entries.entry(key).or_insert(tokens);
                continue;
            }
            // A block without a name cannot be addressed; its lines are still consumed up to `End`.
            let block_key = tokens.first().map(|name| name.to_ascii_lowercase());
            let mut block_tokens = Vec::new();
            for block_line in lines.by_ref() {
                if block_line[0].eq_ignore_ascii_case("end") {
                    break;
                }
                block_tokens.extend(block_line);
            }
            if let Some(block_key) = block_key {
                entries.entry(block_key).or_insert(block_tokens);
            }
        }
        Self { entries }
    }

    /// The tokens of `key` (give the key in lowercase).
    pub fn tokens(&self, key: &str) -> Option<&[String]> {
        self.entries.get(key).map(Vec::as_slice)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// The first token of `key`.
    pub fn first(&self, key: &str) -> Option<&str> {
        self.tokens(key)?.first().map(String::as_str)
    }

    /// The tokens of a key the format cannot do without.
    pub fn required(&self, key: &str, file_kind: &str) -> Result<&[String], FormatError> {
        self.tokens(key).ok_or_else(|| FormatError::new(format!("{file_kind}: '{key}' anahtarı yok")))
    }

    /// Fails unless the file names itself as `expected` (`ScriptType <expected>`).
    pub fn expect_script_type(&self, expected: &str, file_kind: &str) -> Result<(), FormatError> {
        match self.first("scripttype") {
            Some(found) if found == expected => Ok(()),
            Some(found) => Err(FormatError::new(format!("{file_kind}: ScriptType '{found}' (beklenen '{expected}')"))),
            None => Err(FormatError::new(format!("{file_kind}: ScriptType satırı yok"))),
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }
}

/// One `Group` of a grouped file (the file itself is the unnamed top group).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenGroup {
    /// Lowercase; empty for the top group.
    pub name: String,
    values: HashMap<String, Vec<String>>,
    pub children: Vec<TokenGroup>,
}

impl TokenGroup {
    /// Reads a whole grouped file the way `CTextFileLoader::LoadGroup` does. Fails when the client's load fails:
    /// a group whose `{` / `}` lines do not balance (a stray `}` at the top included), or a value-less key inside a
    /// group. A value-less key at the top ends the file early (the client stops reading there, without an error).
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        let lines: Vec<Vec<String>> = lines_of(data).iter().filter_map(|line| split_line(line)).collect();
        let mut position = 0;
        Self::parse_group(String::new(), &lines, &mut position, 0)
    }

    /// Reads lines into one group until its closing `}` (or the end of the file); on return `position` is just past
    /// the last line read. Like the client, `{` and `}` lines are counted rather than matched: the group is good
    /// when the count is back to zero where it ends.
    fn parse_group(name: String, lines: &[Vec<String>], position: &mut usize, nesting: usize) -> Result<Self, FormatError> {
        // Deeper nesting than any real file has; guards the recursion against hostile input.
        const MAXIMUM_NESTING: usize = 32;
        if nesting > MAXIMUM_NESTING {
            return Err(FormatError::new("gruplu metin: gruplar çok derin iç içe"));
        }
        let unbalanced = |name: &str| {
            if name.is_empty() { FormatError::new("gruplu metin: '{' / '}' satırları dengesiz") } else { FormatError::new(format!("gruplu metin: '{name}' grubunun '{{' / '}}' satırları dengesiz")) }
        };
        let mut group = Self { name, ..Self::default() };
        let mut brace_depth: i64 = 0;
        while let Some(tokens) = lines.get(*position) {
            *position += 1;
            let key = tokens[0].to_ascii_lowercase();
            if key.starts_with('{') {
                brace_depth += 1;
                continue;
            }
            if key.starts_with('}') {
                brace_depth -= 1;
                break;
            }
            match (key.as_str(), tokens.len()) {
                ("group", 2) => group.children.push(Self::parse_group(tokens[1].to_ascii_lowercase(), lines, position, nesting + 1)?),
                ("list", 2) => {
                    let mut list_tokens = Vec::new();
                    while let Some(list_line) = lines.get(*position) {
                        *position += 1;
                        if list_line[0].starts_with('}') {
                            break;
                        }
                        if !list_line[0].starts_with('{') {
                            list_tokens.extend(list_line.iter().cloned());
                        }
                    }
                    group.values.entry(tokens[1].to_ascii_lowercase()).or_insert(list_tokens);
                }
                // A nameless group or list line is skipped by the client (its braces still count).
                ("group" | "list", _) => {}
                // A key without a value ends the group (`LoadGroup`: "must have a value").
                (_, 1) => break,
                _ => {
                    group.values.entry(key).or_insert_with(|| tokens[1..].to_vec());
                }
            }
        }
        if brace_depth == 0 { Ok(group) } else { Err(unbalanced(&group.name)) }
    }

    /// The first child group called `name` (lowercase).
    pub fn child(&self, name: &str) -> Option<&TokenGroup> {
        self.children.iter().find(|child| child.name == name)
    }

    /// The tokens of `key` (lowercase) in this group.
    pub fn tokens(&self, key: &str) -> Option<&[String]> {
        self.values.get(key).map(Vec::as_slice)
    }

    fn first(&self, key: &str) -> Option<&str> {
        self.tokens(key)?.first().map(String::as_str)
    }

    /// Every key (lowercase) of this group, in no particular order; lists included.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// `GetTokenBoolean`: any non-zero integer is true.
    pub fn boolean(&self, key: &str) -> Option<bool> {
        self.first(key).map(|token| parse_integer(token) != 0)
    }

    /// `GetTokenInteger`: C `atoi` into an `int` (wraps like the client's 32 bit store).
    pub fn integer(&self, key: &str) -> Option<i32> {
        self.first(key).map(|token| parse_integer(token) as i32)
    }

    /// `GetTokenDoubleWord`: the same `atoi`, kept as the 32 bits of a `DWORD`.
    pub fn unsigned(&self, key: &str) -> Option<u32> {
        self.first(key).map(parse_unsigned_32)
    }

    /// The child the client reaches with `SetChildNode(head, index)`: the first group named `head` followed by the
    /// index as two or more digits (`"event", 3` -> `Event03`).
    pub fn numbered_child(&self, head: &str, index: usize) -> Option<&TokenGroup> {
        self.child(&format!("{head}{index:02}"))
    }

    /// `GetTokenByte`: the low 8 bits of the integer.
    pub fn byte(&self, key: &str) -> Option<u8> {
        self.first(key).map(|token| parse_integer(token) as u8)
    }

    pub fn real(&self, key: &str) -> Option<f32> {
        self.first(key).map(parse_real)
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.first(key)
    }

    /// Exactly `N` numbers (`GetTokenVector2/3`, `GetTokenColor`); any other count reads as absent, as in the client.
    pub fn reals<const N: usize>(&self, key: &str) -> Option<[f32; N]> {
        let tokens = self.tokens(key)?;
        if tokens.len() != N {
            return None;
        }
        Some(std::array::from_fn(|index| parse_real(&tokens[index])))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/token_text.rs"]
mod tests;
