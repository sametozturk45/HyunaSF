//! The lexer of the original quest compiler: a byte exact port of the server's modified Lua 5.0 lexer
//! (`extern/legacy/server/src/Server/liblua/5.0/src/llex.c`) plus the `next` / `lookahead` helpers of
//! `game/src/quest/qc.cc`.
//!
//! The compiled output depends on lexer details, so they are kept even where they look odd:
//! * `begin` and `do` are the same token ([`Reserved::Do`]) and both are written back as `begin`;
//! * `quest`, `state`, `with`, `when` and `define` are reserved words;
//! * `!` is `not`, `!=` is `~=`;
//! * inside a string a byte with the high bit set is taken together with the following byte (double byte code pages),
//!   even when that byte is the closing quote or a line break (the line counter then misses that line);
//! * escapes are decoded (`\n` becomes a real line break) and the original spelling is lost.
//!
//! The line counter matters too: `qc` puts a line break into its output whenever a token starts on another line than
//! the previous one *as the lexer saw it*. Reading a look-ahead token moves the counter early, so [`QcLexer::next_token`]
//! and [`QcLexer::read_lookahead`] keep `line_number` / `last_line` exactly the way the C code does.

use std::fmt;

/// The reserved words of the modified lexer, in the original `RESERVED` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reserved {
    And,
    Break,
    /// `begin` and `do`.
    Do,
    Else,
    Elseif,
    End,
    False,
    For,
    Function,
    If,
    In,
    Local,
    Nil,
    /// `not` and `!`.
    Not,
    Or,
    Repeat,
    Return,
    Then,
    True,
    Until,
    While,
    Quest,
    State,
    With,
    When,
    Define,
}

impl Reserved {
    /// Every word that lexes as a reserved token. `begin` and `do` both map to [`Reserved::Do`].
    const WORDS: [(&'static [u8], Reserved); 27] = [
        (b"and", Reserved::And),
        (b"break", Reserved::Break),
        (b"begin", Reserved::Do),
        (b"do", Reserved::Do),
        (b"else", Reserved::Else),
        (b"elseif", Reserved::Elseif),
        (b"end", Reserved::End),
        (b"false", Reserved::False),
        (b"for", Reserved::For),
        (b"function", Reserved::Function),
        (b"if", Reserved::If),
        (b"in", Reserved::In),
        (b"local", Reserved::Local),
        (b"nil", Reserved::Nil),
        (b"not", Reserved::Not),
        (b"or", Reserved::Or),
        (b"repeat", Reserved::Repeat),
        (b"return", Reserved::Return),
        (b"then", Reserved::Then),
        (b"true", Reserved::True),
        (b"until", Reserved::Until),
        (b"while", Reserved::While),
        (b"quest", Reserved::Quest),
        (b"state", Reserved::State),
        (b"with", Reserved::With),
        (b"when", Reserved::When),
        (b"define", Reserved::Define),
    ];

    /// The reserved token a name lexes as, if any.
    pub fn from_word(word: &[u8]) -> Option<Reserved> {
        Self::WORDS.iter().find(|(spelling, _)| *spelling == word).map(|(_, reserved)| *reserved)
    }

    /// How `luaX_token2str` writes the token. The original string table has `begin` in the slot of `do`, so
    /// [`Reserved::Do`] is written as `begin`.
    pub fn spelling(self) -> &'static str {
        match self {
            Reserved::And => "and",
            Reserved::Break => "break",
            Reserved::Do => "begin",
            Reserved::Else => "else",
            Reserved::Elseif => "elseif",
            Reserved::End => "end",
            Reserved::False => "false",
            Reserved::For => "for",
            Reserved::Function => "function",
            Reserved::If => "if",
            Reserved::In => "in",
            Reserved::Local => "local",
            Reserved::Nil => "nil",
            Reserved::Not => "not",
            Reserved::Or => "or",
            Reserved::Repeat => "repeat",
            Reserved::Return => "return",
            Reserved::Then => "then",
            Reserved::True => "true",
            Reserved::Until => "until",
            Reserved::While => "while",
            Reserved::Quest => "quest",
            Reserved::State => "state",
            Reserved::With => "with",
            Reserved::When => "when",
            Reserved::Define => "define",
        }
    }
}

