//! Reads bytes written as hex text, the way packets are pasted from logs, debuggers or Wireshark.
//!
//! Accepted (freely mixed): `01 02 0a`, `01020A`, `01:02:0a`, `0x01, 0x02`, `\x01\x02`, one dump line per row with an offset in
//! front that ends with `:` (`0010: 01 02 ...`), and `#` comments up to the end of the line. Anything else is an error
//! with line and column, so a typo never turns silently into a different packet. Pure logic, no I/O.

use std::fmt;

/// Why a hex text could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HexTextError {
    /// 1-based line number.
    pub line: usize,
    /// 1-based column (characters) of the offending character.
    pub column: usize,
    pub message: String,
}

impl fmt::Display for HexTextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "satır {}, sütun {}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for HexTextError {}

/// Characters that only separate bytes.
fn is_separator(character: char) -> bool {
    character.is_whitespace() || matches!(character, ',' | ';' | ':' | '-' | '|')
}

/// Removes an offset column (`0010:` / `00000010:`) from the start of a line. The offset must be hex digits only and
/// directly followed by `:`; a line like `01:02` is not an offset (the `:` would be followed by a digit).
fn strip_offset_column(line: &str) -> (&str, usize) {
    let trimmed = line.trim_start();
    let leading = line.len() - trimmed.len();
    if let Some(colon) = trimmed.find(':') {
        let offset = &trimmed[..colon];
        let after = &trimmed[colon + 1..];
        let after_is_separated = after.chars().next().is_none_or(char::is_whitespace);
        if !offset.is_empty() && offset.chars().all(|character| character.is_ascii_hexdigit()) && after_is_separated {
            return (after, leading + colon + 1);
        }
    }
    (line, 0)
}

/// Parses `text` into bytes. An empty text gives an empty vector.
pub fn parse_hex_text(text: &str) -> Result<Vec<u8>, HexTextError> {
    let mut bytes = Vec::new();
    for (line_index, raw_line) in text.lines().enumerate() {
        let line_number = line_index + 1;
        let without_comment = raw_line.split('#').next().unwrap_or_default();
        let (line, skipped_bytes) = strip_offset_column(without_comment);
        let skipped_columns = without_comment[..skipped_bytes].chars().count();
        let characters: Vec<char> = line.chars().collect();
        let mut position = 0;
        let mut pending_high_nibble: Option<(u8, usize)> = None;
        while position < characters.len() {
            let character = characters[position];
            let column = skipped_columns + position + 1;
            // `0x` / `\x` prefixes are only allowed in front of a byte, not in its middle.
            let is_prefix = matches!(character, '0' | '\\') && matches!(characters.get(position + 1), Some('x' | 'X')) && pending_high_nibble.is_none();
            if is_prefix {
                position += 2;
                continue;
            }
            if let Some(nibble) = character.to_digit(16) {
                match pending_high_nibble.take() {
                    Some((high, _)) => bytes.push((high << 4) | nibble as u8),
                    None => pending_high_nibble = Some((nibble as u8, column)),
                }
            } else if is_separator(character) {
                if let Some((_, start_column)) = pending_high_nibble {
                    return Err(HexTextError { line: line_number, column: start_column, message: "tek hex rakamı: her bayt iki rakamdır (ör. 0a)".to_string() });
                }
            } else {
                return Err(HexTextError { line: line_number, column, message: format!("hex rakamı değil: {character:?}") });
            }
            position += 1;
        }
        if let Some((_, start_column)) = pending_high_nibble {
            return Err(HexTextError { line: line_number, column: start_column, message: "satır sonunda tek hex rakamı kaldı".to_string() });
        }
    }
    Ok(bytes)
}

/// Formats bytes as lowercase hex pairs separated by spaces (`01 0a ff`).
pub fn format_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_common_spellings() {
        assert_eq!(parse_hex_text("01 02 0a").unwrap(), [1, 2, 10]);
        assert_eq!(parse_hex_text("01020A").unwrap(), [1, 2, 10]);
        assert_eq!(parse_hex_text("0x01, 0x02,0xff").unwrap(), [1, 2, 255]);
        assert_eq!(parse_hex_text("\\x01\\x02").unwrap(), [1, 2]);
        assert_eq!(parse_hex_text("").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn skips_offsets_and_comments() {
        // Without a space after the colon it is not an offset: `:` separates bytes (`01:02:03`, Wireshark style).
        assert_eq!(parse_hex_text("01:02:03").unwrap(), [1, 2, 3]);
        assert_eq!(parse_hex_text("0000: 01 02 # login\n0002: 03\n").unwrap(), [1, 2, 3]);
    }

    #[test]
    fn a_byte_split_by_a_separator_is_an_error() {
        let error = parse_hex_text("01 0 2").unwrap_err();
        assert_eq!((error.line, error.column), (1, 4));
    }

    #[test]
    fn foreign_characters_report_their_position() {
        let error = parse_hex_text("01 02\n03 zz").unwrap_err();
        assert_eq!((error.line, error.column), (2, 4));
        assert!(error.to_string().contains("satır 2"));
    }

    #[test]
    fn odd_digit_count_at_line_end_is_an_error() {
        let error = parse_hex_text("010").unwrap_err();
        assert_eq!((error.line, error.column), (1, 3));
    }

    #[test]
    fn format_round_trips() {
        let bytes = [0u8, 1, 0xab, 0xff];
        assert_eq!(format_hex(&bytes), "00 01 ab ff");
        assert_eq!(parse_hex_text(&format_hex(&bytes)).unwrap(), bytes);
    }
}