/// One token of the modified lexer.
#[derive(Debug, Clone, PartialEq)]
pub enum QcToken {
    /// A single character token (`(`, `.`, `+`, ...).
    Character(u8),
    Reserved(Reserved),
    /// An identifier (raw bytes; bytes from 0xA0 up are identifier characters).
    Name(Vec<u8>),
    Number(f64),
    /// A string literal, escapes decoded, without its quotes.
    String(Vec<u8>),
    /// `..`
    Concatenate,
    /// `...`
    Dots,
    /// `==`
    Equal,
    /// `>=`
    GreaterOrEqual,
    /// `<=`
    LessOrEqual,
    /// `~=` and `!=`
    NotEqual,
    /// End of the input; also the "no look-ahead token" marker, like `TK_EOS` in the C code.
    EndOfStream,
}

impl QcToken {
    pub fn is_character(&self, character: u8) -> bool {
        matches!(self, QcToken::Character(found) if *found == character)
    }

    pub fn is_reserved(&self, reserved: Reserved) -> bool {
        matches!(self, QcToken::Reserved(found) if *found == reserved)
    }

    /// The text of a name or string token (`getstr(seminfo.ts)`).
    pub fn text(&self) -> Option<&[u8]> {
        match self {
            QcToken::Name(text) | QcToken::String(text) => Some(text),
            _ => None,
        }
    }

    /// Writes the token the way `qc`'s `operator<<(ostream&, Token)` does: names as is, numbers like C++'s default
    /// `double` output (`%g`, 6 significant digits), strings between double quotes with their decoded content, every
    /// other token with its `luaX_token2str` spelling.
    pub fn write_to(&self, output: &mut Vec<u8>) {
        match self {
            QcToken::Character(character) => output.push(*character),
            QcToken::Reserved(reserved) => output.extend_from_slice(reserved.spelling().as_bytes()),
            QcToken::Name(text) => output.extend_from_slice(text),
            QcToken::Number(number) => output.extend_from_slice(format_like_ostream(*number).as_bytes()),
            QcToken::String(text) => {
                output.push(b'"');
                output.extend_from_slice(text);
                output.push(b'"');
            }
            QcToken::Concatenate => output.extend_from_slice(b".."),
            QcToken::Dots => output.extend_from_slice(b"..."),
            QcToken::Equal => output.extend_from_slice(b"=="),
            QcToken::GreaterOrEqual => output.extend_from_slice(b">="),
            QcToken::LessOrEqual => output.extend_from_slice(b"<="),
            QcToken::NotEqual => output.extend_from_slice(b"~="),
            QcToken::EndOfStream => output.extend_from_slice(b"<eof>"),
        }
    }

    /// [`QcToken::write_to`] into a new byte string.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut output = Vec::new();
        self.write_to(&mut output);
        output
    }
}

impl fmt::Display for QcToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&String::from_utf8_lossy(&self.to_bytes()))
    }
}

/// Formats a number like `std::ostream << double` with the default flags: `%g` with precision 6 (so `1000000` is
/// written `1e+06` and `123456789` loses digits, exactly like the original compiler).
pub fn format_like_ostream(number: f64) -> String {
    const PRECISION: i32 = 6;
    if number.is_nan() {
        return if number.is_sign_negative() { "-nan".into() } else { "nan".into() };
    }
    if number.is_infinite() {
        return if number > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if number == 0.0 {
        return if number.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    // Rounding to the significant digits first decides the exponent (999999.5 becomes 1e+06).
    let scientific = format!("{:.*e}", (PRECISION - 1) as usize, number);
    let (mantissa, exponent) = scientific.split_once('e').expect("scientific notation has an exponent");
    let exponent: i32 = exponent.parse().expect("exponent is a number");
    if (-4..PRECISION).contains(&exponent) {
        let decimals = (PRECISION - 1 - exponent) as usize;
        strip_trailing_zeros(format!("{number:.decimals$}"))
    } else {
        let mantissa = strip_trailing_zeros(mantissa.to_string());
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exponent.abs())
    }
}

/// `1.500` -> `1.5`, `2.000` -> `2`; text without a decimal point is returned unchanged.
fn strip_trailing_zeros(text: String) -> String {
    if !text.contains('.') {
        return text;
    }
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A lexer error with the line it happened on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub line: u32,
    pub message: String,
}

impl fmt::Display for LexError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.line, self.message)
    }
}

/// Character classes of the C library in the "C" locale.
mod c_type {
    pub fn is_space(byte: u8) -> bool {
        matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
    }

    pub fn is_control(byte: u8) -> bool {
        byte < 0x20 || byte == 0x7f
    }

    /// May start an identifier (`isalpha`, `_` or a byte from 0xA0 up).
    pub fn is_name_start(byte: u8) -> bool {
        byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0xa0
    }

    /// May continue an identifier (`isalnum`, `_` or a byte from 0xA0 up).
    pub fn is_name_part(byte: u8) -> bool {
        byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0xa0
    }
}

/// The lexer state `qc` works on (`LexState`): the current token, an optional look-ahead token and the line counters.
pub struct QcLexer<'source> {
    source: &'source [u8],
    /// Index of the byte after [`QcLexer::current`].
    position: usize,
    /// The byte the lexer looks at (`LS->current`); `None` at the end (`EOZ`).
    current: Option<u8>,
    /// Line of the last byte read (`linenumber`).
    pub line_number: u32,
    /// `line_number` before the current token was taken (`lastline`).
    pub last_line: u32,
    /// The current token (`t`).
    pub token: QcToken,
    /// The look-ahead token (`lookahead`); [`QcToken::EndOfStream`] means "none".
    pub lookahead: QcToken,
}

impl<'source> QcLexer<'source> {
    /// Starts reading `source` (`luaX_setinput`). A first line starting with `#` is skipped.
    pub fn new(source: &'source [u8]) -> Self {
        let mut lexer = Self {
            source,
            position: 0,
            current: None,
            line_number: 1,
            last_line: 1,
            token: QcToken::EndOfStream,
            lookahead: QcToken::EndOfStream,
        };
        lexer.advance();
        if lexer.current == Some(b'#') {
            while !matches!(lexer.current, Some(b'\n') | None) {
                lexer.advance();
            }
        }
        lexer
    }

    /// Moves to the next token (`next` in `qc.cc`): takes the look-ahead token when there is one, otherwise reads.
    pub fn next_token(&mut self) -> Result<(), LexError> {
        self.last_line = self.line_number;
        if self.lookahead != QcToken::EndOfStream {
            self.token = std::mem::replace(&mut self.lookahead, QcToken::EndOfStream);
        } else {
            self.token = self.read_token()?;
        }
        Ok(())
    }

    /// Reads the next token into [`QcLexer::lookahead`] (`lookahead` in `qc.cc`). Like the original it overwrites a
    /// look-ahead token that is already there.
    pub fn read_lookahead(&mut self) -> Result<(), LexError> {
        self.lookahead = self.read_token()?;
        Ok(())
    }

    /// Moves on when the current token is the single character `character` (`testnext`).
    pub fn test_next(&mut self, character: u8) -> Result<bool, LexError> {
        if self.token.is_character(character) {
            self.next_token()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn advance(&mut self) {
        self.current = self.source.get(self.position).copied();
        if self.current.is_some() {
            self.position += 1;
        }
    }

    fn error(&self, message: impl Into<String>) -> LexError {
        LexError { line: self.line_number, message: message.into() }
    }

    /// Skips the line break under the cursor and counts the line (`inclinenumber`).
    fn increment_line_number(&mut self) {
        self.advance();
        self.line_number += 1;
    }

    /// Reads one token (`luaX_lex`).
    fn read_token(&mut self) -> Result<QcToken, LexError> {
        loop {
            let Some(current) = self.current else { return Ok(QcToken::EndOfStream) };
            match current {
                b'\n' => self.increment_line_number(),
                b'-' => {
                    self.advance();
                    if self.current != Some(b'-') {
                        return Ok(QcToken::Character(b'-'));
                    }
                    self.advance();
                    let long_comment = self.current == Some(b'[') && {
                        self.advance();
                        self.current == Some(b'[')
                    };
                    if long_comment {
                        self.read_long_string(false)?;
                    } else {
                        while !matches!(self.current, Some(b'\n') | None) {
                            self.advance();
                        }
                    }
                }
                b'[' => {
                    self.advance();
                    if self.current != Some(b'[') {
                        return Ok(QcToken::Character(b'['));
                    }
                    return Ok(QcToken::String(self.read_long_string(true)?));
                }
                b'=' => return Ok(self.two_character_token(b'=', QcToken::Equal, QcToken::Character(b'='))),
                b'<' => return Ok(self.two_character_token(b'=', QcToken::LessOrEqual, QcToken::Character(b'<'))),
                b'>' => return Ok(self.two_character_token(b'=', QcToken::GreaterOrEqual, QcToken::Character(b'>'))),
                b'~' => return Ok(self.two_character_token(b'=', QcToken::NotEqual, QcToken::Character(b'~'))),
                b'!' => return Ok(self.two_character_token(b'=', QcToken::NotEqual, QcToken::Reserved(Reserved::Not))),
                b'"' | b'\'' => return Ok(QcToken::String(self.read_string(current)?)),
                b'.' => {
                    self.advance();
                    if self.current == Some(b'.') {
                        self.advance();
                        if self.current == Some(b'.') {
                            self.advance();
                            return Ok(QcToken::Dots);
                        }
                        return Ok(QcToken::Concatenate);
                    }
                    if !self.current.is_some_and(|byte| byte.is_ascii_digit()) {
                        return Ok(QcToken::Character(b'.'));
                    }
                    return Ok(QcToken::Number(self.read_numeral(true)?));
                }
                _ if c_type::is_space(current) => self.advance(),
                _ if current.is_ascii_digit() => return Ok(QcToken::Number(self.read_numeral(false)?)),
                _ if c_type::is_name_start(current) => {
                    let name = self.read_name();
                    return Ok(match Reserved::from_word(&name) {
                        Some(reserved) => QcToken::Reserved(reserved),
                        None => QcToken::Name(name),
                    });
                }
                _ => {
                    if c_type::is_control(current) {
                        return Err(self.error(format!("invalid control char near `char({current})'")));
                    }
                    self.advance();
                    return Ok(QcToken::Character(current));
                }
            }
        }
    }

    /// After the first character of a possible two character operator: `second` makes it `pair`, otherwise `single`.
    fn two_character_token(&mut self, second: u8, pair: QcToken, single: QcToken) -> QcToken {
        self.advance();
        if self.current == Some(second) {
            self.advance();
            pair
        } else {
            single
        }
    }

    fn read_name(&mut self) -> Vec<u8> {
        let mut name = Vec::new();
        while let Some(byte) = self.current.filter(|byte| c_type::is_name_part(*byte)) {
            name.push(byte);
            self.advance();
        }
        name
    }

    /// Reads a number (`read_numeral`); `starts_with_point` when the `.` was already read.
    fn read_numeral(&mut self, starts_with_point: bool) -> Result<f64, LexError> {
        let mut text = Vec::new();
        if starts_with_point {
            text.push(b'.');
        }
        self.save_digits(&mut text);
        if self.current == Some(b'.') {
            self.save_and_advance(&mut text);
            if self.current == Some(b'.') {
                return Err(self.error("ambiguous syntax (decimal point x string concatenation)"));
            }
        }
        self.save_digits(&mut text);
        if matches!(self.current, Some(b'e' | b'E')) {
            self.save_and_advance(&mut text);
            if matches!(self.current, Some(b'+' | b'-')) {
                self.save_and_advance(&mut text);
            }
            self.save_digits(&mut text);
        }
        std::str::from_utf8(&text)
            .ok()
            .and_then(|text| text.parse::<f64>().ok())
            .ok_or_else(|| self.error(format!("malformed number near `{}'", String::from_utf8_lossy(&text))))
    }

    fn save_digits(&mut self, text: &mut Vec<u8>) {
        while self.current.is_some_and(|byte| byte.is_ascii_digit()) {
            self.save_and_advance(text);
        }
    }

    fn save_and_advance(&mut self, text: &mut Vec<u8>) {
        if let Some(byte) = self.current {
            text.push(byte);
        }
        self.advance();
    }

    /// Reads `[[ ... ]]` (nested pairs allowed) with the cursor on the second `[`; returns the content (`keep` false
    /// for long comments). A line break right after the opening brackets is dropped.
    fn read_long_string(&mut self, keep: bool) -> Result<Vec<u8>, LexError> {
        let mut content = Vec::new();
        let mut nesting = 0usize;
        self.advance();
        if self.current == Some(b'\n') {
            self.increment_line_number();
        }
        loop {
            match self.current {
                None => {
                    return Err(self.error(if keep { "unfinished long string near `<eof>'" } else { "unfinished long comment near `<eof>'" }));
                }
                Some(b'[') => {
                    self.save_and_advance(&mut content);
                    if self.current == Some(b'[') {
                        nesting += 1;
                        self.save_and_advance(&mut content);
                    }
                }
                Some(b']') => {
                    self.advance();
                    if self.current == Some(b']') {
                        if nesting == 0 {
                            self.advance();
                            break;
                        }
                        nesting -= 1;
                        content.extend_from_slice(b"]]");
                        self.advance();
                    } else {
                        content.push(b']');
                    }
                }
                Some(b'\n') => {
                    content.push(b'\n');
                    self.increment_line_number();
                }
                Some(_) => self.save_and_advance(&mut content),
            }
        }
        Ok(if keep { content } else { Vec::new() })
    }

    /// Reads a quoted string with the cursor on the opening `delimiter`; returns the decoded content.
    fn read_string(&mut self, delimiter: u8) -> Result<Vec<u8>, LexError> {
        let mut content = Vec::new();
        self.advance();
        loop {
            let Some(current) = self.current else { return Err(self.error("unfinished string near `<eof>'")) };
            if current == delimiter {
                break;
            }
            if current & 0x80 != 0 {
                // A double byte character: the second byte is taken whatever it is.
                self.save_and_advance(&mut content);
                if self.current.is_none() {
                    return Err(self.error("unfinished string near `<eof>'"));
                }
                self.save_and_advance(&mut content);
                continue;
            }
            match current {
                b'\n' => return Err(self.error(format!("unfinished string near `\"{}'", String::from_utf8_lossy(&content)))),
                b'\\' => {
                    self.advance();
                    match self.current {
                        Some(b'a') => self.push_escape(&mut content, 0x07),
                        Some(b'b') => self.push_escape(&mut content, 0x08),
                        Some(b'f') => self.push_escape(&mut content, 0x0c),
                        Some(b'n') => self.push_escape(&mut content, b'\n'),
                        Some(b'r') => self.push_escape(&mut content, b'\r'),
                        Some(b't') => self.push_escape(&mut content, b'\t'),
                        Some(b'v') => self.push_escape(&mut content, 0x0b),
                        Some(b'\n') => {
                            content.push(b'\n');
                            self.increment_line_number();
                        }
                        None => {}
                        Some(byte) if byte.is_ascii_digit() => {
                            let mut value = 0u32;
                            let mut digit_count = 0;
                            while digit_count < 3 && let Some(digit) = self.current.filter(u8::is_ascii_digit) {
                                value = value * 10 + u32::from(digit - b'0');
                                self.advance();
                                digit_count += 1;
                            }
                            let Ok(byte) = u8::try_from(value) else { return Err(self.error("escape sequence too large")) };
                            content.push(byte);
                        }
                        Some(_) => self.save_and_advance(&mut content),
                    }
                }
                _ => self.save_and_advance(&mut content),
            }
        }
        self.advance();
        Ok(content)
    }

    fn push_escape(&mut self, content: &mut Vec<u8>, byte: u8) {
        content.push(byte);
        self.advance();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens_of(source: &[u8]) -> Vec<QcToken> {
        let mut lexer = QcLexer::new(source);
        let mut tokens = Vec::new();
        loop {
            lexer.next_token().unwrap();
            if lexer.token == QcToken::EndOfStream {
                return tokens;
            }
            tokens.push(lexer.token.clone());
        }
    }

    fn written(source: &[u8]) -> String {
        tokens_of(source).iter().map(ToString::to_string).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn server_dialect_is_written_back_in_standard_spelling() {
        assert_eq!(written(b"if !a != b then do x() end begin end"), "if not a ~= b then begin x ( ) end begin end");
        assert_eq!(written(b"quest q begin state start begin when login with x begin end end end"), "quest q begin state start begin when login with x begin end end end");
    }

    #[test]
    fn strings_are_decoded_and_requoted() {
        assert_eq!(written(br#"say('a') say("b\tc") x = [[long]] y = "\65\066""#), "say ( \"a\" ) say ( \"b\tc\" ) x = \"long\" y = \"AB\"");
        assert_eq!(written(b"a = [[\nfirst\nsecond]]"), "a = \"first\nsecond\"");
    }

    #[test]
    fn double_byte_characters_swallow_the_next_byte() {
        // 0xB0 takes the closing quote with it, so the string runs on to the next quote.
        assert_eq!(tokens_of(b"\"\xb0\" x\""), vec![QcToken::String(b"\xb0\" x".to_vec())]);
    }

    #[test]
    fn comments_are_skipped() {
        assert_eq!(written(b"a -- comment\nb --[[ long\ncomment ]] c - d"), "a b c - d");
    }

    #[test]
    fn numbers_are_written_like_cpp_streams() {
        assert_eq!(format_like_ostream(500.0), "500");
        assert_eq!(format_like_ostream(0.5), "0.5");
        assert_eq!(format_like_ostream(100000.0), "100000");
        assert_eq!(format_like_ostream(1000000.0), "1e+06");
        assert_eq!(format_like_ostream(123456789.0), "1.23457e+08");
        assert_eq!(format_like_ostream(0.0001), "0.0001");
        assert_eq!(format_like_ostream(0.00001), "1e-05");
        assert_eq!(format_like_ostream(999999.5), "1e+06");
        assert_eq!(format_like_ostream(1.25), "1.25");
        assert_eq!(written(b"x = 1.50 + .5 + 2e3"), "x = 1.5 + 0.5 + 2000");
    }

    #[test]
    fn numbers_followed_by_a_point_keep_it() {
        // `20001.chat` lexes as the number `20001.` and the name `chat`; `qc` fakes the missing `.` itself.
        assert_eq!(tokens_of(b"20001.chat"), vec![QcToken::Number(20001.0), QcToken::Name(b"chat".to_vec())]);
    }

    #[test]
    fn errors_name_the_line() {
        let mut lexer = QcLexer::new(b"a\n\"open\n");
        lexer.next_token().unwrap();
        let error = lexer.next_token().unwrap_err();
        assert_eq!(error.line, 2);
        assert!(QcLexer::new(b"1..2").next_token().is_err());
    }

    #[test]
    fn lookahead_moves_the_line_counter_early() {
        let mut lexer = QcLexer::new(b"a\nb\nc");
        lexer.next_token().unwrap();
        lexer.read_lookahead().unwrap();
        assert_eq!(lexer.line_number, 2);
        lexer.next_token().unwrap();
        // The token comes from the look-ahead slot, so no new line is seen.
        assert_eq!(lexer.line_number, lexer.last_line);
        lexer.next_token().unwrap();
        assert_ne!(lexer.line_number, lexer.last_line);
    }

    #[test]
    fn first_line_with_hash_is_skipped() {
        assert_eq!(written(b"#!/bin/qc\nquest"), "quest");
    }
}
